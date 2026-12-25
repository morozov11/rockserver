//! Recording start/chunk/finish/commit/discard transport over the bridge registry.

use std::sync::{Arc, OnceLock};

use uuid::Uuid;

use crate::{
    ha_bridge::BridgeStore,
    recording::{MIN_RECORDING_DURATION_MS, RecordingStore, StorageMode},
};

use super::{
    protocol::{self, MAX_RECORDING_DURATION_MS, valid_byte_size},
    registry::{
        BridgeIdentity, BridgeOutboundFrame, MAX_PENDING_RECORDINGS, PendingRecording,
        RecordingBridgeHub, RecordingKey, RecordingStage, recording_event_channel,
    },
    session::BridgeRecording,
    types::{RecordingBridgeError, RecordingStartSpec},
};

impl RecordingBridgeHub {
    /// Starts one recording on the owner's active v2 bridge.
    ///
    /// Validates start metadata, requires the matching bridge capability, enforces the
    /// per-bridge concurrent recording and outbound queue bounds, and queues `recording.start`.
    /// Never blocks the caller or relay audio.
    pub fn start_recording(
        &self,
        user_id: Uuid,
        spec: RecordingStartSpec,
    ) -> Result<BridgeRecording, RecordingBridgeError> {
        self.start_recording_for_identity(None, user_id, spec)
    }

    /// Inserts a pending recording and queues `recording.start` only for the expected generation.
    ///
    /// The identity comparison, pending insert, and outbound `try_send` happen under one registry
    /// lock, preventing a replacement connection from receiving a start validated for an older
    /// generation.
    pub(super) fn start_recording_for_identity(
        &self,
        expected_identity: Option<BridgeIdentity>,
        user_id: Uuid,
        spec: RecordingStartSpec,
    ) -> Result<BridgeRecording, RecordingBridgeError> {
        let started_at = spec.validate()?;
        let start_frame = protocol::recording_start_frame(
            spec.recording_id,
            &spec.relative_path,
            spec.storage_mode,
            spec.source_codec,
            spec.output_format,
            spec.bitrate_bps,
            &started_at,
        );
        let mut inner = self.lock();
        let Some(bridge) = inner.bridges.get_mut(&user_id) else {
            return Err(RecordingBridgeError::BridgeOffline);
        };
        if expected_identity.is_some_and(|expected| bridge.identity != expected) {
            return Err(RecordingBridgeError::BridgeOffline);
        }
        if !bridge.capabilities.supports(spec.storage_mode) {
            return Err(RecordingBridgeError::CapabilityMissing);
        }
        if bridge.recordings.len() >= MAX_PENDING_RECORDINGS {
            return Err(RecordingBridgeError::TooManyRecordings);
        }
        if bridge.recordings.contains_key(&spec.recording_id) {
            return Err(RecordingBridgeError::DuplicateRecording);
        }
        let connection_id = bridge.identity.connection_id;
        let (events_tx, events_rx) = recording_event_channel();
        let failure = Arc::new(OnceLock::new());
        bridge.recordings.insert(
            spec.recording_id,
            PendingRecording {
                stage: RecordingStage::Streaming,
                next_seq: 0,
                mode: spec.storage_mode,
                events: events_tx,
                failure: Arc::clone(&failure),
            },
        );
        match bridge
            .outbound
            .try_send(BridgeOutboundFrame::Text(start_frame))
        {
            Ok(()) => Ok(BridgeRecording::new(
                self.clone(),
                RecordingKey {
                    user_id,
                    connection_id,
                    recording_id: spec.recording_id,
                },
                spec.storage_mode,
                events_rx,
                failure,
            )),
            Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {
                bridge.recordings.remove(&spec.recording_id);
                Err(RecordingBridgeError::QueueFull)
            }
            Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {
                bridge.recordings.remove(&spec.recording_id);
                Err(RecordingBridgeError::Disconnected)
            }
        }
    }

    /// Verifies the active integration epoch and stored permission before starting a recording.
    ///
    /// Step 5's relay tap must use this (or an equivalent current-store check) before every
    /// `start_recording` call so a browser revoke/selection change or an out-of-process CLI
    /// rotation cannot start a track during the heartbeat/ingest detection window. A confirmed
    /// stale epoch (`Ok(false)`) removes only that exact generation and returns
    /// [`RecordingBridgeError::BridgeOffline`]. A timeout or storage error from `heartbeat` or
    /// `record_tracks_enabled` fails closed with `BridgeOffline` without removing the live
    /// registration or failing pending recordings; a disabled setting returns
    /// [`RecordingBridgeError::RecordingDisabled`] without disconnecting. The start itself is
    /// queued only when the same generation is still active under the registry lock.
    pub async fn start_recording_verified(
        &self,
        bridge_store: &dyn BridgeStore,
        recording_store: &dyn RecordingStore,
        user_id: Uuid,
        spec: RecordingStartSpec,
    ) -> Result<BridgeRecording, RecordingBridgeError> {
        let timeout = self.timeouts().settings_read;
        let (identity, principal) = {
            let inner = self.lock();
            let Some(bridge) = inner.bridges.get(&user_id) else {
                return Err(RecordingBridgeError::BridgeOffline);
            };
            (bridge.identity, bridge.principal.clone())
        };
        match tokio::time::timeout(timeout, bridge_store.heartbeat(&principal, identity.epoch))
            .await
        {
            Ok(Ok(true)) => {}
            Ok(Ok(false)) => {
                self.unregister(identity);
                return Err(RecordingBridgeError::BridgeOffline);
            }
            // Transient/unknown result must not tear down a live bridge or its pending work.
            _ => return Err(RecordingBridgeError::BridgeOffline),
        }
        match tokio::time::timeout(timeout, recording_store.record_tracks_enabled(user_id)).await {
            Ok(Ok(true)) => {}
            Ok(Ok(false)) => return Err(RecordingBridgeError::RecordingDisabled),
            _ => return Err(RecordingBridgeError::BridgeOffline),
        }
        self.start_recording_for_identity(Some(identity), user_id, spec)
    }

    pub(super) fn send_chunk(
        &self,
        key: &RecordingKey,
        bytes: &[u8],
    ) -> Result<(), RecordingBridgeError> {
        if bytes.is_empty() || bytes.len() > protocol::MAX_RECORDING_CHUNK_BYTES {
            return Err(RecordingBridgeError::InvalidChunk);
        }
        let mut inner = self.lock();
        let Some(bridge) = inner.bridges.get_mut(&key.user_id) else {
            return Err(RecordingBridgeError::Disconnected);
        };
        if bridge.identity.connection_id != key.connection_id {
            return Err(RecordingBridgeError::Disconnected);
        }
        let seq = match bridge.recordings.get_mut(&key.recording_id) {
            Some(pending) if pending.stage == RecordingStage::Streaming => pending.next_seq,
            Some(_) => return Err(RecordingBridgeError::InvalidState),
            None => return Err(RecordingBridgeError::Disconnected),
        };
        let next_seq = seq
            .checked_add(1)
            .ok_or(RecordingBridgeError::InvalidState)?;
        let Some(frame) = protocol::encode_chunk_frame(key.recording_id, seq, bytes) else {
            return Err(RecordingBridgeError::InvalidChunk);
        };
        match bridge.outbound.try_send(BridgeOutboundFrame::Binary(frame)) {
            Ok(()) => {
                if let Some(pending) = bridge.recordings.get_mut(&key.recording_id) {
                    pending.next_seq = next_seq;
                }
                Ok(())
            }
            Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {
                bridge.recordings.remove(&key.recording_id);
                Err(RecordingBridgeError::QueueFull)
            }
            Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {
                bridge.recordings.remove(&key.recording_id);
                Err(RecordingBridgeError::Disconnected)
            }
        }
    }

    pub(super) fn send_finish(
        &self,
        key: &RecordingKey,
        source_duration_ms: i32,
        expected_byte_size: Option<i64>,
        expected_sha256: Option<[u8; 32]>,
    ) -> Result<(), RecordingBridgeError> {
        if !(MIN_RECORDING_DURATION_MS..=MAX_RECORDING_DURATION_MS).contains(&source_duration_ms) {
            return Err(RecordingBridgeError::InvalidRequest);
        }
        let mut inner = self.lock();
        let Some(bridge) = inner.bridges.get_mut(&key.user_id) else {
            return Err(RecordingBridgeError::Disconnected);
        };
        if bridge.identity.connection_id != key.connection_id {
            return Err(RecordingBridgeError::Disconnected);
        }
        let mode = match bridge.recordings.get(&key.recording_id) {
            Some(pending) if pending.stage == RecordingStage::Streaming => pending.mode,
            Some(_) => return Err(RecordingBridgeError::InvalidState),
            None => return Err(RecordingBridgeError::Disconnected),
        };
        let (expected_size, expected_sha) = match mode {
            StorageMode::Passthrough => {
                let (Some(size), Some(sha)) = (expected_byte_size, expected_sha256) else {
                    return Err(RecordingBridgeError::InvalidRequest);
                };
                if valid_byte_size(size).is_none() {
                    return Err(RecordingBridgeError::InvalidRequest);
                }
                (Some(size), Some(sha))
            }
            StorageMode::OggTranscode => {
                if expected_byte_size.is_some() || expected_sha256.is_some() {
                    return Err(RecordingBridgeError::InvalidRequest);
                }
                (None, None)
            }
        };
        let frame = protocol::recording_finish_frame(
            key.recording_id,
            source_duration_ms,
            expected_size,
            expected_sha.as_ref(),
        );
        match bridge.outbound.try_send(BridgeOutboundFrame::Text(frame)) {
            Ok(()) => {
                if let Some(pending) = bridge.recordings.get_mut(&key.recording_id) {
                    pending.stage = RecordingStage::Finished;
                }
                Ok(())
            }
            Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {
                bridge.recordings.remove(&key.recording_id);
                Err(RecordingBridgeError::QueueFull)
            }
            Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {
                bridge.recordings.remove(&key.recording_id);
                Err(RecordingBridgeError::Disconnected)
            }
        }
    }

    pub(super) fn send_commit(&self, key: &RecordingKey) -> Result<(), RecordingBridgeError> {
        let mut inner = self.lock();
        let Some(bridge) = inner.bridges.get_mut(&key.user_id) else {
            return Err(RecordingBridgeError::Disconnected);
        };
        if bridge.identity.connection_id != key.connection_id {
            return Err(RecordingBridgeError::Disconnected);
        }
        match bridge.recordings.get(&key.recording_id) {
            Some(pending) if pending.stage == RecordingStage::Ready => {}
            Some(_) => return Err(RecordingBridgeError::InvalidState),
            None => return Err(RecordingBridgeError::Disconnected),
        }
        let frame = protocol::recording_commit_frame(key.recording_id);
        match bridge.outbound.try_send(BridgeOutboundFrame::Text(frame)) {
            Ok(()) => {
                if let Some(pending) = bridge.recordings.get_mut(&key.recording_id) {
                    pending.stage = RecordingStage::Committing;
                }
                Ok(())
            }
            Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {
                bridge.recordings.remove(&key.recording_id);
                Err(RecordingBridgeError::QueueFull)
            }
            Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {
                bridge.recordings.remove(&key.recording_id);
                Err(RecordingBridgeError::Disconnected)
            }
        }
    }

    pub(super) fn abort_pending(&self, key: &RecordingKey, reason: &str) {
        debug_assert!(protocol::valid_error_code(reason));
        let mut inner = self.lock();
        let Some(bridge) = inner.bridges.get_mut(&key.user_id) else {
            return;
        };
        if bridge.identity.connection_id != key.connection_id {
            return;
        }
        if bridge.recordings.remove(&key.recording_id).is_none() {
            return;
        }
        let frame = protocol::recording_discard_frame(key.recording_id, reason);
        let _ = bridge.outbound.try_send(BridgeOutboundFrame::Text(frame));
    }
}
