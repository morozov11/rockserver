//! Bridge finish/ready/commit finalization and finalized metadata persistence.
//!
//! Kept as a sibling `impl` module so the event loop and transport orchestration stay bounded
//! and readable. Failures only affect the current recording and never panic or block audio.

use crate::{
    listening::parse_artist_title,
    recording::{NewTrackRecording, RecordingFinish, RecordingOutcome, StorageMode},
};

use super::{
    super::RecordingBridgeError, telemetry, types::ActiveRecording, worker::RecordingWorker,
};

impl RecordingWorker {
    /// Finishes one completed composition over its bridge recording handle and persists the
    /// finalized metadata row only after bridge commit.
    pub(super) async fn finalize(
        &mut self,
        mut recording: ActiveRecording,
        finish: RecordingFinish,
    ) {
        if let Err(error) = recording.bridge.finish(
            finish.source_duration_ms,
            finish.expected_byte_size,
            finish.expected_sha256,
        ) {
            self.fail_finalize(&mut recording, "finish", &error);
            return;
        }
        let ready = match recording.bridge.wait_ready().await {
            Ok(ready) => ready,
            Err(error) => {
                self.fail_finalize(&mut recording, "ready", &error);
                return;
            }
        };
        if let Err(error) = recording.bridge.commit().await {
            self.fail_finalize(&mut recording, "commit", &error);
            return;
        }

        let duration_ms = match recording.meta.storage_mode {
            StorageMode::Passthrough => finish.duration_ms.unwrap_or(finish.source_duration_ms),
            StorageMode::OggTranscode => ready.duration_ms,
        };
        let (artist, title) = parse_artist_title(&recording.meta.raw_title);
        let new_recording = NewTrackRecording {
            id: finish.recording_id,
            user_id: self.user_id,
            station_id: self.station_id.clone(),
            raw_title: recording.meta.raw_title.clone(),
            artist,
            title,
            storage_mode: recording.meta.storage_mode,
            source_codec: recording.meta.source_codec,
            output_format: recording.meta.output_format,
            bitrate_bps: finish.bitrate_bps,
            started_at: recording.meta.started_at,
            ended_at: finish.ended_at,
            duration_ms,
            byte_size: ready.byte_size,
            sha256: ready.sha256.to_vec(),
            relative_path: recording.meta.relative_path.clone(),
        };
        let mode = recording.meta.storage_mode.as_str();
        // Bound the metadata-store wait. A timeout means the insert outcome is unknown:
        // PostgreSQL may still complete a previously sent idempotent insert after the future
        // is dropped, while the HA file is already committed. This in-memory fake inserts only
        // after the delay, so dropping its future guarantees no row here; the metric records
        // the bounded timeout outcome without panicking or blocking the worker.
        let timeout = self.deps.hub.timeouts().settings_read;
        let inserted = tokio::time::timeout(
            timeout,
            self.deps.recording_store.insert_recording(new_recording),
        )
        .await;
        match inserted {
            Ok(Ok(RecordingOutcome::Inserted)) => {
                telemetry::finalized(&self.deps.metrics, mode);
                telemetry::log_finalized(mode);
            }
            Ok(Ok(RecordingOutcome::Ignored)) => {
                telemetry::store_error(&self.deps.metrics, "ignored");
            }
            Ok(Err(error)) => {
                let reason = match error {
                    crate::recording::RecordingError::Validation(_) => "validation",
                    crate::recording::RecordingError::Database => "database",
                };
                telemetry::store_error(&self.deps.metrics, reason);
            }
            Err(_) => {
                telemetry::store_error(&self.deps.metrics, "timeout");
            }
        }
    }

    fn fail_finalize(
        &mut self,
        recording: &mut ActiveRecording,
        stage: &'static str,
        error: &RecordingBridgeError,
    ) {
        telemetry::bridge_error(&self.deps.metrics, stage, error);
        telemetry::discarded(&self.deps.metrics, error.reason());
        // Bridge-reported errors and terminal failures already freed the slot; discard is
        // idempotent and only sends a frame for slots that are still open.
        let _ = recording.bridge.discard(error.reason());
    }
}
