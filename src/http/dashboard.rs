//! First-party browser endpoint for the owner's normalized dashboard snapshot.

use std::sync::Arc;

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::Response,
};
use serde_json::json;

use crate::dashboard::DashboardService;
use crate::integration_reads::{OwnerYandexHomeSource, YandexHomeSource};

use super::{
    state::AppState,
    transport::{
        cookie_value, error_response, no_store_json_response, request_id, token_hash,
        trusted_proxy_header_matches,
    },
};

/// Returns the signed-in owner's bounded weather, PC and Home snapshot with source attribution.
pub(super) async fn snapshot(State(state): State<AppState>, headers: HeaderMap) -> Response {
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
    let yandex = state
        .yandex_home
        .as_ref()
        .zip(state.account_store.as_ref())
        .map(|(client, accounts)| {
            Arc::new(OwnerYandexHomeSource::new(
                accounts.clone(),
                Arc::clone(client),
            )) as Arc<dyn YandexHomeSource>
        });
    let service = DashboardService::new(
        state.ha_bridge.clone(),
        yandex,
        state.dashboard_config.clone(),
    );
    no_store_json_response(service.snapshot(owner).await, &id)
}
