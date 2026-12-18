//! Execution of one structured voice command for a device session.
//!
//! Shared by the public voice WebSocket and the device-control ingest channel:
//! favourites are account data, station searches execute nothing server-side, and
//! every other intent routes through the command router like a manual command.

use std::time::Duration;

use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

use crate::{
    device_control::{
        CommandId, Device, DeviceId, DeviceManifest, DeviceRole, SurfaceKind, Timestamp,
    },
    device_control_auth::DeviceControlPrincipal,
    device_control_intent::{
        CurrentTarget, DirectoryDevice, DirectoryProjection, ResolutionActor, ResolutionContext,
        ResolutionRequest, ResolutionResult,
    },
    search::{SearchConstraints, SearchOutcome},
    voice::{Intent as VoiceIntent, RadioQuery, VoiceCommand},
};

use super::super::super::state::AppState;
use super::super::protocol::VoiceStreamErrorCode;
use super::favourites::execute_add_favourite;
use super::intent_mapping::{device_user_intent, map_command_error, map_intent_error};
use super::query::device_search_query;
use super::{DeviceCommandScope, DeviceVoiceOutcome};

/// Executes one structured voice command for a device session and returns its
/// terminal outcome; framing is left to the calling transport.
pub(crate) async fn dispatch_device_command(
    state: &AppState,
    principal: &DeviceControlPrincipal,
    scope: DeviceCommandScope,
    command: &VoiceCommand,
    command_text: &str,
) -> DeviceVoiceOutcome {
    match command.intent {
        VoiceIntent::AddFavorite => execute_add_favourite(state, principal).await,
        VoiceIntent::PlayRadio => {
            let Some(filters) = command.query.as_ref() else {
                return DeviceVoiceOutcome::Failed {
                    code: VoiceStreamErrorCode::InvalidPayload,
                    message: "The radio search command is invalid.",
                };
            };
            execute_station_search(state, command_text, filters, &scope).await
        }
        _ => execute_control_command(state, &scope, principal, command).await,
    }
}

/// Validates and executes one client-claimed, already-structured voice command
/// received on the device-control channel (owner decision 8, third input form).
///
/// The payload is treated as untrusted: the shared [`VoiceCommand::validate`]
/// invariants and the voice-surface manifest checks run before any execution.
/// The source is labelled `client_claimed` because client attribution cannot be
/// proven; the public voice WebSocket never accepts structured commands.
pub(crate) async fn execute_client_claimed_command(
    state: &AppState,
    principal: &DeviceControlPrincipal,
    manifest: &DeviceManifest,
    command: VoiceCommand,
    locale: &str,
    request_id: &str,
) -> DeviceVoiceOutcome {
    let voice_surface = manifest
        .surfaces
        .iter()
        .any(|surface| surface.surface_id == "voice.main" && surface.kind == SurfaceKind::Voice);
    if !manifest.roles.contains(&DeviceRole::VoiceEndpoint) || !voice_surface {
        return DeviceVoiceOutcome::Failed {
            code: VoiceStreamErrorCode::CapabilityNotSupported,
            message: "The source device does not support this voice surface.",
        };
    }
    let command = match command.validate() {
        Ok(command) => command,
        Err(_) => {
            return DeviceVoiceOutcome::Failed {
                code: VoiceStreamErrorCode::InvalidPayload,
                message: "The voice command is invalid.",
            };
        }
    };
    if command.intent == VoiceIntent::Unknown {
        return DeviceVoiceOutcome::Failed {
            code: VoiceStreamErrorCode::UnsupportedIntent,
            message: "This voice intent is not supported.",
        };
    }
    tracing::info!(
        %request_id,
        endpoint = "voice_command_ingest",
        source = "client_claimed",
        intent = ?command.intent,
        "device voice command accepted"
    );
    // No transcript exists for a ready command: ranking terms come from the
    // interpreted filters alone.
    dispatch_device_command(
        state,
        principal,
        DeviceCommandScope::for_ingest(request_id, locale),
        &command,
        "",
    )
    .await
}

/// Runs the ranked station search for a device `play_radio` command.
///
/// Interpreted filters stay authoritative; transcript terms only seed ranking
/// tags. An empty result is a terminal `station_not_found` for device sessions.
async fn execute_station_search(
    state: &AppState,
    command_text: &str,
    filters: &RadioQuery,
    scope: &DeviceCommandScope,
) -> DeviceVoiceOutcome {
    let query = device_search_query(command_text, &scope.locale, filters);
    let constraints = SearchConstraints {
        limit: scope.limit,
        offset: 0,
        excluded_station_ids: scope.exclude_station_ids.clone(),
    };
    let stations = match tokio::time::timeout(
        state.voice_command_timeout,
        state.search_service.search(&query, &constraints),
    )
    .await
    {
        Ok(Ok(stations)) => stations,
        Ok(Err(_)) => {
            tracing::warn!(endpoint = "voice_device", "device voice search failed");
            return DeviceVoiceOutcome::Failed {
                code: VoiceStreamErrorCode::SearchUnavailable,
                message: "Station search is temporarily unavailable.",
            };
        }
        Err(_) => {
            tracing::info!(
                event = "search_timeout",
                endpoint = "voice_device",
                "search timed out"
            );
            crate::metrics::Registry::global().record_counter(
                &crate::metrics::VOICE_SEARCH_TIMEOUTS,
                &[("endpoint", "voice_device")],
                1,
            );
            return DeviceVoiceOutcome::Failed {
                code: VoiceStreamErrorCode::SearchTimeout,
                message: "Voice command search timed out.",
            };
        }
    };
    if stations.is_empty() {
        return DeviceVoiceOutcome::Failed {
            code: VoiceStreamErrorCode::StationNotFound,
            message: "No matching station was found.",
        };
    }
    let total = stations
        .first()
        .and_then(|station| station.total_matches)
        .unwrap_or(stations.len());
    DeviceVoiceOutcome::Search(Box::new(SearchOutcome {
        query,
        stations,
        total,
    }))
}

/// Resolves a control intent, routes it through the command router, and polls
/// the durable lifecycle for the terminal status.
async fn execute_control_command(
    state: &AppState,
    scope: &DeviceCommandScope,
    principal: &DeviceControlPrincipal,
    command: &VoiceCommand,
) -> DeviceVoiceOutcome {
    let intent = match device_user_intent(command, principal.device_id) {
        Ok(intent) => intent,
        Err((code, message)) => {
            return DeviceVoiceOutcome::Failed { code, message };
        }
    };
    // The executed intent echoes back to the client from the input voice command;
    // the resolved protocol command carries no intent field of its own.
    let executed_intent = command.intent;
    let Some(active) = state
        .control_registry
        .active_for(principal.user_id, principal.device_id)
    else {
        return DeviceVoiceOutcome::Failed {
            code: VoiceStreamErrorCode::TargetOffline,
            message: "The target device is offline.",
        };
    };
    let target = DeviceId(principal.device_id);
    let command_id = CommandId(Uuid::new_v4());
    let resolution = crate::device_control_intent::resolve(
        &ResolutionRequest {
            actor: ResolutionActor {
                user_id: principal.user_id,
                scopes: active.scopes.clone(),
            },
            directory: DirectoryProjection {
                owner_id: principal.user_id,
                devices: vec![DirectoryDevice {
                    device: Device {
                        device_id: target,
                        display_name: "Voice device".to_owned(),
                        device_type: "device".to_owned(),
                    },
                    manifest: active.manifest.clone(),
                    online: true,
                    runtime_state: state
                        .control_state_hub
                        .device_state(principal.user_id, target)
                        .map(|snapshot| snapshot.state),
                    entity_states: Vec::new(),
                }],
            },
            command_id,
            received_at: timestamp_now(),
            context: ResolutionContext {
                // A device voice session is spoken on `voice.main`, which is not
                // a display target: leave the surface unset so display intents
                // (now_playing, show_sensors) select the sole display surface
                // from the manifest instead of narrowing to `voice.main`.
                current_target: Some(CurrentTarget {
                    device_id: Some(target),
                    surface_id: None,
                }),
                canonical_areas: Vec::new(),
            },
        },
        &intent,
    );
    let command = match resolution {
        ResolutionResult::Plan(mut plan) if plan.commands.len() == 1 => plan.commands.remove(0),
        ResolutionResult::Clarification(_) => {
            return DeviceVoiceOutcome::Failed {
                code: VoiceStreamErrorCode::ClarificationRequired,
                message: "The voice command needs clarification.",
            };
        }
        ResolutionResult::Confirmation(_) => {
            return DeviceVoiceOutcome::Failed {
                code: VoiceStreamErrorCode::UnsupportedIntent,
                message: "This voice intent is not supported.",
            };
        }
        ResolutionResult::Error(error) => {
            let (code, message) = map_intent_error(error.code);
            return DeviceVoiceOutcome::Failed { code, message };
        }
        ResolutionResult::Plan(_) => {
            return DeviceVoiceOutcome::Failed {
                code: VoiceStreamErrorCode::InternalError,
                message: "The voice command could not be executed.",
            };
        }
    };
    let target_device_id = command.target.device_id;
    if let Err(error) = state
        .control_commands
        .submit(
            &state.control_registry,
            state.control_store.as_ref(),
            principal.user_id,
            principal.device_id,
            active.connection_id,
            scope.request_id.clone(),
            command,
        )
        .await
    {
        let (code, message) = map_command_error(error.code);
        return DeviceVoiceOutcome::Failed { code, message };
    }
    let Some(store) = state.control_store.as_ref() else {
        return DeviceVoiceOutcome::Failed {
            code: VoiceStreamErrorCode::PersistenceUnavailable,
            message: "Voice command state is temporarily unavailable.",
        };
    };
    let result = tokio::time::timeout(Duration::from_secs(31), async {
        loop {
            match store
                .load_command(principal.user_id, target_device_id, command_id)
                .await
            {
                Ok(Some(lifecycle)) => {
                    if let Some(result) = lifecycle.result {
                        break Ok(result);
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                Ok(_) => tokio::time::sleep(Duration::from_millis(20)).await,
                Err(_) => break Err(VoiceStreamErrorCode::PersistenceUnavailable),
            }
        }
    })
    .await;
    match result {
        Ok(Ok(result)) => DeviceVoiceOutcome::Executed {
            status: result.status,
            intent: executed_intent,
        },
        Ok(Err(code)) => DeviceVoiceOutcome::Failed {
            code,
            message: "Voice command state is temporarily unavailable.",
        },
        Err(_) => DeviceVoiceOutcome::Failed {
            code: VoiceStreamErrorCode::CommandTimeout,
            message: "The device command timed out.",
        },
    }
}

/// Current UTC time as a device-control timestamp, stamped on the resolution request.
fn timestamp_now() -> Timestamp {
    Timestamp::parse(
        OffsetDateTime::now_utc()
            .format(&Rfc3339)
            .expect("RFC3339 format is valid"),
    )
    .expect("server timestamp is valid")
}
