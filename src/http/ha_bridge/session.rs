//! Per-recording handle on top of the multiplexed Home Assistant bridge transport.

use std::sync::{Arc, OnceLock};

use tokio::sync::mpsc;
use uuid::Uuid;

use crate::recording::{MIN_RECORDING_DURATION_MS, StorageMode};

use super::{
    protocol::valid_error_code,
    registry::{RecordingBridgeHub, RecordingKey},
    types::{RecordingBridgeError, RecordingEvent, RecordingReady},
};

/// One active track recording streamed to a v2 Home Assistant bridge.
///
/// Chunks carry monotonically increasing sequence numbers starting at zero. The caller sends
/// `start` via [`RecordingBridgeHub::start_recording`], then zero or more [`Self::send_chunk`]
/// calls, [`Self::finish`], [`Self::wait_ready`], and [`Self::commit`] (or [`Self::discard`]).
///
/// A bridge `recording.error` or an early `recording.ready` protocol failure is sticky: every
/// later `send_chunk`/`finish`/`wait_ready`/`commit` returns that stored bounded error (with
/// `remote_code()` for bridge errors) instead of `Disconnected`. `wait_ready` before
/// [`Self::finish`] returns `InvalidState` immediately without consuming the timeout or
/// discarding the streaming slot. Repeated `wait_ready` after a validated report returns the
/// cached [`RecordingReady`] immediately. Dropping an unfinished handle best-effort sends
/// `recording.discard` with reason `interrupted` only when no stored failure already failed it.
pub struct BridgeRecording {
    hub: RecordingBridgeHub,
    key: RecordingKey,
    storage_mode: StorageMode,
    events: mpsc::Receiver<RecordingEvent>,
    failure: Arc<OnceLock<RecordingBridgeError>>,
    finished: bool,
    ready: Option<RecordingReady>,
    completed: bool,
    source_duration_ms: Option<i32>,
    expected_byte_size: Option<i64>,
    expected_sha256: Option<[u8; 32]>,
}

impl BridgeRecording {
    pub(super) fn new(
        hub: RecordingBridgeHub,
        key: RecordingKey,
        storage_mode: StorageMode,
        events: mpsc::Receiver<RecordingEvent>,
        failure: Arc<OnceLock<RecordingBridgeError>>,
    ) -> Self {
        Self {
            hub,
            key,
            storage_mode,
            events,
            failure,
            finished: false,
            ready: None,
            completed: false,
            source_duration_ms: None,
            expected_byte_size: None,
            expected_sha256: None,
        }
    }

    /// Returns the server-generated recording identifier.
    pub fn recording_id(&self) -> Uuid {
        self.key.recording_id
    }

    /// Returns the sticky bridge failure, if the slot was already failed by the bridge.
    fn fail_if_stored(&mut self) -> Result<(), RecordingBridgeError> {
        let Some(error) = self.failure.get().cloned() else {
            return Ok(());
        };
        self.completed = true;
        Err(error)
    }

    /// Sends one bounded audio chunk (1..=16 KiB) with the next sequence number.
    ///
    /// A stored bridge failure is returned with its bounded code first; otherwise a full or
    /// closed outbound queue aborts the slot and returns `QueueFull` or `Disconnected`.
    pub fn send_chunk(&mut self, bytes: &[u8]) -> Result<(), RecordingBridgeError> {
        self.fail_if_stored()?;
        if self.completed {
            return Err(RecordingBridgeError::InvalidState);
        }
        match self.hub.send_chunk(&self.key, bytes) {
            Ok(()) => Ok(()),
            Err(error) => Err(self.map_transport_error(error)),
        }
    }

    /// Sends `recording.finish` with source duration and mode-specific expectations.
    ///
    /// Passthrough recordings require positive bounded `expected_byte_size` and a SHA-256
    /// digest; `ogg_transcode` recordings require both expectations to be `None` (sent as JSON
    /// `null`).
    pub fn finish(
        &mut self,
        source_duration_ms: i32,
        expected_byte_size: Option<i64>,
        expected_sha256: Option<[u8; 32]>,
    ) -> Result<(), RecordingBridgeError> {
        self.fail_if_stored()?;
        if self.completed || self.finished {
            return Err(RecordingBridgeError::InvalidState);
        }
        match self.hub.send_finish(
            &self.key,
            source_duration_ms,
            expected_byte_size,
            expected_sha256,
        ) {
            Ok(()) => {
                self.finished = true;
                self.source_duration_ms = Some(source_duration_ms);
                self.expected_byte_size = expected_byte_size;
                self.expected_sha256 = expected_sha256;
                Ok(())
            }
            Err(error) => Err(self.map_transport_error(error)),
        }
    }

    /// Waits for `recording.ready` within the configured ready timeout and validates it.
    ///
    /// Returns `InvalidState` immediately when called before [`Self::finish`] (leaving the
    /// streaming slot untouched) or after completion. A validated report is cached and
    /// returned idempotently on later calls without waiting or sending a discard.
    /// Passthrough reports must match the expected byte size, SHA-256 and source duration
    /// exactly. `ogg_transcode` reports must be bounded and meet the 20-second threshold.
    /// On timeout or mismatch the pending slot is aborted with a bounded `discard` frame.
    pub async fn wait_ready(&mut self) -> Result<RecordingReady, RecordingBridgeError> {
        self.fail_if_stored()?;
        if !self.finished {
            return Err(RecordingBridgeError::InvalidState);
        }
        if let Some(ready) = self.ready {
            return Ok(ready);
        }
        if self.completed {
            return Err(RecordingBridgeError::InvalidState);
        }
        let timeout = self.hub.timeouts().ready;
        let event = match tokio::time::timeout(timeout, self.events.recv()).await {
            Ok(Some(event)) => event,
            Ok(None) => {
                self.completed = true;
                return Err(self
                    .failure
                    .get()
                    .cloned()
                    .unwrap_or(RecordingBridgeError::Disconnected));
            }
            Err(_) => {
                if let Some(error) = self.failure.get().cloned() {
                    self.completed = true;
                    return Err(error);
                }
                self.hub.abort_pending(&self.key, "timeout");
                self.completed = true;
                return Err(RecordingBridgeError::Timeout);
            }
        };
        match event {
            RecordingEvent::Ready(ready) => match self.validate_ready(ready) {
                Ok(()) => {
                    self.ready = Some(ready);
                    Ok(ready)
                }
                Err(error) => {
                    let reason = if error == RecordingBridgeError::BadReady {
                        "bad_ready"
                    } else {
                        "protocol_error"
                    };
                    self.hub.abort_pending(&self.key, reason);
                    self.completed = true;
                    Err(error)
                }
            },
            RecordingEvent::Error(code) => {
                self.completed = true;
                Err(RecordingBridgeError::RemoteError { code })
            }
            RecordingEvent::Committed => {
                self.hub.abort_pending(&self.key, "protocol_error");
                self.completed = true;
                Err(RecordingBridgeError::ProtocolError)
            }
        }
    }

    /// Sends `recording.commit` and waits for `recording.committed` within the commit timeout.
    ///
    /// On timeout the slot is aborted with a best-effort `recording.discard` (`timeout`).
    /// A stored bridge error is returned before any commit frame is queued.
    pub async fn commit(&mut self) -> Result<(), RecordingBridgeError> {
        self.fail_if_stored()?;
        if self.completed || !self.finished || self.ready.is_none() {
            return Err(RecordingBridgeError::InvalidState);
        }
        if let Err(error) = self.hub.send_commit(&self.key) {
            return Err(self.map_transport_error(error));
        }
        let timeout = self.hub.timeouts().commit;
        let event = match tokio::time::timeout(timeout, self.events.recv()).await {
            Ok(Some(event)) => event,
            Ok(None) => {
                self.completed = true;
                return Err(self
                    .failure
                    .get()
                    .cloned()
                    .unwrap_or(RecordingBridgeError::Disconnected));
            }
            Err(_) => {
                if let Some(error) = self.failure.get().cloned() {
                    self.completed = true;
                    return Err(error);
                }
                self.hub.abort_pending(&self.key, "timeout");
                self.completed = true;
                return Err(RecordingBridgeError::Timeout);
            }
        };
        match event {
            RecordingEvent::Committed => {
                self.completed = true;
                Ok(())
            }
            RecordingEvent::Error(code) => {
                self.completed = true;
                Err(RecordingBridgeError::RemoteError { code })
            }
            RecordingEvent::Ready(_) => {
                self.hub.abort_pending(&self.key, "protocol_error");
                self.completed = true;
                Err(RecordingBridgeError::ProtocolError)
            }
        }
    }

    /// Best-effort sends `recording.discard` with a bounded reason and frees the slot.
    ///
    /// The call is idempotent: discarding an already finished/aborted recording does nothing.
    pub fn discard(&mut self, reason: &str) -> Result<(), RecordingBridgeError> {
        if !valid_error_code(reason) {
            return Err(RecordingBridgeError::InvalidRequest);
        }
        if !self.completed {
            self.hub.abort_pending(&self.key, reason);
            self.completed = true;
        }
        Ok(())
    }

    fn map_transport_error(&mut self, error: RecordingBridgeError) -> RecordingBridgeError {
        if let Some(stored) = self.failure.get().cloned() {
            self.completed = true;
            return stored;
        }
        if terminal_failure(&error) {
            self.completed = true;
        }
        error
    }

    fn validate_ready(&self, ready: RecordingReady) -> Result<(), RecordingBridgeError> {
        match self.storage_mode {
            StorageMode::Passthrough => {
                let expected_size = self
                    .expected_byte_size
                    .ok_or(RecordingBridgeError::ProtocolError)?;
                let expected_sha = self
                    .expected_sha256
                    .ok_or(RecordingBridgeError::ProtocolError)?;
                let source_duration = self
                    .source_duration_ms
                    .ok_or(RecordingBridgeError::ProtocolError)?;
                if ready.byte_size != expected_size
                    || ready.sha256 != expected_sha
                    || ready.duration_ms != source_duration
                {
                    return Err(RecordingBridgeError::BadReady);
                }
            }
            StorageMode::OggTranscode => {
                if ready.duration_ms < MIN_RECORDING_DURATION_MS {
                    return Err(RecordingBridgeError::BadReady);
                }
            }
        }
        Ok(())
    }
}

impl std::fmt::Debug for BridgeRecording {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("BridgeRecording")
            .field("recording_id", &self.key.recording_id)
            .field("completed", &self.completed)
            .finish()
    }
}

impl Drop for BridgeRecording {
    fn drop(&mut self) {
        if !self.completed && self.failure.get().is_none() {
            self.hub.abort_pending(&self.key, "interrupted");
        }
    }
}

fn terminal_failure(error: &RecordingBridgeError) -> bool {
    matches!(
        error,
        RecordingBridgeError::QueueFull | RecordingBridgeError::Disconnected
    )
}
