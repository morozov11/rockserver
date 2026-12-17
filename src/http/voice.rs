//! Transcript and streaming voice HTTP/WebSocket handlers.
//!
//! Thin transport facade: session logic lives in [`stream`], the transcript
//! endpoint in [`transcript`], device command execution in [`device`], and the
//! wire DTOs with the frozen error vocabulary in [`protocol`].

use axum::{
    body::Body,
    extract::{State, WebSocketUpgrade},
    http::{HeaderMap, StatusCode},
    response::Response,
};
use serde_json::json;

use crate::device_control_auth::DeviceControlAuthenticationError;

use super::{
    account,
    control_auth::authenticate_control_ingress,
    state::AppState,
    transport::{
        error_response, request_id, request_rate_limit_scope, retry_after, unauthorized_response,
    },
};

#[path = "voice/device.rs"]
mod device;
#[path = "voice/mapping.rs"]
mod mapping;
#[path = "voice/protocol.rs"]
mod protocol;
#[path = "voice/search.rs"]
mod search;
#[path = "voice/stream.rs"]
mod stream;
#[path = "voice/transcript.rs"]
mod transcript;

pub(super) use protocol::VoiceSlot;

pub(crate) use device::{DeviceVoiceOutcome, execute_client_claimed_command};
pub(crate) use protocol::VoiceStreamErrorCode;

use protocol::{VOICE_COMMAND_LIMIT, VOICE_UPGRADE_LIMIT};
use stream::voice_stream_impl;
use transcript::voice_command_impl;

/// Upgrades an anonymous or authenticated request to the streaming voice WebSocket.
///
/// Two admission layers apply to anonymous upgrades: the process-wide voice
/// budget and the per-client budget (E10). The per-client scope is the
/// forwarded identity of a trusted proxy only; authenticated sessions scope by
/// their principal; direct peers share the fail-closed `direct-peer` scope.
pub(super) async fn voice_stream(
    State(state): State<AppState>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    if !headers.contains_key(axum::http::header::AUTHORIZATION) {
        return public_voice_stream(State(state), headers, upgrade).await;
    }
    let request_id = request_id(&headers);
    if state.is_authorized(&headers) {
        if let Err(response) = state.client_request_allowed(
            "voice_stream",
            "deployment-bearer",
            state.client_limits.voice_stream,
            &request_id,
        ) {
            return *response;
        }
        return voice_stream_impl(state, upgrade, request_id, None, None);
    }
    let Some(resolver) = state.control_session_resolver.as_ref() else {
        return unauthorized_response(&request_id);
    };
    let principal = match authenticate_control_ingress(&headers, resolver.as_ref()).await {
        Ok(principal) => principal,
        Err(DeviceControlAuthenticationError::InvalidCredential) => {
            return unauthorized_response(&request_id);
        }
        Err(DeviceControlAuthenticationError::Unavailable) => {
            return retry_after(
                error_response(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "control_auth_unavailable",
                    "Device authentication is temporarily unavailable.",
                    &request_id,
                    json!({}),
                ),
                1,
            );
        }
    };
    if let Err(response) = state.client_request_allowed(
        "voice_stream",
        &principal.device_id.to_string(),
        state.client_limits.voice_stream,
        &request_id,
    ) {
        return *response;
    }
    voice_stream_impl(state, upgrade, request_id, None, Some(principal))
}

/// Admits the approved anonymous WebSocket voice session without trusting forwarded headers.
pub(super) async fn public_voice_stream(
    State(state): State<AppState>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    let request_id = request_id(&headers);
    if let Err(response) =
        state.public_voice_request_allowed("voice_stream", VOICE_UPGRADE_LIMIT, &request_id)
    {
        return *response;
    }
    let client_scope = request_rate_limit_scope(&headers, state.trusted_proxy_token.as_deref());
    if let Err(response) = state.client_request_allowed(
        "voice_stream",
        &client_scope,
        state.client_limits.voice_stream,
        &request_id,
    ) {
        return *response;
    }
    let slot = match state.reserve_voice_slot(&request_id) {
        Ok(slot) => slot,
        Err(response) => return *response,
    };
    voice_stream_impl(state, upgrade, request_id, Some(slot), None)
}

/// Resolves an already-recognized voice transcript through the existing search service.
///
/// The route does not accept audio and does not call an STT provider. This keeps provider
/// credentials and audio-upload policy outside the stable JSON command contract. The
/// transcript is client-claimed and never logged; the recorded source label marks it
/// as «заявлено клиентом» for metrics (owner decision 8, second input form).
///
/// Two admission layers apply to anonymous calls: the process-wide voice budget
/// and the per-client budget (E10) scoped by the forwarded identity of a trusted
/// proxy; direct peers share the fail-closed `direct-peer` scope.
pub(super) async fn voice_command(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    if !headers.contains_key(axum::http::header::AUTHORIZATION) {
        return public_voice_command(State(state), headers, body).await;
    }
    let request_id = request_id(&headers);
    let client_scope = if state.is_authorized(&headers) {
        "deployment-bearer".to_owned()
    } else {
        match account::match_native_session(&state, &headers, &request_id).await {
            Some(session) => format!("account:{}", session.user_id),
            None => return unauthorized_response(&request_id),
        }
    };
    if let Err(response) = state.client_request_allowed(
        "voice_command",
        &client_scope,
        state.client_limits.voice_command,
        &request_id,
    ) {
        return *response;
    }
    voice_command_impl(state, headers, body, request_id, 50).await
}

/// Serves the approved anonymous, transcript-only voice command operation.
pub(super) async fn public_voice_command(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let request_id = request_id(&headers);
    if let Err(response) =
        state.public_voice_request_allowed("voice_command", VOICE_COMMAND_LIMIT, &request_id)
    {
        return *response;
    }
    let client_scope = request_rate_limit_scope(&headers, state.trusted_proxy_token.as_deref());
    if let Err(response) = state.client_request_allowed(
        "voice_command",
        &client_scope,
        state.client_limits.voice_command,
        &request_id,
    ) {
        return *response;
    }
    voice_command_impl(state, headers, body, request_id, 10).await
}
