//! Session lifecycle, title transitions, finalization, and discard handling for `TrackRecorder`.

use time::OffsetDateTime;

use super::super::audio::{
    AudioError, DetectedFormat, MAX_SNIFF_BYTES, SniffResult, looks_like_ogg, sniff_stream,
};
use super::super::domain::OutputFormat;
use super::super::paths::{build_recording_relative_path, timestamp_is_valid};
use super::super::track::TrackSlot;
use super::super::validation::validate_raw_title;
use super::{
    DiscardReason, MAX_PENDING_TITLES, MAX_PENDING_TRACKS, PendingTitle, Phase, RecordingEvent,
    TrackRecorder,
};

impl TrackRecorder {
    /// Consumes a chunk of ICY-stripped audio bytes, emitting any ready events.
    pub fn handle_audio(&mut self, bytes: &[u8], out: &mut Vec<RecordingEvent>) {
        if bytes.is_empty() || matches!(self.phase, Phase::Stopped) {
            return;
        }
        let mut rest = bytes;
        while !rest.is_empty() {
            if matches!(self.phase, Phase::Stopped) {
                return;
            }
            let phase = std::mem::replace(&mut self.phase, Phase::Stopped);
            match phase {
                Phase::Stopped => return,
                Phase::Streaming => {
                    self.phase = Phase::Streaming;
                    for piece in rest.chunks(super::pipeline::FEED_PIECE_BYTES) {
                        self.fed_offset = self.fed_offset.saturating_add(piece.len() as u64);
                        if let Err(error) = self.feed_stream_slice(piece, out) {
                            self.stop_with_error(error, out);
                            return;
                        }
                        if matches!(self.phase, Phase::Stopped) {
                            return;
                        }
                    }
                    return;
                }
                Phase::Detecting { mut buffer, titles } => {
                    let space = MAX_SNIFF_BYTES.saturating_sub(buffer.len());
                    if space == 0 {
                        self.stop_with_reason(DiscardReason::UnsupportedFormat, out);
                        return;
                    }
                    let take = rest.len().min(space);
                    buffer.extend_from_slice(&rest[..take]);
                    self.fed_offset = self.fed_offset.saturating_add(take as u64);
                    rest = &rest[take..];
                    match sniff_stream(&buffer, false) {
                        SniffResult::NeedMore => {
                            if buffer.len() >= MAX_SNIFF_BYTES {
                                self.stop_with_reason(DiscardReason::UnsupportedFormat, out);
                                return;
                            }
                            self.phase = Phase::Detecting { buffer, titles };
                        }
                        resolved => {
                            self.resolve_detection(resolved, buffer, titles, out);
                            if matches!(self.phase, Phase::Stopped) {
                                return;
                            }
                        }
                    }
                }
            }
        }
    }

    /// Reports one observed ICY `StreamTitle` at the current clean-audio offset.
    ///
    /// Invalid titles (empty, over 512 characters, or containing control characters) are treated
    /// as absence of a valid title and discard an active composition with `InvalidTitle`.
    /// A timestamp that cannot be safely normalized to UTC/RFC 3339 discards active tracks with
    /// `InvalidTimestamp` without starting a new composition or panicking.
    pub fn handle_title(
        &mut self,
        raw_title: &str,
        at: OffsetDateTime,
        out: &mut Vec<RecordingEvent>,
    ) {
        if matches!(self.phase, Phase::Stopped) {
            return;
        }
        if !timestamp_is_valid(at) {
            self.reject_invalid_timestamp(out);
            return;
        }
        let title = validate_raw_title(raw_title)
            .ok()
            .map(|_| raw_title.to_owned());
        let phase = std::mem::replace(&mut self.phase, Phase::Stopped);
        match phase {
            Phase::Stopped => {}
            Phase::Detecting { buffer, mut titles } => {
                titles.push_back(PendingTitle {
                    offset: self.fed_offset,
                    at,
                    title,
                });
                if titles.len() > MAX_PENDING_TITLES {
                    self.stop_with_reason(DiscardReason::BufferOverflow, out);
                } else {
                    self.phase = Phase::Detecting { buffer, titles };
                }
            }
            Phase::Streaming => {
                self.phase = Phase::Streaming;
                let offset = self.fed_offset;
                if let Err(error) = self.process_title_event(offset, at, title, out) {
                    self.stop_with_error(error, out);
                }
            }
        }
    }

    /// Reports metadata title expiry/staleness; the active track is discarded immediately.
    pub fn handle_title_expired(&mut self, _at: OffsetDateTime, out: &mut Vec<RecordingEvent>) {
        if matches!(self.phase, Phase::Stopped) {
            return;
        }
        self.discard_all_tracks(DiscardReason::TitleStale, out);
        self.current_title = None;
        if let Phase::Detecting { titles, .. } = &mut self.phase {
            titles.clear();
        }
    }

    /// Finishes the session: every unfinished composition is discarded, never finalized.
    pub fn finish(&mut self, _at: OffsetDateTime, out: &mut Vec<RecordingEvent>) {
        let phase = std::mem::replace(&mut self.phase, Phase::Stopped);
        match phase {
            Phase::Stopped => {}
            Phase::Detecting { buffer, .. } => {
                if !buffer.is_empty() {
                    let sniffed = sniff_stream(&buffer, true);
                    let is_ogg = looks_like_ogg(&buffer)
                        || matches!(
                            sniffed,
                            SniffResult::OggHeadersMissing
                                | SniffResult::Detected {
                                    format: DetectedFormat::OggVorbis | DetectedFormat::OggOpus,
                                    ..
                                }
                        );
                    let reason = if is_ogg && !self.config.ogg_transcode() {
                        DiscardReason::TranscoderUnavailable
                    } else {
                        match sniffed {
                            SniffResult::OggHeadersMissing => DiscardReason::OggHeadersMissing,
                            SniffResult::Invalid => DiscardReason::InvalidStream,
                            SniffResult::Detected {
                                format: DetectedFormat::OggVorbis | DetectedFormat::OggOpus,
                                ..
                            } if !self.config.ogg_transcode() => {
                                DiscardReason::TranscoderUnavailable
                            }
                            _ => DiscardReason::UnsupportedFormat,
                        }
                    };
                    out.push(RecordingEvent::Discard {
                        recording_id: None,
                        reason,
                    });
                }
                self.current_title = None;
                self.stream = None;
            }
            Phase::Streaming => {
                while let Some(track) = self.tracks.pop_front() {
                    let reason = if track.end_boundary.is_some() {
                        DiscardReason::InvalidStream
                    } else {
                        DiscardReason::SessionEnded
                    };
                    track.discard(reason, out);
                }
                self.current_title = None;
                self.stream = None;
            }
        }
    }

    /// Aborts the session due to an external failure, discarding all active compositions.
    pub fn abort(&mut self, reason: DiscardReason, out: &mut Vec<RecordingEvent>) {
        if matches!(self.phase, Phase::Stopped) {
            return;
        }
        self.stop_with_reason(reason, out);
    }

    /// Applies one title event at `offset`: the first valid title is only a baseline, repeats do
    /// not cut, a change closes the active slot and opens the next, and invalid titles/timestamps
    /// reset or discard state without starting a new composition.
    pub(super) fn process_title_event(
        &mut self,
        offset: u64,
        at: OffsetDateTime,
        title: Option<String>,
        out: &mut Vec<RecordingEvent>,
    ) -> Result<(), AudioError> {
        if !timestamp_is_valid(at) {
            self.reject_invalid_timestamp(out);
            return Ok(());
        }
        let Some(title) = title else {
            if !self.tracks.is_empty() {
                self.discard_all_tracks(DiscardReason::InvalidTitle, out);
            }
            self.current_title = None;
            return Ok(());
        };
        if self.current_title.is_none() {
            self.current_title = Some(title);
            return Ok(());
        }
        if self.current_title.as_deref() == Some(title.as_str()) {
            return Ok(());
        }
        if self.tracks.len() >= MAX_PENDING_TRACKS {
            return Err(AudioError::BufferOverflow);
        }
        let format = self.detected_format.ok_or(AudioError::InvalidStream)?;
        let recording_id = self.config.next_recording_id();
        let output_format = output_format_for(format);
        let relative_path = match build_recording_relative_path(
            self.config.station_id(),
            &title,
            recording_id,
            at,
            output_format,
        ) {
            Ok(path) => path,
            Err(_) => {
                self.reject_invalid_timestamp(out);
                return Ok(());
            }
        };
        if let Some(active) = self.tracks.back_mut()
            && active.end_boundary.is_none()
        {
            active.end_boundary = Some(offset);
            active.ended_at = Some(at);
        }
        let slot = TrackSlot::new(
            recording_id,
            title.clone(),
            at,
            offset,
            format,
            relative_path,
        );
        self.tracks.push_back(slot);
        self.current_title = Some(title);
        let frontier = self
            .stream
            .as_ref()
            .map_or(offset, super::StreamState::frontier);
        self.finalize_ready(frontier, out);
        Ok(())
    }

    /// Discards active/closing tracks with `InvalidTimestamp` and resets title state.
    fn reject_invalid_timestamp(&mut self, out: &mut Vec<RecordingEvent>) {
        let had_tracks = !self.tracks.is_empty();
        self.discard_all_tracks(DiscardReason::InvalidTimestamp, out);
        if !had_tracks {
            out.push(RecordingEvent::Discard {
                recording_id: None,
                reason: DiscardReason::InvalidTimestamp,
            });
        }
        self.current_title = None;
        if let Phase::Detecting { titles, .. } = &mut self.phase {
            titles.clear();
        }
    }

    /// Finalizes every closing slot whose end boundary is at or before the parser frontier, so a
    /// packet/frame that crosses a boundary always completes in the old track first.
    pub(super) fn finalize_ready(&mut self, frontier: u64, out: &mut Vec<RecordingEvent>) {
        let min_duration_ms = self.config.min_duration_ms();
        while self
            .tracks
            .front()
            .is_some_and(|front| front.end_boundary.is_some_and(|end| end <= frontier))
        {
            if let Some(track) = self.tracks.pop_front() {
                track.finish(min_duration_ms, out);
            }
        }
    }

    fn discard_all_tracks(&mut self, reason: DiscardReason, out: &mut Vec<RecordingEvent>) {
        while let Some(track) = self.tracks.pop_front() {
            track.discard(reason, out);
        }
    }

    pub(super) fn stop_with_error(&mut self, error: AudioError, out: &mut Vec<RecordingEvent>) {
        self.stop_with_reason(super::audio_error_reason(error), out);
    }

    pub(super) fn stop_with_reason(
        &mut self,
        reason: DiscardReason,
        out: &mut Vec<RecordingEvent>,
    ) {
        self.phase = Phase::Stopped;
        self.stream = None;
        self.current_title = None;
        let had_tracks = !self.tracks.is_empty();
        while let Some(track) = self.tracks.pop_front() {
            track.discard(reason, out);
        }
        if !had_tracks {
            out.push(RecordingEvent::Discard {
                recording_id: None,
                reason,
            });
        }
    }
}

fn output_format_for(format: DetectedFormat) -> OutputFormat {
    match format {
        DetectedFormat::Mp3 | DetectedFormat::OggVorbis | DetectedFormat::OggOpus => {
            OutputFormat::Mp3
        }
        DetectedFormat::Aac => OutputFormat::Aac,
    }
}
