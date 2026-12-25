//! Observable recording-store wrapper for relay recording failure and timing tests.

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use async_trait::async_trait;
use rockserver::recording::{
    InMemoryRecordingStore, NewTrackRecording, RecordingError, RecordingOutcome, RecordingStore,
    TrackRecordingListItem,
};
use uuid::Uuid;

/// Behavior injected into [`ObservedRecordingStore`] reads/inserts.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum StoreMode {
    #[default]
    Normal,
    FailEnabledReads,
    HangEnabledReads,
    FailInsert,
    SlowInsert(Duration),
}

/// Delegating store that counts settings reads and injects bounded failures/delays.
pub struct ObservedRecordingStore {
    inner: Arc<InMemoryRecordingStore>,
    mode: Mutex<StoreMode>,
    enabled_reads: Arc<AtomicUsize>,
}

impl ObservedRecordingStore {
    /// Wraps an in-memory store in normal mode.
    pub fn new(inner: Arc<InMemoryRecordingStore>) -> Self {
        Self {
            inner,
            mode: Mutex::new(StoreMode::Normal),
            enabled_reads: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Changes the injected behavior for later reads/inserts.
    pub fn set_mode(&self, mode: StoreMode) {
        *self.mode.lock().unwrap() = mode;
    }

    /// Returns the number of `record_tracks_enabled` reads observed so far.
    pub fn enabled_read_count(&self) -> usize {
        self.enabled_reads.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl RecordingStore for ObservedRecordingStore {
    async fn record_tracks_enabled(&self, user_id: Uuid) -> Result<bool, RecordingError> {
        self.enabled_reads.fetch_add(1, Ordering::SeqCst);
        let mode = *self.mode.lock().unwrap();
        match mode {
            StoreMode::FailEnabledReads => Err(RecordingError::Database),
            StoreMode::HangEnabledReads => {
                std::future::pending::<()>().await;
                unreachable!("pending future never completes")
            }
            _ => self.inner.record_tracks_enabled(user_id).await,
        }
    }

    async fn set_record_tracks_enabled(
        &self,
        user_id: Uuid,
        enabled: bool,
    ) -> Result<bool, RecordingError> {
        self.inner.set_record_tracks_enabled(user_id, enabled).await
    }

    async fn insert_recording(
        &self,
        recording: NewTrackRecording,
    ) -> Result<RecordingOutcome, RecordingError> {
        let mode = *self.mode.lock().unwrap();
        match mode {
            StoreMode::FailInsert => Err(RecordingError::Database),
            StoreMode::SlowInsert(delay) => {
                tokio::time::sleep(delay).await;
                self.inner.insert_recording(recording).await
            }
            _ => self.inner.insert_recording(recording).await,
        }
    }

    async fn list_recordings_for_user(
        &self,
        user_id: Uuid,
        station_id: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<TrackRecordingListItem>, RecordingError> {
        self.inner
            .list_recordings_for_user(user_id, station_id, limit, offset)
            .await
    }
}
