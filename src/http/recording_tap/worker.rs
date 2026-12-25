//! Ordered per-session recording worker and TrackRecorder event orchestration.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
};

use tokio::sync::mpsc;
use uuid::Uuid;

use crate::recording::{DiscardReason, RecordingEvent, RecordingStart, StorageMode, TrackRecorder};

use super::{
    telemetry,
    types::{ActiveRecording, TapEvent, TapShared, start_spec},
};

/// Bounded recent rejected-recording ids whose remaining TrackRecorder events must be ignored.
struct RejectedIds {
    set: HashSet<Uuid>,
    order: VecDeque<Uuid>,
}

impl RejectedIds {
    const CAPACITY: usize = 64;

    fn new() -> Self {
        Self {
            set: HashSet::new(),
            order: VecDeque::new(),
        }
    }

    fn insert(&mut self, id: Uuid) {
        if self.set.insert(id) {
            self.order.push_back(id);
            while self.order.len() > Self::CAPACITY {
                if let Some(oldest) = self.order.pop_front() {
                    self.set.remove(&oldest);
                }
            }
        }
    }

    fn contains(&self, id: &Uuid) -> bool {
        self.set.contains(id)
    }

    fn remove(&mut self, id: &Uuid) -> bool {
        self.set.remove(id)
    }
}

/// Per-connection worker consuming ordered tap events without blocking the relay audio path.
pub(super) struct RecordingWorker {
    pub(super) deps: Arc<super::service::ServiceDeps>,
    pub(super) user_id: Uuid,
    pub(super) station_id: String,
    pub(super) shared: Arc<TapShared>,
    pub(super) receiver: mpsc::Receiver<TapEvent>,
    pub(super) recorder: Option<TrackRecorder>,
    pub(super) active: HashMap<Uuid, ActiveRecording>,
    rejected: RejectedIds,
    pub(super) recorder_ogg_transcode: Option<bool>,
    pub(super) pending_ogg_transcode: Option<bool>,
    pub(super) last_storage_mode: Option<StorageMode>,
    pub(super) received_audio: bool,
}

impl RecordingWorker {
    /// Creates an idle worker for one relay session; settings are checked on `run`.
    pub(super) fn new(
        deps: Arc<super::service::ServiceDeps>,
        user_id: Uuid,
        station_id: String,
        shared: Arc<TapShared>,
        receiver: mpsc::Receiver<TapEvent>,
    ) -> Self {
        Self {
            deps,
            user_id,
            station_id,
            shared,
            receiver,
            recorder: None,
            active: HashMap::new(),
            rejected: RejectedIds::new(),
            recorder_ogg_transcode: None,
            pending_ogg_transcode: None,
            last_storage_mode: None,
            received_audio: false,
        }
    }

    /// Handles TrackRecorder events in order; one input event may emit several output events.
    pub(super) async fn process_events(&mut self, events: Vec<RecordingEvent>) {
        for event in events {
            match event {
                RecordingEvent::Start(start) => self.handle_start(start).await,
                RecordingEvent::Chunk {
                    recording_id,
                    bytes,
                } => {
                    self.handle_chunk(recording_id, &bytes);
                }
                RecordingEvent::Finish(finish) => {
                    let Some(recording) = self.take_active(finish.recording_id) else {
                        continue;
                    };
                    self.finalize(recording, finish).await;
                }
                RecordingEvent::Discard {
                    recording_id,
                    reason,
                } => self.handle_discard(recording_id, reason),
            }
        }
    }

    /// Calls verified start for one composition; failures reject the id without breaking the
    /// recorder, counting the bounded error and discard once (later events for it are ignored).
    async fn handle_start(&mut self, start: RecordingStart) {
        self.last_storage_mode = Some(start.storage_mode);
        let spec = start_spec(&start);
        let result = self
            .deps
            .hub
            .start_recording_verified(
                self.deps.bridge_store.as_ref(),
                self.deps.recording_store.as_ref(),
                self.user_id,
                spec,
            )
            .await;
        match result {
            Ok(bridge) => {
                telemetry::started(&self.deps.metrics, start.storage_mode.as_str());
                self.active.insert(
                    start.recording_id,
                    ActiveRecording::from_start(bridge, &start),
                );
            }
            Err(error) => {
                telemetry::bridge_error(&self.deps.metrics, "start", &error);
                telemetry::discarded(&self.deps.metrics, error.reason());
                self.rejected.insert(start.recording_id);
            }
        }
    }

    /// Forwards one bounded chunk; transport failure frees the slot, marks the id rejected and
    /// counts the bounded discard once so a late TrackRecorder finish/discard is ignored.
    fn handle_chunk(&mut self, recording_id: Uuid, bytes: &[u8]) {
        if self.rejected.contains(&recording_id) {
            return;
        }
        let Some(recording) = self.active.get_mut(&recording_id) else {
            return;
        };
        match recording.bridge.send_chunk(bytes) {
            Ok(()) => {
                telemetry::bytes_forwarded(
                    &self.deps.metrics,
                    recording.meta.storage_mode.as_str(),
                    bytes.len() as u64,
                );
            }
            Err(error) => {
                telemetry::bridge_error(&self.deps.metrics, "chunk", &error);
                telemetry::discarded(&self.deps.metrics, error.reason());
                if let Some(mut failed) = self.active.remove(&recording_id) {
                    let _ = failed.bridge.discard(error.reason());
                }
                self.rejected.insert(recording_id);
            }
        }
    }

    fn take_active(&mut self, recording_id: Uuid) -> Option<ActiveRecording> {
        if self.rejected.remove(&recording_id) {
            return None;
        }
        self.active.remove(&recording_id)
    }

    /// Applies one TrackRecorder discard: started recordings close their bridge slot and are
    /// counted once; rejected ids are ignored; session-level `Interrupted` (no recording id)
    /// is always suppressed so abort order cannot affect metrics or double-count with slots.
    fn handle_discard(&mut self, recording_id: Option<Uuid>, reason: DiscardReason) {
        if let Some(recording_id) = recording_id {
            if self.rejected.remove(&recording_id) {
                return;
            }
            if let Some(mut recording) = self.active.remove(&recording_id) {
                let _ = recording.bridge.discard(reason.as_str());
                telemetry::discarded(&self.deps.metrics, reason.as_str());
            }
        } else {
            if reason == DiscardReason::Interrupted {
                return;
            }
            telemetry::discarded(&self.deps.metrics, reason.as_str());
        }
    }

    /// Cleans up any recording handle that was not closed by a normal discard/finish event.
    pub(super) fn cleanup_active(&mut self, reason: &str) {
        let remaining: Vec<_> = self.active.drain().collect();
        for (_, mut recording) in remaining {
            let _ = recording.bridge.discard(reason);
            telemetry::discarded(&self.deps.metrics, reason);
        }
    }
}
