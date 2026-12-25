//! Browser account and browser device-management HTTP handlers.

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::{auth::MAX_ACCOUNT_DEVICES, persistence::PostgresAccountStore};

use super::super::{
    state::AppState,
    transport::{
        cookie_value, error_response, request_id, token_hash, unauthorized_response,
        with_request_id,
    },
};
use super::common::{
    account_service_unavailable, browser_authentication_required, csrf_failed, device_not_found,
    trusted_browser_mutation_origin, trusted_proxy_headers, untrusted_request, valid_csrf_token,
};

#[derive(Serialize)]
struct BrowserAccountDto {
    account_display_name: String,
    device_limit: u8,
    devices: Vec<BrowserDeviceDto>,
    yandex_home_connected: bool,
}

#[derive(Serialize)]
struct BrowserDeviceDto {
    device_id: String,
    device_display_name: String,
    device_type: String,
    connected_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_seen_at: Option<String>,
    session_status: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
/// Browser payload for renaming an owned device.
pub(in crate::http) struct RenameBrowserDeviceDto {
    device_display_name: String,
}

/// Returns the authenticated browser account's safe device-management projection.
pub(in crate::http) async fn browser_account(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    match browser_account_response(&state, &headers).await {
        Ok(response) => response,
        Err(response) => *response,
    }
}

/// Builds the browser account projection, mapping every boundary failure to an HTTP response.
async fn browser_account_response(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<Response, Box<Response>> {
    let request_id = request_id(headers);
    if !trusted_proxy_headers(state, headers) {
        return Err(Box::new(untrusted_request(&request_id)));
    }
    let Some(cookie) = cookie_value(headers, "rockserver_browser") else {
        return Err(Box::new(browser_authentication_required(&request_id)));
    };
    let Some(store) = state.account_store.as_ref() else {
        return Err(Box::new(account_service_unavailable(&request_id)));
    };
    let (account_display_name, user_id) =
        resolve_browser_account(store, cookie, &request_id).await?;
    match (
        store.list_browser_devices(user_id).await,
        store.has_yandex_home_connection(user_id).await,
    ) {
        (Ok(devices), Ok(yandex_home_connected)) => {
            let mut response = with_request_id(
                Json(BrowserAccountDto {
                    account_display_name,
                    device_limit: MAX_ACCOUNT_DEVICES,
                    devices: devices
                        .into_iter()
                        .map(|device| BrowserDeviceDto {
                            device_id: device.id.to_string(),
                            device_display_name: device.device_display_name,
                            device_type: device.device_type,
                            connected_at: device.created_at,
                            last_seen_at: device.last_seen_at,
                            session_status: device.session_status,
                        })
                        .collect(),
                    yandex_home_connected,
                })
                .into_response(),
                &request_id,
            );
            response
                .headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            Ok(response)
        }
        (Err(_), _) | (_, Err(_)) => Err(Box::new(account_service_unavailable(&request_id))),
    }
}

/// Resolves the browser cookie's account display name and owning user id.
async fn resolve_browser_account(
    store: &PostgresAccountStore,
    cookie: &str,
    request_id: &str,
) -> Result<(String, Uuid), Box<Response>> {
    let account_display_name = match store
        .browser_account_display_name(&token_hash(cookie))
        .await
    {
        Ok(Some(name)) => name,
        Ok(None) => return Err(Box::new(browser_authentication_required(request_id))),
        Err(_) => return Err(Box::new(account_service_unavailable(request_id))),
    };
    let user_id = match store.browser_session_user(&token_hash(cookie)).await {
        Ok(Some(user_id)) => user_id,
        Ok(None) => return Err(Box::new(browser_authentication_required(request_id))),
        Err(_) => return Err(Box::new(account_service_unavailable(request_id))),
    };
    Ok((account_display_name, user_id))
}

/// Validates a browser state-changing request and derives its account owner from cookie and CSRF proofs.
pub(in crate::http) async fn browser_mutation_owner(
    state: &AppState,
    headers: &HeaderMap,
    request_id: &str,
) -> Result<Uuid, Box<Response>> {
    if !trusted_browser_mutation_origin(state, headers) {
        return Err(Box::new(untrusted_request(request_id)));
    }
    let Some(cookie) = cookie_value(headers, "rockserver_browser") else {
        return Err(Box::new(browser_authentication_required(request_id)));
    };
    let Some(csrf) = valid_csrf_token(headers) else {
        return Err(Box::new(csrf_failed(request_id)));
    };
    let cookie_hash = token_hash(cookie);
    let csrf_hash = token_hash(csrf);
    // Production wires the shared resolver to the same account store; the direct account-store
    // fallback keeps builders that only configure `with_account_store` production-equivalent.
    if let Some(resolver) = state.browser_session_resolver.as_ref() {
        return match resolver
            .resolve_browser_mutation_user(&cookie_hash, &csrf_hash)
            .await
        {
            Ok(Some(user_id)) => Ok(user_id),
            Ok(None) => Err(Box::new(browser_authentication_required(request_id))),
            Err(()) => Err(Box::new(account_service_unavailable(request_id))),
        };
    }
    let Some(store) = state.account_store.as_ref() else {
        return Err(Box::new(account_service_unavailable(request_id)));
    };
    match store
        .browser_session_user_with_csrf(&cookie_hash, &csrf_hash)
        .await
    {
        Ok(Some(user_id)) => Ok(user_id),
        Ok(None) => Err(Box::new(browser_authentication_required(request_id))),
        Err(_) => Err(Box::new(account_service_unavailable(request_id))),
    }
}

/// Renames a caller-owned device through the first-party browser management boundary.
pub(in crate::http) async fn rename_browser_device(
    State(state): State<AppState>,
    Path(device_id): Path<Uuid>,
    headers: HeaderMap,
    Json(payload): Json<RenameBrowserDeviceDto>,
) -> Response {
    let request_id = request_id(&headers);
    let user_id = match browser_mutation_owner(&state, &headers, &request_id).await {
        Ok(user_id) => user_id,
        Err(response) => return *response,
    };
    let Some(name) = validated_device_display_name(&payload.device_display_name) else {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_device_name",
            "Device name must be 1 to 128 printable characters.",
            &request_id,
            json!({}),
        );
    };
    let Some(store) = state.account_store.as_ref() else {
        return account_service_unavailable(&request_id);
    };
    match store.rename_owned_device(user_id, device_id, name).await {
        Ok(true) => with_request_id(StatusCode::NO_CONTENT.into_response(), &request_id),
        Ok(false) => device_not_found(&request_id),
        Err(_) => account_service_unavailable(&request_id),
    }
}

/// Normalizes a user-visible device name while rejecting control characters that could affect logs or UI text.
pub(super) fn validated_device_display_name(value: &str) -> Option<&str> {
    let name = value.trim();
    (!name.is_empty() && name.chars().count() <= 128 && !name.chars().any(char::is_control))
        .then_some(name)
}

/// Revokes another caller-owned native device from the browser account centre.
pub(in crate::http) async fn revoke_browser_device(
    State(state): State<AppState>,
    Path(device_id): Path<Uuid>,
    headers: HeaderMap,
) -> Response {
    let request_id = request_id(&headers);
    let user_id = match browser_mutation_owner(&state, &headers, &request_id).await {
        Ok(user_id) => user_id,
        Err(response) => return *response,
    };
    let Some(store) = state.account_store.as_ref() else {
        return account_service_unavailable(&request_id);
    };
    match store.revoke_owned_device(user_id, device_id).await {
        Ok(true) => {
            state
                .control_registry
                .revoke(user_id, device_id, std::time::Instant::now());
            with_request_id(StatusCode::NO_CONTENT.into_response(), &request_id)
        }
        Ok(false) => device_not_found(&request_id),
        Err(_) => account_service_unavailable(&request_id),
    }
}

/// Logs out only the current browser cookie session; native device sessions remain unchanged.
pub(in crate::http) async fn logout_browser_session(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    let request_id = request_id(&headers);
    let user_id = match browser_mutation_owner(&state, &headers, &request_id).await {
        Ok(user_id) => user_id,
        Err(response) => return *response,
    };
    let Some(cookie) = cookie_value(&headers, "rockserver_browser") else {
        return unauthorized_response(&request_id);
    };
    let Some(csrf) = headers
        .get("x-csrf-token")
        .and_then(|value| value.to_str().ok())
    else {
        return unauthorized_response(&request_id);
    };
    let Some(store) = state.account_store.as_ref() else {
        return account_service_unavailable(&request_id);
    };
    match store
        .logout_browser_session(user_id, &token_hash(cookie), &token_hash(csrf))
        .await
    {
        Ok(true) => with_request_id(StatusCode::NO_CONTENT.into_response(), &request_id),
        Ok(false) => unauthorized_response(&request_id),
        Err(_) => account_service_unavailable(&request_id),
    }
}
