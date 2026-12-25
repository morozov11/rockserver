//! Gated recording-store fake whose chosen settings read blocks until released.

#![allow(dead_code)]

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use async_trait::async_trait;
use rockserver::recording::{
    NewTrackRecording, RecordingError, RecordingOutcome, RecordingStore, TrackRecordingListItem,
};
use uuid::Uuid;

/// Recording store whose `gate_read`-th setting read blocks until released, returning the value
/// captured before the wait, so tests can mutate bridge state during an overview store await.
pub struct GatedRecordingStore {
    enabled: Arc<AtomicBool>,
    started: tokio::sync::mpsc::UnboundedSender<()>,
    release: Arc<tokio::sync::Notify>,
    gate_read: usize,
    reads: AtomicUsize,
}

impl GatedRecordingStore {
    pub fn new(
        initial: bool,
        gate_read: usize,
        started: tokio::sync::mpsc::UnboundedSender<()>,
        release: Arc<tokio::sync::Notify>,
    ) -> Self {
        Self {
            enabled: Arc::new(AtomicBool::new(initial)),
            started,
            release,
            gate_read,
            reads: AtomicUsize::new(0),
        }
    }
}

#[async_trait]
impl RecordingStore for GatedRecordingStore {
    async fn record_tracks_enabled(&self, _: Uuid) -> Result<bool, RecordingError> {
        let read = self.reads.fetch_add(1, Ordering::SeqCst) + 1;
        if read == self.gate_read {
            let captured = self.enabled.load(Ordering::SeqCst);
            let _ = self.started.send(());
            self.release.notified().await;
            Ok(captured)
        } else {
            Ok(self.enabled.load(Ordering::SeqCst))
        }
    }

    async fn set_record_tracks_enabled(
        &self,
        _: Uuid,
        enabled: bool,
    ) -> Result<bool, RecordingError> {
        self.enabled.store(enabled, Ordering::SeqCst);
        Ok(true)
    }

    async fn insert_recording(
        &self,
        _: NewTrackRecording,
    ) -> Result<RecordingOutcome, RecordingError> {
        Err(RecordingError::Database)
    }

    async fn list_recordings_for_user(
        &self,
        _: Uuid,
        _: Option<&str>,
        _: usize,
        _: usize,
    ) -> Result<Vec<TrackRecordingListItem>, RecordingError> {
        Err(RecordingError::Database)
    }
}
