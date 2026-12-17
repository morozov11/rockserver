//! Device voice sessions on the public voice WebSocket.
//!
//! Admits a device session against its manifest, interprets the final transcript,
//! and frames the outcome. Execution of the structured command is shared with the
//! device-control ingest channel and lives in [`execution`].

use std::collections::BTreeSet;

use axum::extract::ws::WebSocket;
use serde_json::json;

use crate::{
    device_control::{CommandStatus, DeviceCapability, DeviceManifest, DeviceRole, SurfaceKind},
    device_control_auth::DeviceControlPrincipal,
    search::SearchOutcome,
    voice::Intent as VoiceIntent,
};

use super::super::{
    state::AppState,
    transport::{NormalizedQueryDto, StationResultDto},
};
use super::protocol::{
    DEFAULT_STREAM_OPERATION_TIMEOUT, ValidatedVoiceStreamStart, VoiceStreamErrorCode,
    VoiceStreamResultPayload, VoiceStreamServerEvent, send_stream_error, send_stream_event,
};

#[path = "device/execution.rs"]
mod execution;
#[path = "device/favourites.rs"]
mod favourites;
#[path = "device/intent_mapping.rs"]
mod intent_mapping;
#[path = "device/query.rs"]
mod query;
#[cfg(test)]
#[path = "device/tests.rs"]
mod tests;

use execution::dispatch_device_command;
pub(crate) use execution::execute_client_claimed_command;
use query::strip_wake_word;

/// Terminal outcome of executing one structured voice command for a device session.
///
/// Transport-agnostic: the public voice WebSocket and the device-control ingest
/// channel frame the same outcomes with their own wire events.
pub(crate) enum DeviceVoiceOutcome {
    /// A control command or favourite write completed with its terminal status.
    Executed {
        /// Terminal lifecycle status reported by the command router.
        status: CommandStatus,
        /// The intent that was executed.
        intent: VoiceIntent,
    },
    /// A station search completed with the ranked outcome for device autoplay.
    /// Boxed: the ranked list dwarfs the other variants.
    Search(Box<SearchOutcome>),
    /// Execution failed with a frozen public error code and message.
    Failed {
        /// Frozen public error code.
        code: VoiceStreamErrorCode,
        /// Public error message.
        message: &'static str,
    },
}

/// Where and for whom one structured voice command is executed.
///
/// Owned so the executor can run on a spawned task: the device-control channel
/// executes commands off its socket loop.
pub(crate) struct DeviceCommandScope {
    /// Correlation id forwarded to the command router and the logs.
    request_id: String,
    /// Surface the command was spoken on, when the session announced one.
    surface_id: Option<String>,
    /// Locale used for ranking terms and command interpretation.
    locale: String,
    /// Maximum number of ranked stations returned by a search.
    limit: usize,
    /// Stations a search must skip.
    exclude_station_ids: BTreeSet<String>,
}

impl DeviceCommandScope {
    /// Scope of a voice WebSocket session: the client's start frame applies.
    fn for_stream(request_id: &str, start: &ValidatedVoiceStreamStart) -> Self {
        Self {
            request_id: request_id.to_owned(),
            surface_id: start.surface_id.clone(),
            locale: start.locale.clone(),
            limit: start.limit,
            exclude_station_ids: start.exclude_station_ids.clone(),
        }
    }

    /// Scope of a client-claimed command on the device-control channel.
    ///
    /// No transcript or start frame exists: the command always targets the
    /// `voice.main` surface and uses the device autoplay limit of the stream path.
    fn for_ingest(request_id: &str, locale: &str) -> Self {
        Self {
            request_id: request_id.to_owned(),
            surface_id: Some("voice.main".to_owned()),
            locale: locale.to_owned(),
            limit: 10,
            exclude_station_ids: BTreeSet::new(),
        }
    }
}

/// Validates that an authenticated device has declared voice input capabilities and the voice.main surface.
pub(super) fn validate_device_voice_start(
    state: &AppState,
    principal: DeviceControlPrincipal,
    start: &ValidatedVoiceStreamStart,
) -> Result<(), (VoiceStreamErrorCode, &'static str)> {
    if start.surface_id.as_deref() != Some("voice.main") {
        return Err((
            VoiceStreamErrorCode::ValidationFailed,
            "A device voice session requires the voice.main surface.",
        ));
    }
    let active = state
        .control_registry
        .active_for(principal.user_id, principal.device_id)
        .ok_or((
            VoiceStreamErrorCode::TargetOffline,
            "The source device is offline.",
        ))?;
    voice_surface_admitted(&active.manifest)
        .then_some(())
        .ok_or((
            VoiceStreamErrorCode::CapabilityNotSupported,
            "The source device does not support this voice surface.",
        ))
}

/// A manifest admits voice sessions when the device declares the voice endpoint
/// role, the `voice.main` surface, and 16 kHz mono PCM voice input.
fn voice_surface_admitted(manifest: &DeviceManifest) -> bool {
    let voice_surface = manifest
        .surfaces
        .iter()
        .any(|surface| surface.surface_id == "voice.main" && surface.kind == SurfaceKind::Voice);
    let voice_input = manifest.capabilities.items.iter().any(|capability| {
        matches!(capability, DeviceCapability::VoiceInput { formats }
            if formats.iter().any(|format| format == "pcm16_mono_16000"))
    });
    manifest.roles.contains(&DeviceRole::VoiceEndpoint) && voice_surface && voice_input
}

/// Orchestrates intent resolution, command routing, and terminal result polling for a device voice command.
///
/// Returns whether the terminal frame was a success event (device result or
/// ranked result); the caller measures the `commit` → result latency only for
/// that path.
pub(super) async fn finish_device_voice(
    socket: &mut WebSocket,
    state: &AppState,
    request_id: &str,
    start: &ValidatedVoiceStreamStart,
    principal: DeviceControlPrincipal,
    transcript: String,
) -> bool {
    // Devices are addressed by a spoken wake word that the recognizer often
    // glues to the command ("Роксерверрок"): strip it before classification
    // and ranking so the interpreter sees only the command itself.
    let command_text = strip_wake_word(&transcript);
    if command_text.is_empty() {
        // Only the wake word was captured (the user paused before the command
        // or it stayed under the recognition threshold): ask for the command
        // instead of failing interpretation with "intent_resolution_failed".
        let _ = send_stream_error(
            socket,
            request_id,
            VoiceStreamErrorCode::ClarificationRequired,
            "Say the command after the wake word.",
            json!({}),
        )
        .await;
        return false;
    }
    let voice_command = match tokio::time::timeout(
        DEFAULT_STREAM_OPERATION_TIMEOUT,
        state
            .voice_command_interpreter
            .interpret(&command_text, &start.locale),
    )
    .await
    {
        Ok(Ok(command)) => command,
        Ok(Err(_)) | Err(_) => {
            let _ = send_stream_error(
                socket,
                request_id,
                VoiceStreamErrorCode::IntentResolutionFailed,
                "The voice intent could not be resolved.",
                json!({}),
            )
            .await;
            return false;
        }
    };
    let outcome = dispatch_device_command(
        state,
        &principal,
        DeviceCommandScope::for_stream(request_id, start),
        &voice_command,
        &command_text,
    )
    .await;
    frame_device_outcome(socket, request_id, &transcript, outcome).await
}

/// Frames one device-command outcome as the terminal public voice WebSocket event.
///
/// Returns whether the terminal frame was a success event.
async fn frame_device_outcome(
    socket: &mut WebSocket,
    request_id: &str,
    transcript: &str,
    outcome: DeviceVoiceOutcome,
) -> bool {
    match outcome {
        DeviceVoiceOutcome::Executed { status, intent } => send_stream_event(
            socket,
            &VoiceStreamServerEvent::DeviceResult {
                request_id: request_id.to_owned(),
                status,
                intent,
            },
        )
        .await
        .is_ok(),
        DeviceVoiceOutcome::Search(outcome) => {
            let outcome = *outcome;
            let stations = outcome
                .stations
                .iter()
                .map(StationResultDto::from)
                .collect::<Vec<_>>();
            tracing::info!(%request_id, stations = stations.len(), "voice transcript search completed");
            let selected_station = stations.first().cloned();
            send_stream_event(
                socket,
                &VoiceStreamServerEvent::Result {
                    result: Box::new(VoiceStreamResultPayload {
                        request_id: request_id.to_owned(),
                        intent: Some(VoiceIntent::PlayRadio),
                        transcript: transcript.to_owned(),
                        normalized_query: NormalizedQueryDto::from(outcome.query),
                        selected_station,
                        stations,
                    }),
                },
            )
            .await
            .is_ok()
        }
        DeviceVoiceOutcome::Failed { code, message } => {
            let _ = send_stream_error(socket, request_id, code, message, json!({})).await;
            false
        }
    }
}
