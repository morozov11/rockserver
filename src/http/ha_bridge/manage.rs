//! Browser self-service for owner-scoped HA credentials and publication policy.

use axum::{
    Json,
    body::{Body, to_bytes},
    extract::{State, rejection::JsonRejection},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::ha_bridge::{credential_hash, valid_selection};

use super::super::{
    account::browser_mutation_owner,
    state::AppState,
    transport::{error_response, no_store_json_response, request_id, with_request_id},
};

const MAX_RECORDING_SETTINGS_BODY_BYTES: usize = 16 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProvisionRequest {
    sensors: Vec<String>,
    weather_entity: String,
}

#[derive(Serialize)]
struct CredentialResponse {
    credential: String,
}

/// Issues a replacement credential once to the signed-in owner after CSRF and policy checks.
pub(crate) async fn provision(
    State(state): State<AppState>,
    headers: HeaderMap,
    payload: Result<Json<ProvisionRequest>, JsonRejection>,
) -> Response {
    let id = request_id(&headers);
    let owner = match browser_mutation_owner(&state, &headers, &id).await {
        Ok(owner) => owner,
        Err(response) => return *response,
    };
    let Json(payload) = match payload {
        Ok(value) => value,
        Err(_) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "Invalid Home Assistant selection.",
                &id,
                json!({}),
            );
        }
    };
    if !valid_selection(&payload.sensors, &payload.weather_entity) {
        return error_response(
            StatusCode::BAD_REQUEST,
            "invalid_selection",
            "Select at most 128 unique sensor IDs and one weather ID.",
            &id,
            json!({}),
        );
    }
    let Some(store) = state.ha_bridge.as_ref() else {
        return unavailable(&id);
    };
    let mut bytes = [0_u8; 32];
    if SystemRandom::new().fill(&mut bytes).is_err() {
        return unavailable(&id);
    }
    let credential = format!(
        "ha1.{}",
        bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    );
    match store
        .provision(
            owner,
            &credential_hash(&credential),
            &payload.sensors,
            &payload.weather_entity,
        )
        .await
    {
        Ok(true) => {
            state.recording_bridge.disconnect_owner(owner);
            no_store_json_response(CredentialResponse { credential }, &id)
        }
        Ok(false) => error_response(
            StatusCode::UNAUTHORIZED,
            "authentication_required",
            "An active account is required.",
            &id,
            json!({}),
        ),
        Err(_) => unavailable(&id),
    }
}

/// Saves an active owner's entity selection while retaining its existing HA credential.
pub(crate) async fn update_selection(
    State(state): State<AppState>,
    headers: HeaderMap,
    payload: Result<Json<ProvisionRequest>, JsonRejection>,
) -> Response {
    let id = request_id(&headers);
    let owner = match browser_mutation_owner(&state, &headers, &id).await {
        Ok(owner) => owner,
        Err(response) => return *response,
    };
    let Json(payload) = match payload {
        Ok(value) => value,
        Err(_) => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "Invalid Home Assistant selection.",
                &id,
                json!({}),
            );
        }
    };
    if !valid_selection(&payload.sensors, &payload.weather_entity) {
        return error_response(
            StatusCode::BAD_REQUEST,
            "invalid_selection",
            "Select at most 128 unique sensor IDs and one weather ID.",
            &id,
            json!({}),
        );
    }
    let Some(store) = state.ha_bridge.as_ref() else {
        return unavailable(&id);
    };
    match store
        .update_selection(owner, &payload.sensors, &payload.weather_entity)
        .await
    {
        Ok(true) => {
            state.recording_bridge.disconnect_owner(owner);
            with_request_id(StatusCode::NO_CONTENT.into_response(), &id)
        }
        Ok(false) => error_response(
            StatusCode::NOT_FOUND,
            "integration_not_found",
            "Home Assistant is not connected.",
            &id,
            json!({}),
        ),
        Err(_) => unavailable(&id),
    }
}

/// Revokes the signed-in owner's credential and hides its HA observations.
pub(crate) async fn revoke(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let id = request_id(&headers);
    let owner = match browser_mutation_owner(&state, &headers, &id).await {
        Ok(owner) => owner,
        Err(response) => return *response,
    };
    let Some(store) = state.ha_bridge.as_ref() else {
        return unavailable(&id);
    };
    match store.revoke(owner).await {
        Ok(()) => {
            state.recording_bridge.disconnect_owner(owner);
            with_request_id(StatusCode::NO_CONTENT.into_response(), &id)
        }
        Err(_) => unavailable(&id),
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RecordingSettingsRequest {
    enabled: bool,
}

// Parses the settings body directly from bytes so duplicate keys are rejected as malformed
// instead of being silently collapsed by a generic JSON value pass.
async fn parse_recording_settings(
    headers: &HeaderMap,
    body: Body,
    request_id: &str,
) -> Result<RecordingSettingsRequest, Box<Response>> {
    let is_json = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value.split(';').next().is_some_and(|media_type| {
                media_type.trim().eq_ignore_ascii_case("application/json")
            })
        });
    if !is_json {
        return Err(Box::new(error_response(
            StatusCode::BAD_REQUEST,
            "malformed_request",
            "Request body must contain valid JSON.",
            request_id,
            json!({"content_type": "application/json is required"}),
        )));
    }
    let bytes = to_bytes(body, MAX_RECORDING_SETTINGS_BODY_BYTES)
        .await
        .map_err(|_| {
            Box::new(error_response(
                StatusCode::PAYLOAD_TOO_LARGE,
                "request_too_large",
                "Request body exceeds the allowed size.",
                request_id,
                json!({"max_bytes": MAX_RECORDING_SETTINGS_BODY_BYTES}),
            ))
        })?;
    serde_json::from_slice::<RecordingSettingsRequest>(&bytes).map_err(|_| {
        Box::new(error_response(
            StatusCode::BAD_REQUEST,
            "malformed_request",
            "Request body must contain only an enabled boolean.",
            request_id,
            json!({"field": "body"}),
        ))
    })
}

/// Persists the signed-in owner's track-recording opt-in and pushes it to an online bridge.
///
/// The owner is derived from the browser cookie and its CSRF proof; the request body must be
/// exactly `{"enabled": bool}`. Without an active HA integration the update is rejected with the
/// same `404 integration_not_found` contract as selection updates. A saved value is pushed to an
/// online v2 bridge and otherwise applies on its next welcome.
pub(crate) async fn update_recording(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let id = request_id(&headers);
    let owner = match browser_mutation_owner(&state, &headers, &id).await {
        Ok(owner) => owner,
        Err(response) => return *response,
    };
    let payload = match parse_recording_settings(&headers, body, &id).await {
        Ok(payload) => payload,
        Err(response) => return *response,
    };
    let Some(store) = state.recording_store.as_ref() else {
        return unavailable(&id);
    };
    match store
        .set_record_tracks_enabled(owner, payload.enabled)
        .await
    {
        Ok(true) => {
            let pushed = state.recording_bridge.push_settings(owner, payload.enabled);
            tracing::debug!(
                request_id = %id,
                endpoint = "browser_ha_recording",
                status = 204,
                pushed,
                "track recording setting saved"
            );
            let mut response = with_request_id(StatusCode::NO_CONTENT.into_response(), &id);
            response
                .headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            response
        }
        Ok(false) => error_response(
            StatusCode::NOT_FOUND,
            "integration_not_found",
            "Home Assistant is not connected.",
            &id,
            json!({}),
        ),
        Err(_) => unavailable(&id),
    }
}
