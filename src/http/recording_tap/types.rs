//! Non-blocking relay-to-recording tap channel and bounded shared state.
//!
//! The producer side is called from the relay pump/connection tracker and only performs
//! atomic checks plus `try_send` on a bounded channel. It never awaits and never parses audio.
//! The consumer side lives in [`super::worker`] and is dropped when the relay connection ends.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use axum::body::Bytes;
use time::OffsetDateTime;
use tokio::sync::mpsc;

use crate::recording::{OutputFormat, SourceCodec, StorageMode};

use super::super::{BridgeRecording, RecordingStartSpec};

/// Bounded per-connection tap queue capacity (raw audio chunks plus title/end events).
pub(super) const DEFAULT_TAP_QUEUE_CAPACITY: usize = 128;

/// One ordered event observed by the relay tap for a single connection.
pub(crate) enum TapEvent {
    /// ICY-stripped audio bytes that were successfully queued to the listener body.
    Audio(Bytes),
    /// One metadata block observed at the current clean-stream offset.
    ///
    /// `raw_title = None` represents a present but empty/malformed metadata title, which
    /// `TrackRecorder` treats as an invalid title event.
    Title {
        raw_title: Option<String>,
        at: OffsetDateTime,
    },
    /// The active title became stale; the recorder discards its current composition.
    TitleExpired(OffsetDateTime),
    /// The relay pump ended; `interrupted` distinguishes server cancellation from normal end.
    SessionEnd {
        interrupted: bool,
        at: OffsetDateTime,
    },
}

/// Shared lock-free state between the relay tap and its recording worker.
pub(super) struct TapShared {
    active: AtomicBool,
    failed: AtomicBool,
}

impl TapShared {
    /// Creates shared tap state with the initial optimistic active flag.
    pub(super) fn new(active: bool) -> Self {
        Self {
            active: AtomicBool::new(active),
            failed: AtomicBool::new(false),
        }
    }

    /// Returns whether the producer currently forwards relay events to the worker.
    pub(super) fn is_active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }

    /// Updates the producer's active gate (set by the worker after settings checks).
    pub(super) fn set_active(&self, value: bool) {
        self.active.store(value, Ordering::Release);
    }

    /// Returns whether a queue overflow or closed channel poisoned this session's tap.
    pub(super) fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }

    /// Marks the tap failed and stops further producer sends for this session.
    pub(super) fn mark_failed(&self) {
        self.failed.store(true, Ordering::Release);
        self.active.store(false, Ordering::Release);
    }

    /// Clears a startup-probe failure when no recorder existed and the setting is off.
    pub(super) fn clear_failed(&self) {
        self.failed.store(false, Ordering::Release);
    }
}

/// Cloneable producer handle wired into one relay connection tracker.
///
/// Dropping the last producer closes the bounded channel, which makes the worker abort any
/// in-flight recording and exit.
#[derive(Clone)]
pub(crate) struct RecordingTap {
    sender: mpsc::Sender<TapEvent>,
    shared: Arc<TapShared>,
}

impl RecordingTap {
    /// Wraps a bounded sender and shared producer state for one relay connection.
    pub(super) fn new(sender: mpsc::Sender<TapEvent>, shared: Arc<TapShared>) -> Self {
        Self { sender, shared }
    }

    /// Records one clean audio chunk after it was queued to the listener.
    pub(crate) fn on_audio(&self, bytes: &Bytes) {
        if !self.shared.is_active() {
            return;
        }
        self.try_send(TapEvent::Audio(bytes.clone()));
    }

    /// Records one observed metadata title (or an invalid/empty title when `None`).
    ///
    /// Allocation of the owned title happens only after checking that the tap is active so a
    /// disabled setting or offline bridge never allocates on the relay hot path.
    pub(crate) fn on_title(&self, raw_title: Option<&str>, at: OffsetDateTime) {
        if !self.shared.is_active() {
            return;
        }
        let raw_title = raw_title.map(str::to_owned);
        self.try_send(TapEvent::Title { raw_title, at });
    }

    /// Records title staleness expiration.
    pub(crate) fn on_title_expired(&self, at: OffsetDateTime) {
        if !self.shared.is_active() {
            return;
        }
        self.try_send(TapEvent::TitleExpired(at));
    }

    /// Records the end of the relay session (normal finish or server interruption).
    pub(crate) fn on_session_end(&self, interrupted: bool, at: OffsetDateTime) {
        if !self.shared.is_active() && !self.shared.failed() {
            return;
        }
        self.try_send(TapEvent::SessionEnd { interrupted, at });
    }

    /// Non-blocking bounded send; any overflow or closed channel poisons this session's tap.
    fn try_send(&self, event: TapEvent) {
        if self.shared.failed() {
            return;
        }
        match self.sender.try_send(event) {
            Ok(()) => {}
            Err(mpsc::error::TrySendError::Full(_) | mpsc::error::TrySendError::Closed(_)) => {
                self.shared.mark_failed();
            }
        }
    }

    /// Creates an isolated tap channel for unit tests.
    #[cfg(test)]
    pub(crate) fn test_pair(active: bool, capacity: usize) -> (Self, mpsc::Receiver<TapEvent>) {
        let shared = Arc::new(TapShared::new(active));
        let (sender, receiver) = mpsc::channel(capacity.max(1));
        (Self::new(sender, shared), receiver)
    }
}

/// Metadata retained from a `RecordingStart` event for final transport and DB persistence.
pub(super) struct RecordingMeta {
    pub(super) raw_title: String,
    pub(super) storage_mode: StorageMode,
    pub(super) source_codec: SourceCodec,
    pub(super) output_format: OutputFormat,
    pub(super) relative_path: String,
    pub(super) started_at: OffsetDateTime,
}

impl From<&crate::recording::RecordingStart> for RecordingMeta {
    fn from(start: &crate::recording::RecordingStart) -> Self {
        Self {
            raw_title: start.raw_title.clone(),
            storage_mode: start.storage_mode,
            source_codec: start.source_codec,
            output_format: start.output_format,
            relative_path: start.relative_path.clone(),
            started_at: start.started_at,
        }
    }
}

/// One active bridge recording and the domain metadata needed to finalize it.
pub(super) struct ActiveRecording {
    pub(super) bridge: BridgeRecording,
    pub(super) meta: RecordingMeta,
}

impl ActiveRecording {
    /// Associates an active bridge handle with the start event metadata for finalization.
    pub(super) fn from_start(
        bridge: BridgeRecording,
        start: &crate::recording::RecordingStart,
    ) -> Self {
        Self {
            bridge,
            meta: RecordingMeta::from(start),
        }
    }
}

/// Convenience conversion from a domain start event to the transport start spec.
pub(super) fn start_spec(start: &crate::recording::RecordingStart) -> RecordingStartSpec {
    RecordingStartSpec::from(start)
}
