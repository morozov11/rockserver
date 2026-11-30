//! Client-claimed structured voice commands on the control channel (voice input form 3).
//!
//! A registered voice-capable device may submit an already-structured
//! [`VoiceCommand`] instead of audio. The payload is untrusted: it is validated by
//! the shared command invariants and executed off the socket's select loop, because
//! command polling may take seconds and must not delay heartbeats.

use axum::extract::ws::WebSocket;
use uuid::Uuid;

use crate::{
    device_control::CommandStatus,
    device_control_auth::DeviceControlPrincipal,
    languages::resolve_communication_language,
    voice::{Intent, VoiceCommand},
};

use super::super::{
    state::AppState,
    transport::{NormalizedQueryDto, StationResultDto},
    voice::{DeviceVoiceOutcome, VoiceStreamErrorCode, execute_client_claimed_command},
};
use super::protocol::send_envelope;

/// Voice commands one connection may execute at the same time.
///
/// Bounds the work a single device can queue; the completion channel capacity is
/// the same number, so a full channel rejects the next command immediately.
const MAX_IN_FLIGHT: usize = 4;

/// Terminal result of one client-claimed structured voice command.
///
/// `intent` and `status` echo the executed intent; `play_radio` additionally carries
/// the ranked station list for device autoplay. `message_id` echoes the ingested
/// envelope so devices correlate replies without extra state.
#[derive(serde::Serialize)]
struct VoiceCommandResultPayload {
    message_id: Uuid,
    intent: Intent,
    status: CommandStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    normalized_query: Option<NormalizedQueryDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    selected_station: Option<StationResultDto>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    stations: Vec<StationResultDto>,
}

/// Rejection of one client-claimed structured voice command.
#[derive(serde::Serialize)]
struct VoiceCommandErrorPayload {
    message_id: Uuid,
    code: String,
    message: &'static str,
}

/// Completion of one client-claimed voice command executed off the select loop.
pub(super) struct VoiceIngestCompletion {
    message_id: Uuid,
    outcome: DeviceVoiceOutcome,
}

/// Sender side of the completion channel with the per-connection in-flight budget.
#[derive(Clone)]
pub(super) struct VoiceIngestSender {
    completions: tokio::sync::mpsc::Sender<VoiceIngestCompletion>,
    budget: std::sync::Arc<tokio::sync::Semaphore>,
}

/// Creates the completion channel shared by the socket loop and ingest tasks.
///
/// The channel capacity equals the in-flight budget, so every running command can
/// always report without waiting on the socket loop to drain older completions.
pub(super) fn completion_channel() -> (
    VoiceIngestSender,
    tokio::sync::mpsc::Receiver<VoiceIngestCompletion>,
) {
    let (completions, receiver) = tokio::sync::mpsc::channel(MAX_IN_FLIGHT);
    (
        VoiceIngestSender {
            completions,
            budget: std::sync::Arc::new(tokio::sync::Semaphore::new(MAX_IN_FLIGHT)),
        },
        receiver,
    )
}

/// Everything one ingest task needs, captured from the connection's current state.
pub(super) struct VoiceIngestContext {
    state: AppState,
    principal: DeviceControlPrincipal,
    manifest: crate::device_control::DeviceManifest,
    sender: VoiceIngestSender,
}

/// Captures the connection state a command is executed against.
pub(super) fn context(
    state: &AppState,
    principal: DeviceControlPrincipal,
    manifest: &crate::device_control::DeviceManifest,
    sender: &VoiceIngestSender,
) -> VoiceIngestContext {
    VoiceIngestContext {
        state: state.clone(),
        principal,
        manifest: manifest.clone(),
        sender: sender.clone(),
    }
}

/// Validates the envelope payload, then starts executing one structured command.
///
/// Malformed payloads and a full in-flight budget are answered inline; anything
/// else is executed by a spawned task that reports back on the completion channel.
/// A task holds its budget slot until it has reported, which bounds the work one
/// connection can queue no matter how fast the device submits commands.
pub(super) async fn handle(
    socket: &mut WebSocket,
    message_id: Uuid,
    payload: serde_json::Value,
    context: VoiceIngestContext,
) {
    let VoiceIngestContext {
        state,
        principal,
        manifest,
        sender,
    } = context;
    let command = match serde_json::from_value::<VoiceCommand>(payload) {
        Ok(command) => command,
        Err(_) => return reject(socket, message_id, "invalid_payload", PAYLOAD_MESSAGE).await,
    };
    let Ok(slot) = sender.budget.clone().try_acquire_owned() else {
        tracing::warn!(
            endpoint = "voice_command_ingest",
            "device voice command budget is full"
        );
        return reject(socket, message_id, "too_many_in_flight", BUSY_MESSAGE).await;
    };
    let request_id = message_id.to_string();
    tokio::spawn(async move {
        let locale = resolve_ingest_language(&state, principal.user_id).await;
        let outcome = execute_client_claimed_command(
            &state,
            &principal,
            &manifest,
            command,
            &locale,
            &request_id,
        )
        .await;
        let _ = sender
            .completions
            .send(VoiceIngestCompletion {
                message_id,
                outcome,
            })
            .await;
        drop(slot);
    });
}

/// Frames one ingest completion as the `voice.command_result` or
/// `voice.command_error` reply envelope.
pub(super) async fn frame(
    socket: &mut WebSocket,
    completion: VoiceIngestCompletion,
) -> Result<(), ()> {
    let VoiceIngestCompletion {
        message_id,
        outcome,
    } = completion;
    match outcome {
        DeviceVoiceOutcome::Executed { status, intent } => {
            send_envelope(
                socket,
                "voice.command_result",
                VoiceCommandResultPayload {
                    message_id,
                    intent,
                    status,
                    normalized_query: None,
                    selected_station: None,
                    stations: Vec::new(),
                },
            )
            .await
        }
        DeviceVoiceOutcome::Search(outcome) => {
            let outcome = *outcome;
            let stations = outcome
                .stations
                .iter()
                .map(StationResultDto::from)
                .collect::<Vec<_>>();
            let selected_station = stations.first().cloned();
            send_envelope(
                socket,
                "voice.command_result",
                VoiceCommandResultPayload {
                    message_id,
                    intent: Intent::PlayRadio,
                    status: CommandStatus::Succeeded,
                    normalized_query: Some(NormalizedQueryDto::from(outcome.query)),
                    selected_station,
                    stations,
                },
            )
            .await
        }
        DeviceVoiceOutcome::Failed { code, message } => {
            send_envelope(
                socket,
                "voice.command_error",
                VoiceCommandErrorPayload {
                    message_id,
                    code: voice_error_code(code),
                    message,
                },
            )
            .await
        }
    }
}

const PAYLOAD_MESSAGE: &str = "The voice command is invalid.";
const BUSY_MESSAGE: &str = "The device is busy.";

/// Answers one rejected command without executing anything.
async fn reject(socket: &mut WebSocket, message_id: Uuid, code: &str, message: &'static str) {
    let _ = send_envelope(
        socket,
        "voice.command_error",
        VoiceCommandErrorPayload {
            message_id,
            code: code.to_owned(),
            message,
        },
    )
    .await;
}

/// Resolves the ingest locale through the E5 account chain (account setting → `"en"`).
///
/// Structured commands carry no request locale, so only the account preference
/// applies before the default.
async fn resolve_ingest_language(state: &AppState, user_id: Uuid) -> String {
    let published = state.language_intersection.published_language_codes().await;
    let account_language = match state.account_store.as_ref() {
        Some(store) => store.user_language(user_id).await.ok().flatten(),
        None => None,
    };
    resolve_communication_language(account_language.as_deref(), None, None, &published)
}

/// Serializes one frozen public voice error code as its snake_case wire name.
fn voice_error_code(code: VoiceStreamErrorCode) -> String {
    serde_json::to_value(code)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_else(|| "internal_error".to_owned())
}

#[cfg(test)]
#[path = "voice_ingest_tests.rs"]
mod tests;
