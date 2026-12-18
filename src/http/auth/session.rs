//! Browser-session refresh and native device-session HTTP handlers.

use axum::{
    body::Body,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::Response,
};
use serde_json::json;
use uuid::Uuid;

use super::super::{
    state::AppState,
    transport::{
        cookie_value, error_response, no_store_json_response, parse_json_request, request_id,
        token_hash, unauthorized_response,
    },
};
use super::{
    common::{
        BROWSER_SESSION_COOKIE, account_service_unavailable_response,
        trusted_browser_proxy_request, untrusted_request_response,
    },
    dto::{BrowserSessionDto, DeviceSessionRequestDto, DeviceSessionResponseDto},
};

/// Refreshes the tab-local CSRF proof for an active browser account session.
pub(in crate::http::endpoints) async fn browser_session(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    let request_id = request_id(&headers);
    if !trusted_browser_proxy_request(&state, &headers) {
        return untrusted_request_response(&request_id);
    }
    let Some(cookie) = cookie_value(&headers, BROWSER_SESSION_COOKIE) else {
        return browser_session_required_response(&request_id);
    };
    let Some(store) = state.account_store.as_ref() else {
        return account_service_unavailable_response(&request_id);
    };
    let csrf_token = Uuid::new_v4().simple().to_string();
    match store
        .rotate_browser_csrf(&token_hash(cookie), &token_hash(&csrf_token))
        .await
    {
        Ok(Some(account_display_name)) => no_store_json_response(
            BrowserSessionDto {
                account_display_name,
                csrf_token,
            },
            &request_id,
        ),
        Ok(None) => browser_session_required_response(&request_id),
        Err(_) => account_service_unavailable_response(&request_id),
    }
}

/// Issues a short-lived access token for an already paired native device.
pub(in crate::http::endpoints) async fn create_device_session(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let request_id = request_id(&headers);
    let payload: DeviceSessionRequestDto =
        match parse_json_request(&headers, body, &request_id).await {
            Ok(payload) => payload,
            Err(response) => return *response,
        };
    if payload.device_secret.len() < 32 || payload.device_secret.len() > 512 {
        return unauthorized_response(&request_id);
    }
    let Some(store) = state.account_store.clone() else {
        return account_service_unavailable_response(&request_id);
    };
    let access_token = Uuid::new_v4().simple().to_string();
    let result = store
        .issue_device_session(
            payload.device_id,
            &token_hash(&payload.device_secret),
            Uuid::new_v4(),
            &token_hash(&access_token),
        )
        .await;
    match result {
        Ok(Some(access_expires_at)) => no_store_json_response(
            DeviceSessionResponseDto {
                access_token,
                access_expires_at,
            },
            &request_id,
        ),
        Ok(None) => error_response(
            StatusCode::UNAUTHORIZED,
            "device_credential_invalid",
            "This device credential is no longer valid.",
            &request_id,
            json!({}),
        ),
        Err(_) => account_service_unavailable_response(&request_id),
    }
}

/// Contract error for a missing, invalid, or expired browser session cookie.
fn browser_session_required_response(request_id: &str) -> Response {
    error_response(
        StatusCode::UNAUTHORIZED,
        "authentication_required",
        "A browser session is required.",
        request_id,
        json!({}),
    )
}
