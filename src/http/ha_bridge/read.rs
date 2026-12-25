//! Browser-cookie reads of the owner's HA bridge projections.

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::Response,
};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ha_bridge::BridgeOverview, integration_reads::read_ha_owner};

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
    let cookie_hash = token_hash(cookie);
    // Production wires the shared resolver to the same account store; builders that only
    // configure `with_account_store` keep the direct store lookup.
    let resolved = if let Some(resolver) = state.browser_session_resolver.as_ref() {
        resolver.resolve_browser_session_user(&cookie_hash).await
    } else if let Some(accounts) = state.account_store.as_ref() {
        accounts
            .browser_session_user(&cookie_hash)
            .await
            .map_err(|_| ())
    } else {
        return Err(Box::new(unavailable(id)));
    };
    match resolved {
        Ok(Some(owner)) => Ok(owner),
        Ok(None) => Err(Box::new(error_response(
            StatusCode::UNAUTHORIZED,
            "authentication_required",
            "A browser session is required.",
            id,
            json!({}),
        ))),
        Err(()) => Err(Box::new(unavailable(id))),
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

#[derive(Serialize)]
struct HomeAssistantOverviewDto {
    #[serde(flatten)]
    overview: BridgeOverview,
    recording: RecordingStatusDto,
}

#[derive(Serialize)]
struct RecordingStatusDto {
    enabled: bool,
    bridge_online: bool,
    capabilities: Vec<&'static str>,
    ready: bool,
    reason: Option<&'static str>,
}

// Reads the persisted opt-in under a bounded timeout; a missing or failing store reports
// unavailable without failing the overview request.
async fn record_tracks_enabled(state: &AppState, owner: Uuid) -> (bool, bool) {
    let Some(store) = state.recording_store.as_deref() else {
        return (false, false);
    };
    match tokio::time::timeout(
        state.recording_bridge.timeouts().settings_read,
        store.record_tracks_enabled(owner),
    )
    .await
    {
        Ok(Ok(enabled)) => (enabled, true),
        _ => (false, false),
    }
}

async fn recording_status(state: &AppState, owner: Uuid, connected: bool) -> RecordingStatusDto {
    let (enabled, store_available) = record_tracks_enabled(state, owner).await;
    // Snapshot presence and capabilities together under one registry lock after the bounded
    // settings read so `bridge_online`, `capabilities`, `ready` and `reason` cannot describe
    // different bridge states when a disconnect or reconnect happens during the store await.
    let active = state.recording_bridge.active_capabilities(owner);
    let bridge_online = active.is_some();
    let mut capabilities = Vec::new();
    if let Some(active) = active {
        if active.passthrough {
            capabilities.push("passthrough");
        }
        if active.ogg_transcode {
            capabilities.push("ogg_transcode");
        }
    }
    let passthrough_ready = active.is_some_and(|active| active.passthrough);
    let ready = connected && bridge_online && enabled && passthrough_ready;
    let reason = if !store_available {
        Some("store_unavailable")
    } else if !connected {
        Some("integration_not_connected")
    } else if !enabled {
        Some("disabled")
    } else if !bridge_online {
        Some("bridge_offline")
    } else if !passthrough_ready {
        Some("capability_missing")
    } else {
        None
    };
    RecordingStatusDto {
        enabled,
        bridge_online,
        capabilities,
        ready,
        reason,
    }
}

/// Returns the signed-in owner's integration, sensor, weather and recording read model.
pub(crate) async fn overview(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let id = request_id(&headers);
    let owner = match owner(&state, &headers, &id).await {
        Ok(owner) => owner,
        Err(response) => return *response,
    };
    let Some(store) = state.ha_bridge.as_ref() else {
        return unavailable(&id);
    };
    let value = match read_ha_owner(store.as_ref(), owner).await {
        Ok(value) => value,
        Err(_) => return unavailable(&id),
    };
    let connected = value.connected;
    let recording = recording_status(&state, owner, connected).await;
    no_store_json_response(
        HomeAssistantOverviewDto {
            overview: value.into_overview(),
            recording,
        },
        &id,
    )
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
