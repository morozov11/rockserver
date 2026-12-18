//! First-party browser endpoint for the owner's normalized dashboard snapshot.

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::Response,
};
use serde_json::json;

use super::super::{
    state::AppState,
    transport::{
        cookie_value, error_response, no_store_json_response, request_id, token_hash,
        trusted_proxy_header_matches,
    },
};
use super::common::dashboard_service;

/// Returns the signed-in owner's bounded weather, PC and Home snapshot with source attribution.
pub(in crate::http) async fn snapshot(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    let id = request_id(&headers);
    if !trusted_proxy_header_matches(&headers, state.trusted_proxy_token.as_deref()) {
        return error_response(
            StatusCode::FORBIDDEN,
            "untrusted_request",
            "Trusted proxy is required.",
            &id,
            json!({}),
        );
    }
    let Some(cookie) = cookie_value(&headers, "rockserver_browser") else {
        return error_response(
            StatusCode::UNAUTHORIZED,
            "authentication_required",
            "A browser session is required.",
            &id,
            json!({}),
        );
    };
    let Some(store) = state.account_store.as_ref() else {
        return error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "auth_unavailable",
            "Account service is unavailable.",
            &id,
            json!({}),
        );
    };
    let owner = match store.browser_session_user(&token_hash(cookie)).await {
        Ok(Some(owner)) => owner,
        Ok(None) => {
            return error_response(
                StatusCode::UNAUTHORIZED,
                "authentication_required",
                "A browser session is required.",
                &id,
                json!({}),
            );
        }
        Err(_) => {
            return error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "auth_unavailable",
                "Account service is unavailable.",
                &id,
                json!({}),
            );
        }
    };
    no_store_json_response(dashboard_service(&state).snapshot(owner).await, &id)
}
