//! Browser-cookie reads of the owner's HA bridge projections.

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::Response,
};
use serde_json::json;
use uuid::Uuid;

use crate::integration_reads::read_ha_owner;

use super::super::{
    state::AppState,
    transport::{
        cookie_value, error_response, no_store_json_response, request_id, token_hash,
        trusted_proxy_header_matches,
    },
};

// Both read endpoints use the same first-party owner boundary as Yandex Home.
// The error is boxed to keep the Result small (clippy 1.100 result_large_err).
async fn owner(state: &AppState, headers: &HeaderMap, id: &str) -> Result<Uuid, Box<Response>> {
    if !trusted_proxy_header_matches(headers, state.trusted_proxy_token.as_deref()) {
        return Err(Box::new(error_response(
            StatusCode::FORBIDDEN,
            "untrusted_request",
            "Trusted proxy is required.",
            id,
            json!({}),
        )));
    }
    let Some(cookie) = cookie_value(headers, "rockserver_browser") else {
        return Err(Box::new(error_response(
            StatusCode::UNAUTHORIZED,
            "authentication_required",
            "A browser session is required.",
            id,
            json!({}),
        )));
    };
    let Some(accounts) = state.account_store.as_ref() else {
        return Err(Box::new(unavailable(id)));
    };
    match accounts.browser_session_user(&token_hash(cookie)).await {
        Ok(Some(owner)) => Ok(owner),
        Ok(None) => Err(Box::new(error_response(
            StatusCode::UNAUTHORIZED,
            "authentication_required",
            "A browser session is required.",
            id,
            json!({}),
        ))),
        Err(_) => Err(Box::new(unavailable(id))),
    }
}

fn unavailable(id: &str) -> Response {
    error_response(
        StatusCode::SERVICE_UNAVAILABLE,
        "integration_unavailable",
        "Integration storage is unavailable.",
        id,
        json!({}),
    )
}

/// Returns the signed-in owner's integration, sensor and weather read model.
pub(crate) async fn overview(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let id = request_id(&headers);
    let owner = match owner(&state, &headers, &id).await {
        Ok(owner) => owner,
        Err(response) => return *response,
    };
    let Some(store) = state.ha_bridge.as_ref() else {
        return unavailable(&id);
    };
    match read_ha_owner(store.as_ref(), owner).await {
        Ok(value) => no_store_json_response(value.into_overview(), &id),
        Err(_) => unavailable(&id),
    }
}

/// Returns only the signed-in owner's last weather value with explicit freshness.
pub(crate) async fn weather(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let id = request_id(&headers);
    let owner = match owner(&state, &headers, &id).await {
        Ok(owner) => owner,
        Err(response) => return *response,
    };
    let Some(store) = state.ha_bridge.as_ref() else {
        return unavailable(&id);
    };
    match read_ha_owner(store.as_ref(), owner).await {
        Ok(value) => match value.into_weather() {
            Some(value) => no_store_json_response(value, &id),
            None => error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "weather_unavailable",
                "Home Assistant weather is unavailable.",
                &id,
                json!({}),
            ),
        },
        Err(_) => unavailable(&id),
    }
}
