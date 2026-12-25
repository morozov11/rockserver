//! Detection replay, streaming drain, and per-frame/per-packet routing for `TrackRecorder`.

use std::{collections::VecDeque, sync::Arc};

use super::super::audio::{
    AdtsFrameParser, AudioError, DetectedFormat, Mp3FrameParser, OggAudioPacket, OggCodec,
    OggDemuxer, OggHeaders, SniffResult, opus_packet_samples,
};
use super::super::track::OggPacketMeasure;
use super::{PendingTitle, Phase, RecordingEvent, StreamState, TrackRecorder, audio_error_reason};

pub(super) const FEED_PIECE_BYTES: usize = 8 * 1024;

impl TrackRecorder {
    pub(super) fn resolve_detection(
        &mut self,
        result: SniffResult,
        buffer: Vec<u8>,
        titles: VecDeque<PendingTitle>,
        out: &mut Vec<RecordingEvent>,
    ) {
        match result {
            SniffResult::Detected {
                format,
                codec_start,
            } => {
                if matches!(format, DetectedFormat::OggVorbis | DetectedFormat::OggOpus)
                    && !self.config.ogg_transcode()
                {
                    self.stop_with_reason(super::DiscardReason::TranscoderUnavailable, out);
                    return;
                }
                let stream = match format {
                    DetectedFormat::Mp3 => StreamState::Mp3(Mp3FrameParser::new(codec_start)),
                    DetectedFormat::Aac => StreamState::Aac(AdtsFrameParser::new(codec_start)),
                    DetectedFormat::OggVorbis | DetectedFormat::OggOpus => {
                        match OggDemuxer::new(format, codec_start) {
                            Ok(demuxer) => StreamState::Ogg(demuxer),
                            Err(error) => {
                                self.stop_with_reason(audio_error_reason(error), out);
                                return;
                            }
                        }
                    }
                };
                self.detected_format = Some(format);
                self.stream = Some(stream);
                self.phase = Phase::Streaming;
                self.replay_detected(&buffer, codec_start as usize, titles, out);
            }
            SniffResult::OggHeadersMissing => {
                let reason = if self.config.ogg_transcode() {
                    super::DiscardReason::OggHeadersMissing
                } else {
                    super::DiscardReason::TranscoderUnavailable
                };
                self.stop_with_reason(reason, out);
            }
            SniffResult::Hls | SniffResult::Unsupported => {
                self.stop_with_reason(super::DiscardReason::UnsupportedFormat, out);
            }
            SniffResult::Invalid => {
                let reason = if self.config.ogg_transcode() {
                    super::DiscardReason::InvalidStream
                } else {
                    super::DiscardReason::TranscoderUnavailable
                };
                self.stop_with_reason(reason, out);
            }
            SniffResult::NeedMore => {
                self.phase = Phase::Detecting { buffer, titles };
            }
        }
    }

    /// Interleaves buffered audio segments with title events captured during format detection.
    pub(super) fn replay_detected(
        &mut self,
        buffer: &[u8],
        codec_start: usize,
        titles: VecDeque<PendingTitle>,
        out: &mut Vec<RecordingEvent>,
    ) {
        let mut pos = codec_start.min(buffer.len());
        for event in titles {
            let target = event.offset.min(buffer.len() as u64) as usize;
            if target > pos {
                if let Err(error) = self.feed_stream_slice(&buffer[pos..target], out) {
                    self.stop_with_error(error, out);
                    return;
                }
                pos = target;
            }
            if let Err(error) = self.process_title_event(event.offset, event.at, event.title, out) {
                self.stop_with_error(error, out);
                return;
            }
            if matches!(self.phase, Phase::Stopped) {
                return;
            }
        }
        if pos < buffer.len()
            && let Err(error) = self.feed_stream_slice(&buffer[pos..], out)
        {
            self.stop_with_error(error, out);
        }
    }

    /// Feeds bounded pieces to the active demuxer/parser, draining complete frames/packets.
    pub(super) fn feed_stream_slice(
        &mut self,
        bytes: &[u8],
        out: &mut Vec<RecordingEvent>,
    ) -> Result<(), AudioError> {
        if bytes.is_empty() {
            return Ok(());
        }
        let mut stream = self.stream.take().ok_or(AudioError::InvalidStream)?;
        let mut frame = Vec::new();
        let mut result = Ok(());
        for piece in bytes.chunks(FEED_PIECE_BYTES) {
            let step = match &mut stream {
                StreamState::Mp3(parser) => {
                    let mut step = parser.push(piece);
                    while step.is_ok() {
                        match parser.take_frame(&mut frame) {
                            Ok(Some(unit)) => {
                                let frontier_after = parser.frontier();
                                let hint = i32::try_from(unit.header.bitrate_bps)
                                    .unwrap_or(i32::MAX)
                                    .max(1);
                                step = self.process_passthrough_frame(
                                    unit.start_offset,
                                    &frame,
                                    unit.header.sample_rate,
                                    u32::from(unit.header.samples_per_frame),
                                    hint,
                                    frontier_after,
                                    out,
                                );
                            }
                            Ok(None) => break,
                            Err(error) => step = Err(error),
                        }
                    }
                    step
                }
                StreamState::Aac(parser) => {
                    let mut step = parser.push(piece);
                    while step.is_ok() {
                        match parser.take_frame(&mut frame) {
                            Ok(Some(unit)) => {
                                let frontier_after = parser.frontier();
                                let samples_per_frame = unit.header.samples;
                                let hint = adts_bitrate_hint(
                                    unit.header.frame_len,
                                    unit.header.sample_rate,
                                    samples_per_frame,
                                );
                                step = self.process_passthrough_frame(
                                    unit.start_offset,
                                    &frame,
                                    unit.header.sample_rate,
                                    samples_per_frame,
                                    hint,
                                    frontier_after,
                                    out,
                                );
                            }
                            Ok(None) => break,
                            Err(error) => step = Err(error),
                        }
                    }
                    step
                }
                StreamState::Ogg(demuxer) => {
                    let mut step = demuxer.push(piece);
                    while step.is_ok() {
                        match demuxer.next_audio_packet() {
                            Ok(Some(packet)) => {
                                let Some(headers) = demuxer.headers().cloned() else {
                                    step = Err(AudioError::OggHeadersMissing);
                                    break;
                                };
                                let measure = match &headers.codec {
                                    OggCodec::Vorbis(info) => {
                                        match info.packet_blocksize(&packet.data) {
                                            Ok(block) => OggPacketMeasure::VorbisBlock(block),
                                            Err(error) => {
                                                step = Err(error);
                                                break;
                                            }
                                        }
                                    }
                                    OggCodec::Opus(_) => match opus_packet_samples(&packet.data) {
                                        Ok(samples) => OggPacketMeasure::OpusSamples(samples),
                                        Err(error) => {
                                            step = Err(error);
                                            break;
                                        }
                                    },
                                };
                                let frontier_after = demuxer.frontier();
                                step = self.process_ogg_packet(
                                    &packet,
                                    measure,
                                    &headers,
                                    frontier_after,
                                    out,
                                );
                            }
                            Ok(None) => break,
                            Err(error) => step = Err(error),
                        }
                    }
                    step
                }
            };
            if let Err(error) = step {
                result = Err(error);
                break;
            }
        }
        if result.is_ok() {
            let frontier = stream.frontier();
            self.finalize_ready(frontier, out);
            self.stream = Some(stream);
        }
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn process_passthrough_frame(
        &mut self,
        start_offset: u64,
        frame: &[u8],
        sample_rate: u32,
        samples_per_frame: u32,
        hint: i32,
        frontier_after: u64,
        out: &mut Vec<RecordingEvent>,
    ) -> Result<(), AudioError> {
        self.finalize_ready(start_offset, out);
        if let Some(front) = self.tracks.front_mut()
            && start_offset >= front.start_offset
            && front
                .end_boundary
                .is_none_or(|end_boundary| start_offset < end_boundary)
        {
            front.append_passthrough_frame(frame, sample_rate, samples_per_frame, hint, out)?;
        }
        self.finalize_ready(frontier_after, out);
        Ok(())
    }

    fn process_ogg_packet(
        &mut self,
        packet: &OggAudioPacket,
        measure: OggPacketMeasure,
        headers: &Arc<OggHeaders>,
        frontier_after: u64,
        out: &mut Vec<RecordingEvent>,
    ) -> Result<(), AudioError> {
        let flush_ms = self.config.ogg_page_flush_ms();
        self.finalize_ready(packet.start_offset, out);
        if let Some(front) = self.tracks.front_mut()
            && packet.start_offset >= front.start_offset
            && front
                .end_boundary
                .is_none_or(|end_boundary| packet.start_offset < end_boundary)
        {
            front.append_ogg_packet(packet, measure, headers, flush_ms, out)?;
        }
        self.finalize_ready(frontier_after, out);
        Ok(())
    }
}

fn adts_bitrate_hint(frame_len: usize, sample_rate: u32, samples: u32) -> i32 {
    let samples = u64::from(samples.max(1));
    let bits = (frame_len as u64)
        .saturating_mul(8)
        .saturating_mul(u64::from(sample_rate));
    let rounded = (bits + samples / 2) / samples;
    i32::try_from(rounded).unwrap_or(i32::MAX).max(1)
}
