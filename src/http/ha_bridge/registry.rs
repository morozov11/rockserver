//! Process-local registry of active v2 bridges and their connection lifecycle.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, OnceLock},
};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::{ha_bridge::BridgePrincipal, recording::StorageMode};

use super::{
    protocol::{self, RecordingCapabilities},
    types::{RecordingBridgeError, RecordingBridgeTimeouts, RecordingEvent, RecordingReady},
};

/// Maximum queued server-to-bridge frames before backpressure aborts new work.
pub(super) const OUTBOUND_QUEUE_CAPACITY: usize = 128;
/// Maximum simultaneous pending recordings on one bridge connection.
pub(super) const MAX_PENDING_RECORDINGS: usize = 8;
/// Maximum buffered lifecycle events per pending recording.
const RECORDING_EVENT_CAPACITY: usize = 4;

/// Server-to-bridge frame waiting in the bounded per-connection outbound queue.
pub(crate) enum BridgeOutboundFrame {
    Text(String),
    Binary(Vec<u8>),
}

/// Server-derived identity of one live v2 bridge connection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct BridgeIdentity {
    pub(super) user_id: Uuid,
    pub(super) integration_id: Uuid,
    pub(super) epoch: Uuid,
    pub(super) connection_id: Uuid,
}

/// Key carried by a [`super::session::BridgeRecording`] handle to address its active
/// connection and recording slot.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct RecordingKey {
    pub(super) user_id: Uuid,
    pub(super) connection_id: Uuid,
    pub(super) recording_id: Uuid,
}

/// Validated bridge-to-server recording lifecycle event routed by the connection loop.
pub(super) enum BridgeRecordingEvent {
    Ready {
        recording_id: Uuid,
        ready: RecordingReady,
    },
    Committed {
        recording_id: Uuid,
    },
    Error {
        recording_id: Uuid,
        code: String,
    },
}

/// Result of routing one inbound bridge frame to the live registry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum DispatchOutcome {
    Delivered,
    Ignored,
    StaleConnection,
}

/// Lifecycle stage of one pending recording on the bridge.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum RecordingStage {
    Streaming,
    Finished,
    Ready,
    Committing,
}

/// Bookkeeping and event sender for one pending recording slot.
pub(super) struct PendingRecording {
    pub(super) stage: RecordingStage,
    pub(super) next_seq: u32,
    pub(super) mode: StorageMode,
    pub(super) events: mpsc::Sender<RecordingEvent>,
    /// Sticky transport failure shared with the handle so later sync operations retain it.
    pub(super) failure: Arc<OnceLock<RecordingBridgeError>>,
}

/// One owner's registered bridge connection, its outbound queue and pending recordings.
pub(super) struct ActiveBridge {
    pub(super) identity: BridgeIdentity,
    pub(super) principal: BridgePrincipal,
    pub(super) capabilities: RecordingCapabilities,
    pub(super) outbound: mpsc::Sender<BridgeOutboundFrame>,
    pub(super) signal: mpsc::Sender<()>,
    pub(super) recordings: HashMap<Uuid, PendingRecording>,
}

#[derive(Default)]
pub(super) struct HubInner {
    pub(super) bridges: HashMap<Uuid, ActiveBridge>,
}

/// Thread-safe registry of active v2 bridges and multiplexed recording transport.
///
/// One owner has at most one active bridge entry. Replacing or disconnecting an entry drops
/// its outbound queue and pending recording senders so every in-flight waiter fails with
/// [`super::types::RecordingBridgeError::Disconnected`].
#[derive(Clone)]
pub struct RecordingBridgeHub {
    inner: Arc<Mutex<HubInner>>,
    timeouts: RecordingBridgeTimeouts,
}

impl Default for RecordingBridgeHub {
    fn default() -> Self {
        Self::with_timeouts(RecordingBridgeTimeouts::default())
    }
}

impl RecordingBridgeHub {
    /// Creates a registry with default recording wait timeouts.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a registry with custom recording wait and settings-read timeouts.
    pub fn with_timeouts(timeouts: RecordingBridgeTimeouts) -> Self {
        Self {
            inner: Arc::new(Mutex::new(HubInner::default())),
            timeouts,
        }
    }

    pub(crate) fn timeouts(&self) -> RecordingBridgeTimeouts {
        self.timeouts
    }

    pub(super) fn lock(&self) -> MutexGuard<'_, HubInner> {
        self.inner
            .lock()
            .expect("recording bridge registry mutex is not poisoned")
    }

    /// Returns whether an owner currently has a registered v2 bridge connection.
    pub fn is_online(&self, user_id: Uuid) -> bool {
        self.lock().bridges.contains_key(&user_id)
    }

    /// Returns the capabilities reported by the owner's active v2 bridge, when online.
    ///
    /// This is one atomic snapshot: `None` means the owner is offline, while an online bridge
    /// always yields `Some` capabilities (possibly empty), captured under one registry lock.
    pub fn active_capabilities(&self, user_id: Uuid) -> Option<RecordingCapabilities> {
        self.lock()
            .bridges
            .get(&user_id)
            .map(|bridge| bridge.capabilities)
    }

    /// Pushes the owner's current `record_tracks` setting to the active bridge.
    ///
    /// Returns `false` when no active bridge exists or its bounded queue is full; the
    /// persisted value is unaffected and applies on the next welcome.
    pub fn push_settings(&self, user_id: Uuid, enabled: bool) -> bool {
        let frame = protocol::recording_settings_frame(enabled);
        self.lock().bridges.get(&user_id).is_some_and(|bridge| {
            bridge
                .outbound
                .try_send(BridgeOutboundFrame::Text(frame))
                .is_ok()
        })
    }

    /// Pushes the setting only to this exact active v2 connection generation; returns `false`
    /// when replaced/removed or the bounded queue is full, so stale hello handlers never write
    /// into a newer connection for the same owner.
    pub(super) fn push_settings_for_identity(
        &self,
        identity: BridgeIdentity,
        enabled: bool,
    ) -> bool {
        let frame = protocol::recording_settings_frame(enabled);
        self.lock()
            .bridges
            .get(&identity.user_id)
            .is_some_and(|bridge| {
                bridge.identity == identity
                    && bridge
                        .outbound
                        .try_send(BridgeOutboundFrame::Text(frame))
                        .is_ok()
            })
    }

    /// Invalidates and closes the owner's active bridge, for example after revocation or
    /// credential rotation. Pending recordings wake with
    /// [`super::types::RecordingBridgeError::Disconnected`].
    pub fn disconnect_owner(&self, user_id: Uuid) -> bool {
        let mut inner = self.lock();
        let Some(previous) = inner.bridges.remove(&user_id) else {
            return false;
        };
        let _ = previous.signal.try_send(());
        true
    }

    pub(super) fn register(
        &self,
        identity: BridgeIdentity,
        principal: BridgePrincipal,
        capabilities: RecordingCapabilities,
        outbound: mpsc::Sender<BridgeOutboundFrame>,
        signal: mpsc::Sender<()>,
    ) {
        let mut inner = self.lock();
        let previous = inner.bridges.insert(
            identity.user_id,
            ActiveBridge {
                identity,
                principal,
                capabilities,
                outbound,
                signal,
                recordings: HashMap::new(),
            },
        );
        // Replacement wakes the old loop and drops its pending senders so waiters see Disconnected.
        if let Some(previous) = previous {
            let _ = previous.signal.try_send(());
        }
    }

    pub(super) fn unregister(&self, identity: BridgeIdentity) -> bool {
        let mut inner = self.lock();
        if inner
            .bridges
            .get(&identity.user_id)
            .is_some_and(|bridge| bridge.identity == identity)
        {
            inner.bridges.remove(&identity.user_id);
            true
        } else {
            false
        }
    }

    /// Updates capabilities for the exact active generation (heartbeat v2).
    pub(super) fn update_capabilities(
        &self,
        identity: BridgeIdentity,
        capabilities: RecordingCapabilities,
    ) -> DispatchOutcome {
        let mut inner = self.lock();
        let Some(bridge) = inner.bridges.get_mut(&identity.user_id) else {
            return DispatchOutcome::StaleConnection;
        };
        if bridge.identity != identity {
            return DispatchOutcome::StaleConnection;
        }
        bridge.capabilities = capabilities;
        DispatchOutcome::Delivered
    }

    pub(super) fn dispatch(
        &self,
        identity: BridgeIdentity,
        event: BridgeRecordingEvent,
    ) -> DispatchOutcome {
        let mut inner = self.lock();
        let Some(bridge) = inner.bridges.get_mut(&identity.user_id) else {
            return DispatchOutcome::StaleConnection;
        };
        if bridge.identity != identity {
            return DispatchOutcome::StaleConnection;
        }
        match event {
            BridgeRecordingEvent::Ready {
                recording_id,
                ready,
            } => {
                let Some(stage) = bridge.recordings.get(&recording_id).map(|p| p.stage) else {
                    return DispatchOutcome::Ignored;
                };
                match stage {
                    RecordingStage::Finished => {}
                    RecordingStage::Streaming => {
                        // Ready before finish is a bridge protocol violation; fail and discard it.
                        let Some(pending) = bridge.recordings.remove(&recording_id) else {
                            return DispatchOutcome::Ignored;
                        };
                        let _ = pending.failure.set(RecordingBridgeError::ProtocolError);
                        let frame =
                            protocol::recording_discard_frame(recording_id, "protocol_error");
                        let _ = bridge.outbound.try_send(BridgeOutboundFrame::Text(frame));
                        return DispatchOutcome::Delivered;
                    }
                    RecordingStage::Ready | RecordingStage::Committing => {
                        return DispatchOutcome::Ignored;
                    }
                }
                let Some(pending) = bridge.recordings.get_mut(&recording_id) else {
                    return DispatchOutcome::Ignored;
                };
                pending.stage = RecordingStage::Ready;
                if pending
                    .events
                    .try_send(RecordingEvent::Ready(ready))
                    .is_ok()
                {
                    DispatchOutcome::Delivered
                } else {
                    DispatchOutcome::Ignored
                }
            }
            BridgeRecordingEvent::Committed { recording_id } => {
                let accepting = bridge
                    .recordings
                    .get(&recording_id)
                    .is_some_and(|pending| pending.stage == RecordingStage::Committing);
                if !accepting {
                    return DispatchOutcome::Ignored;
                }
                let Some(pending) = bridge.recordings.remove(&recording_id) else {
                    return DispatchOutcome::Ignored;
                };
                if pending.events.try_send(RecordingEvent::Committed).is_ok() {
                    DispatchOutcome::Delivered
                } else {
                    DispatchOutcome::Ignored
                }
            }
            BridgeRecordingEvent::Error { recording_id, code } => {
                let Some(pending) = bridge.recordings.remove(&recording_id) else {
                    return DispatchOutcome::Ignored;
                };
                let _ = pending
                    .failure
                    .set(RecordingBridgeError::RemoteError { code: code.clone() });
                if pending.events.try_send(RecordingEvent::Error(code)).is_ok() {
                    DispatchOutcome::Delivered
                } else {
                    DispatchOutcome::Ignored
                }
            }
        }
    }

    /// Creates the bounded per-connection channels used by a v2 bridge session.
    pub(super) fn connection_channels(
        &self,
    ) -> (
        mpsc::Sender<BridgeOutboundFrame>,
        mpsc::Receiver<BridgeOutboundFrame>,
        mpsc::Sender<()>,
        mpsc::Receiver<()>,
    ) {
        let (outbound_tx, outbound_rx) = mpsc::channel(OUTBOUND_QUEUE_CAPACITY);
        let (signal_tx, signal_rx) = mpsc::channel(1);
        (outbound_tx, outbound_rx, signal_tx, signal_rx)
    }

    /// Registers a stub bridge for in-crate worker tests without a WebSocket loop.
    ///
    /// The returned receiver exposes queued outbound text/binary frames to the test; the test
    /// keeps it alive so sends cannot fail with a closed queue.
    #[cfg(test)]
    pub(crate) fn register_test_bridge(
        &self,
        user_id: Uuid,
        capabilities: RecordingCapabilities,
    ) -> mpsc::Receiver<BridgeOutboundFrame> {
        let integration_id = Uuid::new_v4();
        let identity = BridgeIdentity {
            user_id,
            integration_id,
            epoch: Uuid::new_v4(),
            connection_id: Uuid::new_v4(),
        };
        let principal = BridgePrincipal {
            user_id,
            integration_id,
            credential_hash: [0; 32],
            sensors: std::collections::HashSet::new(),
            weather_entity: "weather.home".to_owned(),
        };
        let (outbound_tx, outbound_rx) = mpsc::channel(OUTBOUND_QUEUE_CAPACITY);
        let (signal_tx, _signal_rx) = mpsc::channel(1);
        self.register(identity, principal, capabilities, outbound_tx, signal_tx);
        outbound_rx
    }
}

/// Creates the bounded event channel for one pending recording slot.
pub(super) fn recording_event_channel()
-> (mpsc::Sender<RecordingEvent>, mpsc::Receiver<RecordingEvent>) {
    mpsc::channel(RECORDING_EVENT_CAPACITY)
}
