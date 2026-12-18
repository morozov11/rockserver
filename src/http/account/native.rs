//! Native account profile and device-management HTTP handlers.

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::{auth::ActiveSession, persistence::PostgresAccountStore};

use super::super::{
    state::AppState,
    transport::{
        bearer_token, cookie_value, error_response, request_id, token_hash, unauthorized_response,
        with_request_id,
    },
};
use super::common::{
    account_service_unavailable, csrf_failed, device_not_found, trusted_browser_mutation_origin,
    untrusted_request, valid_csrf_token,
};

#[derive(Serialize)]
struct AccountProfileDto {
    user_id: String,
    session_id: String,
    device_id: String,
    account_display_name: String,
    created_at: String,
    device_display_name: String,
    device_type: String,
    device_created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_seen_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    language: Option<String>,
}

#[derive(Serialize)]
struct DeviceDto {
    device_id: String,
    user_id: String,
    device_display_name: String,
    device_type: String,
    created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_seen_at: Option<String>,
}

#[derive(Serialize)]
struct DeviceListDto {
    devices: Vec<DeviceDto>,
}

/// Returns the caller's account and current device projection.
pub(in crate::http) async fn account_profile(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    let request_id = request_id(&headers);
    let Some(session) = match_native_session(&state, &headers, &request_id).await else {
        return unauthorized_response(&request_id);
    };
    let Some(store) = state.account_store.as_ref() else {
        return account_service_unavailable(&request_id);
    };
    let projection = match store
        .account_projection(session.user_id, session.device_id)
        .await
    {
        Ok(Some(projection)) => projection,
        Ok(None) => return unauthorized_response(&request_id),
        Err(_) => return account_service_unavailable(&request_id),
    };
    with_request_id(
        Json(AccountProfileDto {
            user_id: session.user_id.to_string(),
            session_id: session.session_id.to_string(),
            device_id: session.device_id.to_string(),
            account_display_name: projection.account_display_name,
            created_at: projection.created_at,
            device_display_name: projection.device_display_name,
            device_type: projection.device_type,
            device_created_at: projection.device_created_at,
            last_seen_at: projection.last_seen_at,
            language: projection.language,
        })
        .into_response(),
        &request_id,
    )
}

/// Tombstones the account only after native authentication and fresh browser passkey proof.
pub(in crate::http) async fn delete_account(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    match delete_account_response(&state, &headers).await {
        Ok(response) => response,
        Err(response) => *response,
    }
}

/// Verifies native authentication plus fresh browser passkey proof before account deletion.
async fn delete_account_response(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<Response, Box<Response>> {
    let request_id = request_id(headers);
    if !trusted_browser_mutation_origin(state, headers) {
        return Err(Box::new(untrusted_request(&request_id)));
    }
    let Some(store) = state.account_store.clone() else {
        return Err(Box::new(account_service_unavailable(&request_id)));
    };
    let Some(session) = match_native_session(state, headers, &request_id).await else {
        return Err(Box::new(unauthorized_response(&request_id)));
    };
    let Some(cookie) = cookie_value(headers, "rockserver_browser") else {
        return Err(Box::new(unauthorized_response(&request_id)));
    };
    let Some(csrf) = valid_csrf_token(headers) else {
        return Err(Box::new(csrf_failed(&request_id)));
    };
    verify_fresh_browser_session(&store, session.user_id, cookie, csrf, &request_id).await?;
    match store.delete_account(session.user_id).await {
        Ok(true) => Ok(with_request_id(
            StatusCode::ACCEPTED.into_response(),
            &request_id,
        )),
        Ok(false) => Err(Box::new(unauthorized_response(&request_id))),
        Err(_) => Err(Box::new(account_service_unavailable(&request_id))),
    }
}

/// Requires a recent passkey assertion bound to the account's browser cookie and CSRF token.
async fn verify_fresh_browser_session(
    store: &PostgresAccountStore,
    user_id: Uuid,
    cookie: &str,
    csrf: &str,
    request_id: &str,
) -> Result<(), Box<Response>> {
    match store
        .browser_session_is_fresh_for_user(user_id, &token_hash(cookie), &token_hash(csrf))
        .await
    {
        Ok(true) => Ok(()),
        Ok(false) => Err(Box::new(error_response(
            StatusCode::FORBIDDEN,
            "reauthentication_required",
            "A recent passkey assertion is required.",
            request_id,
            json!({}),
        ))),
        Err(_) => Err(Box::new(account_service_unavailable(request_id))),
    }
}

/// Lists active native devices owned by the authenticated account.
pub(in crate::http) async fn list_devices(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    let request_id = request_id(&headers);
    let Some(store) = state.account_store.clone() else {
        return account_service_unavailable(&request_id);
    };
    let Some(session) = match_native_session(&state, &headers, &request_id).await else {
        return unauthorized_response(&request_id);
    };
    match store.list_owned_devices(session.user_id).await {
        Ok(devices) => with_request_id(
            Json(DeviceListDto {
                devices: devices
                    .into_iter()
                    .map(|device| DeviceDto {
                        device_id: device.id.to_string(),
                        user_id: device.user_id.to_string(),
                        device_display_name: device.device_display_name,
                        device_type: device.device_type,
                        created_at: device.created_at,
                        last_seen_at: device.last_seen_at,
                    })
                    .collect(),
            })
            .into_response(),
            &request_id,
        ),
        Err(_) => account_service_unavailable(&request_id),
    }
}

/// Revokes one device only when it belongs to the authenticated account.
pub(in crate::http) async fn revoke_device(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(device_id): Path<Uuid>,
) -> Response {
    let request_id = request_id(&headers);
    let Some(store) = state.account_store.clone() else {
        return account_service_unavailable(&request_id);
    };
    let Some(session) = match_native_session(&state, &headers, &request_id).await else {
        return unauthorized_response(&request_id);
    };
    match store.revoke_owned_device(session.user_id, device_id).await {
        Ok(true) => {
            state
                .control_registry
                .revoke(session.user_id, device_id, std::time::Instant::now());
            with_request_id(StatusCode::NO_CONTENT.into_response(), &request_id)
        }
        Ok(false) => device_not_found(&request_id),
        Err(_) => account_service_unavailable(&request_id),
    }
}

/// Resolves the active native session from the Bearer credential.
pub(in crate::http) async fn match_native_session(
    state: &AppState,
    headers: &HeaderMap,
    request_id: &str,
) -> Option<ActiveSession> {
    let token = bearer_token(headers)?;
    let store = state.account_store.as_ref()?;
    match store
        .find_active_session_by_access_hash(&token_hash(token))
        .await
    {
        Ok(value) => value,
        Err(_) => {
            tracing::warn!(%request_id, "native session lookup failed");
            None
        }
    }
}
