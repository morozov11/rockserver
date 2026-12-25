//! Inbound bridge message handlers with registration, epoch and capability invariants.

use std::sync::{Arc, Mutex};

use axum::extract::ws::WebSocket;
use serde_json::json;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::{
    ha_bridge::{
        BridgePrincipal, BridgeStore, IngestOutcome, SensorBatch, WeatherBatch, validate_sensors,
        validate_weather,
    },
    recording::RecordingStore,
};

use super::super::state::PublicLimitState;
use super::{
    io::{ack_outcome, close, read_recording_enabled, send_json},
    protocol::{self, Incoming, Present, RecordingCapabilities},
    registry::{
        BridgeIdentity, BridgeOutboundFrame, BridgeRecordingEvent, DispatchOutcome,
        RecordingBridgeHub,
    },
};

/// Shared immutable dependencies of one authenticated bridge WebSocket session.
pub(super) struct ConnectionContext {
    pub(super) store: Arc<dyn BridgeStore>,
    pub(super) principal: BridgePrincipal,
    pub(super) epoch: Uuid,
    pub(super) limits: Arc<Mutex<PublicLimitState>>,
    pub(super) recording_store: Option<Arc<dyn RecordingStore>>,
    pub(super) hub: RecordingBridgeHub,
    pub(super) connection_id: Uuid,
}

/// Per-connection protocol state; only a successful v2 welcome sets `identity`.
#[derive(Default)]
pub(super) struct SessionState {
    pub(super) welcomed: bool,
    pub(super) snapshotted: bool,
    pub(super) revision: u64,
    pub(super) identity: Option<BridgeIdentity>,
    pub(super) outbound: Option<mpsc::Sender<BridgeOutboundFrame>>,
    pub(super) signal: Option<mpsc::Sender<()>>,
}

/// Parses a hello capability list with strict presence rules for v1 and v2.
fn hello_capabilities(
    protocol_version: u8,
    present: Present<Vec<String>>,
) -> Option<(u8, RecordingCapabilities)> {
    match protocol_version {
        1 if matches!(present, Present::Absent) => Some((1, RecordingCapabilities::default())),
        2 => match present {
            Present::Value(values) => RecordingCapabilities::parse(&values).map(|caps| (2, caps)),
            Present::Absent | Present::Null => None,
        },
        _ => None,
    }
}

/// Parses v2 heartbeat capabilities; v1 rejects any presence including `null`.
fn heartbeat_capabilities(
    v2_identity: bool,
    present: Present<Vec<String>>,
) -> Result<Option<RecordingCapabilities>, ()> {
    match (v2_identity, present) {
        (false, Present::Absent) => Ok(None),
        (false, Present::Null | Present::Value(_)) => Err(()),
        (true, Present::Absent) => Ok(None),
        (true, Present::Null) => Err(()),
        (true, Present::Value(values)) => RecordingCapabilities::parse(&values).map(Some).ok_or(()),
    }
}

async fn handle_hello(
    socket: &mut WebSocket,
    context: &ConnectionContext,
    state: &mut SessionState,
    protocol_version: u8,
    recording_capabilities: Present<Vec<String>>,
) -> bool {
    let Some((version, capabilities)) =
        hello_capabilities(protocol_version, recording_capabilities)
    else {
        close(socket, 1008, "invalid_sequence_or_payload").await;
        return false;
    };
    state.welcomed = true;
    let timeout = context.hub.timeouts().outbound_send;
    let mut allowlist: Vec<_> = context.principal.sensors.iter().cloned().collect();
    allowlist.sort();
    if version == 1 {
        let reply = protocol::welcome_v1_frame(
            context.principal.integration_id,
            context.epoch,
            &allowlist,
            &context.principal.weather_entity,
        );
        return send_json(socket, reply, timeout).await.is_ok();
    }
    let enabled = read_recording_enabled(
        context.recording_store.as_deref(),
        context.principal.user_id,
        &context.hub,
    )
    .await
    .unwrap_or(false);
    let reply = protocol::welcome_v2_frame(
        context.principal.integration_id,
        context.epoch,
        &allowlist,
        &context.principal.weather_entity,
        enabled,
    );
    if send_json(socket, reply, timeout).await.is_err() {
        return false;
    }
    // Register only after the v2 welcome is written; a newer connection replaces this entry
    // and closes the old socket with stale_session via its signal/outbound channel.
    let (Some(outbound), Some(signal)) = (state.outbound.take(), state.signal.take()) else {
        return false;
    };
    let identity = BridgeIdentity {
        user_id: context.principal.user_id,
        integration_id: context.principal.integration_id,
        epoch: context.epoch,
        connection_id: context.connection_id,
    };
    context.hub.register(
        identity,
        context.principal.clone(),
        capabilities,
        outbound,
        signal,
    );
    state.identity = Some(identity);
    // A concurrent PUT can persist a new setting after the first read but before this
    // connection was registered, so its push_settings call found no bridge. Re-read under the
    // same bounded timeout now that registration is visible and push any differing value for
    // this exact connection generation, so the bridge converges without reconnecting. A
    // missing/failing/timed-out second read leaves the welcome value untouched instead of
    // pushing a false setting. Delivery is guaranteed for the still-active identity, but the
    // frame is not ordered before concurrent recording frames queued by the relay tap.
    let Some(enabled_after) = read_recording_enabled(
        context.recording_store.as_deref(),
        context.principal.user_id,
        &context.hub,
    )
    .await
    else {
        return true;
    };
    if enabled_after != enabled {
        let _ = context
            .hub
            .push_settings_for_identity(identity, enabled_after);
    }
    true
}

async fn handle_heartbeat(
    socket: &mut WebSocket,
    context: &ConnectionContext,
    state: &mut SessionState,
    recording_capabilities: Present<Vec<String>>,
) -> bool {
    let updated = match heartbeat_capabilities(state.identity.is_some(), recording_capabilities) {
        Ok(updated) => updated,
        Err(()) => {
            close(socket, 1008, "invalid_sequence_or_payload").await;
            return false;
        }
    };
    if !matches!(
        context
            .store
            .heartbeat(&context.principal, context.epoch)
            .await,
        Ok(true)
    ) {
        close(socket, 1008, "stale_session").await;
        return false;
    }
    if let (Some(identity), Some(capabilities)) = (state.identity, updated)
        && context.hub.update_capabilities(identity, capabilities)
            == DispatchOutcome::StaleConnection
    {
        close(socket, 1008, "stale_session").await;
        return false;
    }
    let timeout = context.hub.timeouts().outbound_send;
    send_json(
        socket,
        json!({"type": "integration.heartbeat", "revision": state.revision}),
        timeout,
    )
    .await
    .is_ok()
}

/// Handles one decoded inbound bridge message; returns `false` when the socket loop must stop.
pub(super) async fn handle_message(
    socket: &mut WebSocket,
    context: &ConnectionContext,
    state: &mut SessionState,
    message: Incoming,
) -> bool {
    let timeout = context.hub.timeouts().outbound_send;
    match message {
        Incoming::Hello {
            protocol_version,
            recording_capabilities,
        } if !state.welcomed => {
            handle_hello(
                socket,
                context,
                state,
                protocol_version,
                recording_capabilities,
            )
            .await
        }
        Incoming::Snapshot {
            revision: 1,
            sensors,
        } if state.welcomed
            && !state.snapshotted
            && validate_sensors(&context.principal, &sensors) =>
        {
            let outcome = context
                .store
                .sensors(
                    &context.principal,
                    context.epoch,
                    SensorBatch {
                        revision: 1,
                        sensors,
                    },
                    true,
                )
                .await;
            if !matches!(outcome, Ok(IngestOutcome::Accepted)) {
                close(socket, 1008, "stale_session").await;
                return false;
            }
            state.revision = 1;
            state.snapshotted = true;
            send_json(
                socket,
                json!({"type": "integration.ack", "revision": state.revision}),
                timeout,
            )
            .await
            .is_ok()
        }
        Incoming::State {
            revision: next,
            sensors,
        } if state.snapshotted && validate_sensors(&context.principal, &sensors) => {
            let outcome = context
                .store
                .sensors(
                    &context.principal,
                    context.epoch,
                    SensorBatch {
                        revision: next,
                        sensors,
                    },
                    false,
                )
                .await;
            ack_outcome(socket, outcome, next, &mut state.revision, timeout).await
        }
        Incoming::Weather {
            revision: next,
            weather,
        } if state.snapshotted && validate_weather(&context.principal, &weather) => {
            let outcome = context
                .store
                .weather(
                    &context.principal,
                    context.epoch,
                    WeatherBatch {
                        revision: next,
                        weather: *weather,
                    },
                )
                .await;
            ack_outcome(socket, outcome, next, &mut state.revision, timeout).await
        }
        Incoming::Heartbeat {
            recording_capabilities,
        } if state.snapshotted => {
            handle_heartbeat(socket, context, state, recording_capabilities).await
        }
        Incoming::RecordingReady {
            recording_id,
            byte_size,
            sha256,
            duration_ms,
        } if state.identity.is_some() => {
            let Some(ready) = protocol::recording_ready_report(byte_size, &sha256, duration_ms)
            else {
                close(socket, 1008, "invalid_sequence_or_payload").await;
                return false;
            };
            let Some(identity) = state.identity else {
                return false;
            };
            match context.hub.dispatch(
                identity,
                BridgeRecordingEvent::Ready {
                    recording_id,
                    ready,
                },
            ) {
                DispatchOutcome::StaleConnection => {
                    close(socket, 1008, "stale_session").await;
                    false
                }
                DispatchOutcome::Delivered | DispatchOutcome::Ignored => true,
            }
        }
        Incoming::RecordingCommitted { recording_id } if state.identity.is_some() => {
            let Some(identity) = state.identity else {
                return false;
            };
            match context
                .hub
                .dispatch(identity, BridgeRecordingEvent::Committed { recording_id })
            {
                DispatchOutcome::StaleConnection => {
                    close(socket, 1008, "stale_session").await;
                    false
                }
                DispatchOutcome::Delivered | DispatchOutcome::Ignored => true,
            }
        }
        Incoming::RecordingError { recording_id, code } if state.identity.is_some() => {
            if !protocol::valid_error_code(&code) {
                close(socket, 1008, "invalid_sequence_or_payload").await;
                return false;
            }
            let Some(identity) = state.identity else {
                return false;
            };
            match context
                .hub
                .dispatch(identity, BridgeRecordingEvent::Error { recording_id, code })
            {
                DispatchOutcome::StaleConnection => {
                    close(socket, 1008, "stale_session").await;
                    false
                }
                DispatchOutcome::Delivered | DispatchOutcome::Ignored => true,
            }
        }
        _ => {
            close(socket, 1008, "invalid_sequence_or_payload").await;
            false
        }
    }
}
