//! Worker lifecycle: settings/capability refresh, tap gating, and session cleanup paths.

use time::OffsetDateTime;

use crate::recording::{DetectedFormat, DiscardReason, RecorderConfig, StorageMode, TrackRecorder};

use super::{super::RecordingCapabilities, types::TapEvent, worker::RecordingWorker};

impl RecordingWorker {
    /// Runs the worker until the relay session ends, the tap overflows, or the sender closes.
    pub(super) async fn run(mut self) {
        let initial = self.initial_refresh().await;
        self.shared.set_active(initial);
        if !initial {
            // A startup probe overflow before any recorder existed is not a lost recording.
            self.shared.clear_failed();
        }
        let period = self.deps.poll_interval;
        let mut interval = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                biased;
                _ = interval.tick() => {
                    self.refresh().await;
                    if self.handle_failure_flag().await {
                        break;
                    }
                }
                event = self.receiver.recv() => {
                    let Some(event) = event else {
                        self.abort_and_cleanup().await;
                        break;
                    };
                    if self.handle_failure_flag().await {
                        break;
                    }
                    if let TapEvent::SessionEnd { interrupted, at } = event {
                        self.end_session(interrupted, at).await;
                        break;
                    }
                    self.handle_event(event).await;
                    if self.handle_failure_flag().await {
                        break;
                    }
                }
            }
        }
    }

    /// Performs the initial bounded setting check before processing queued session events.
    async fn initial_refresh(&mut self) -> bool {
        if let Some(capabilities) = self.deps.effective_capabilities(self.user_id).await {
            self.enable(capabilities);
            true
        } else {
            false
        }
    }

    /// Re-evaluates the owner's setting/bridge state on the bounded polling interval.
    async fn refresh(&mut self) {
        let Some(capabilities) = self.deps.effective_capabilities(self.user_id).await else {
            self.shared.set_active(false);
            if self.recorder.is_some() {
                self.disable_recorder().await;
            }
            return;
        };
        let desired = capabilities.ogg_transcode;
        if self.recorder_ogg_transcode != Some(desired) || self.pending_ogg_transcode.is_some() {
            if self.recorder_ogg_transcode == Some(desired) {
                self.pending_ogg_transcode = None;
            } else if self.has_active_passthrough() || self.format_unknown() {
                // Do not interrupt an active passthrough composition or reset an unresolved
                // stream's baseline for an Ogg-only capability flip; remember the new bit and
                // apply it once the track finishes or the format is known.
                self.pending_ogg_transcode = Some(desired);
            } else if self.is_known_passthrough_stream() {
                // The stream codec is fixed for the session, so this passthrough recorder is
                // unaffected by `ogg_transcode`; adopt the bit for future decisions without a
                // restart or baseline reset.
                self.recorder_ogg_transcode = Some(desired);
                self.pending_ogg_transcode = None;
            } else {
                // Ogg/Opus stream or terminally stopped recorder: rebuild from a fresh baseline.
                self.rebuild_recorder(desired).await;
                self.pending_ogg_transcode = None;
            }
            return;
        }
        if self
            .recorder
            .as_ref()
            .is_some_and(TrackRecorder::is_stopped)
        {
            // Terminal format/parse stop: keep the worker idle without feeding more bytes
            // until the setting or capability actually changes.
            self.shared.set_active(false);
        }
    }

    fn has_active_passthrough(&self) -> bool {
        self.active
            .values()
            .any(|recording| recording.meta.storage_mode == StorageMode::Passthrough)
    }

    fn is_known_passthrough_stream(&self) -> bool {
        let Some(recorder) = self
            .recorder
            .as_ref()
            .filter(|recorder| !recorder.is_stopped())
        else {
            return false;
        };
        let detected_passthrough = recorder
            .detected_format()
            .is_some_and(|format| matches!(format, DetectedFormat::Mp3 | DetectedFormat::Aac));
        detected_passthrough || self.last_storage_mode == Some(StorageMode::Passthrough)
    }

    fn format_unknown(&self) -> bool {
        self.recorder
            .as_ref()
            .is_some_and(|recorder| !recorder.is_stopped() && recorder.detected_format().is_none())
    }

    /// Applies a deferred capability change once the active passthrough track has finished.
    pub(super) async fn apply_pending_capability_if_idle(&mut self) {
        let Some(pending) = self.pending_ogg_transcode else {
            return;
        };
        if self.has_active_passthrough() {
            return;
        }
        if self.recorder.is_none() {
            self.pending_ogg_transcode = None;
            return;
        }
        if self.recorder_ogg_transcode == Some(pending) {
            self.pending_ogg_transcode = None;
            return;
        }
        if self.is_known_passthrough_stream() {
            self.recorder_ogg_transcode = Some(pending);
            self.pending_ogg_transcode = None;
            return;
        }
        if self.format_unknown() {
            return;
        }
        self.pending_ogg_transcode = None;
        self.rebuild_recorder(pending).await;
    }

    fn enable(&mut self, capabilities: RecordingCapabilities) {
        self.enable_with_ogg(capabilities.ogg_transcode);
    }

    fn enable_with_ogg(&mut self, ogg_transcode: bool) {
        if self.recorder.is_none() {
            self.recorder = Some(TrackRecorder::new(RecorderConfig::new(
                self.station_id.clone(),
                ogg_transcode,
            )));
            self.recorder_ogg_transcode = Some(ogg_transcode);
            self.pending_ogg_transcode = None;
            self.last_storage_mode = None;
            self.received_audio = false;
        }
    }

    /// Rebuilds the recorder for the new capability from a fresh baseline, discarding any
    /// active Ogg/other work conservatively.
    async fn rebuild_recorder(&mut self, ogg_transcode: bool) {
        self.shared.set_active(false);
        self.recorder_ogg_transcode = None;
        self.pending_ogg_transcode = None;
        self.last_storage_mode = None;
        if let Some(mut recorder) = self.recorder.take() {
            if self.received_audio {
                let mut events = Vec::new();
                recorder.abort(DiscardReason::Interrupted, &mut events);
                self.process_events(events).await;
            }
            self.cleanup_active("interrupted");
        }
        self.received_audio = false;
        self.enable_with_ogg(ogg_transcode);
        self.shared.set_active(true);
    }

    /// Stops and discards active work when the setting is disabled or the bridge goes offline.
    async fn disable_recorder(&mut self) {
        self.shared.set_active(false);
        self.recorder_ogg_transcode = None;
        self.pending_ogg_transcode = None;
        self.last_storage_mode = None;
        let Some(mut recorder) = self.recorder.take() else {
            self.received_audio = false;
            return;
        };
        if self.received_audio {
            let mut events = Vec::new();
            recorder.abort(DiscardReason::Interrupted, &mut events);
            self.process_events(events).await;
        }
        self.received_audio = false;
        self.cleanup_active("interrupted");
    }

    /// Handles a poisoned tap (queue overflow/closed channel), aborting active compositions.
    ///
    /// Returns `true` when the worker must exit. If no recorder was active (startup probe while
    /// the setting is off), the flag is cleared so later enabling can still work.
    async fn handle_failure_flag(&mut self) -> bool {
        if !self.shared.failed() {
            return false;
        }
        self.shared.set_active(false);
        self.recorder_ogg_transcode = None;
        self.pending_ogg_transcode = None;
        self.last_storage_mode = None;
        let Some(mut recorder) = self.recorder.take() else {
            self.shared.clear_failed();
            return false;
        };
        let mut events = Vec::new();
        recorder.abort(DiscardReason::BufferOverflow, &mut events);
        self.process_events(events).await;
        self.received_audio = false;
        self.cleanup_active("interrupted");
        true
    }

    /// Processes one ordered relay tap event through `TrackRecorder`.
    async fn handle_event(&mut self, event: TapEvent) {
        let Some(recorder) = self.recorder.as_mut() else {
            // Recording is currently disabled: discard raw events without parsing.
            return;
        };
        let mut events = Vec::new();
        match event {
            TapEvent::Audio(bytes) => {
                if !bytes.is_empty() {
                    self.received_audio = true;
                }
                recorder.handle_audio(&bytes, &mut events);
            }
            TapEvent::Title { raw_title, at } => match raw_title {
                Some(title) => recorder.handle_title(&title, at, &mut events),
                None => recorder.handle_title("", at, &mut events),
            },
            TapEvent::TitleExpired(at) => recorder.handle_title_expired(at, &mut events),
            TapEvent::SessionEnd { .. } => {}
        }
        self.process_events(events).await;
        if self
            .recorder
            .as_ref()
            .is_some_and(TrackRecorder::is_stopped)
        {
            // Stop copying/queueing bytes from the relay once the recorder terminally stopped.
            self.shared.set_active(false);
        }
        self.apply_pending_capability_if_idle().await;
    }

    /// Ends the session: normal finish discards unfinished tracks, interruption aborts them.
    async fn end_session(&mut self, interrupted: bool, at: OffsetDateTime) {
        self.shared.set_active(false);
        self.recorder_ogg_transcode = None;
        self.pending_ogg_transcode = None;
        self.last_storage_mode = None;
        let Some(mut recorder) = self.recorder.take() else {
            self.cleanup_active("interrupted");
            return;
        };
        if !interrupted || self.received_audio {
            let mut events = Vec::new();
            if interrupted {
                recorder.abort(DiscardReason::Interrupted, &mut events);
            } else {
                recorder.finish(at, &mut events);
            }
            self.process_events(events).await;
        }
        self.received_audio = false;
        self.cleanup_active("interrupted");
    }

    /// Closes the tap channel unexpectedly (relay task dropped without an explicit end event).
    async fn abort_and_cleanup(&mut self) {
        self.shared.set_active(false);
        self.recorder_ogg_transcode = None;
        self.pending_ogg_transcode = None;
        self.last_storage_mode = None;
        if let Some(mut recorder) = self.recorder.take()
            && self.received_audio
        {
            let mut events = Vec::new();
            recorder.abort(DiscardReason::Interrupted, &mut events);
            self.process_events(events).await;
        }
        self.received_audio = false;
        self.cleanup_active("interrupted");
    }
}
