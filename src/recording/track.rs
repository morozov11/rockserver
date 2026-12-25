//! Per-track audio accumulators and finalization for the TrackRecorder state machine.

use std::sync::Arc;

use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use uuid::Uuid;

use super::audio::{
    AudioError, DetectedFormat, OPUS_SAMPLE_RATE, OggAudioPacket, OggCodec, OggHeaders,
    OggTrackWriter,
};
use super::domain::{OutputFormat, SourceCodec, StorageMode};
use super::recorder::{
    DiscardReason, MAX_CHUNK_BYTES, RecordingEvent, RecordingFinish, RecordingStart,
    audio_error_reason,
};
use super::validation::OGG_TRANSCODE_BITRATE_BPS;

/// Codec-specific measurement extracted from one Ogg audio packet before routing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum OggPacketMeasure {
    /// Vorbis packet blocksize derived from its mode.
    VorbisBlock(u32),
    /// Opus packet duration in 48 kHz samples.
    OpusSamples(u32),
}

enum TrackBody {
    Passthrough {
        sample_rate: Option<u32>,
        samples: u64,
        byte_size: u64,
        hasher: Sha256,
        chunk_buffer: Vec<u8>,
    },
    Ogg {
        headers: Option<Arc<OggHeaders>>,
        writer: Option<OggTrackWriter>,
        samples: u64,
        rate: Option<u32>,
        prev_block: Option<u32>,
    },
}

pub(super) struct TrackSlot {
    pub(super) id: Uuid,
    pub(super) raw_title: String,
    pub(super) started_at: OffsetDateTime,
    pub(super) ended_at: Option<OffsetDateTime>,
    pub(super) start_offset: u64,
    pub(super) end_boundary: Option<u64>,
    pub(super) storage_mode: StorageMode,
    pub(super) source_codec: SourceCodec,
    pub(super) output_format: OutputFormat,
    pub(super) relative_path: String,
    pub(super) started: bool,
    body: TrackBody,
}

impl TrackSlot {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        id: Uuid,
        raw_title: String,
        started_at: OffsetDateTime,
        start_offset: u64,
        format: DetectedFormat,
        relative_path: String,
    ) -> Self {
        let (storage_mode, source_codec, output_format, body) = match format {
            DetectedFormat::Mp3 => (
                StorageMode::Passthrough,
                SourceCodec::Mp3,
                OutputFormat::Mp3,
                passthrough_body(),
            ),
            DetectedFormat::Aac => (
                StorageMode::Passthrough,
                SourceCodec::Aac,
                OutputFormat::Aac,
                passthrough_body(),
            ),
            DetectedFormat::OggVorbis => (
                StorageMode::OggTranscode,
                SourceCodec::Vorbis,
                OutputFormat::Mp3,
                ogg_body(),
            ),
            DetectedFormat::OggOpus => (
                StorageMode::OggTranscode,
                SourceCodec::Opus,
                OutputFormat::Mp3,
                ogg_body(),
            ),
        };
        Self {
            id,
            raw_title,
            started_at,
            ended_at: None,
            start_offset,
            end_boundary: None,
            storage_mode,
            source_codec,
            output_format,
            relative_path,
            started: false,
            body,
        }
    }

    fn emit_start(&mut self, out: &mut Vec<RecordingEvent>, bitrate_bps: i32) {
        self.started = true;
        out.push(RecordingEvent::Start(RecordingStart {
            recording_id: self.id,
            raw_title: self.raw_title.clone(),
            storage_mode: self.storage_mode,
            source_codec: self.source_codec,
            output_format: self.output_format,
            bitrate_bps,
            relative_path: self.relative_path.clone(),
            started_at: self.started_at,
        }));
    }

    pub(super) fn append_passthrough_frame(
        &mut self,
        frame: &[u8],
        sample_rate: u32,
        samples_per_frame: u32,
        initial_bitrate_bps: i32,
        out: &mut Vec<RecordingEvent>,
    ) -> Result<(), AudioError> {
        match &self.body {
            TrackBody::Passthrough {
                sample_rate: known, ..
            } => {
                if known.is_some_and(|rate| rate != sample_rate) {
                    return Err(AudioError::InvalidStream);
                }
            }
            TrackBody::Ogg { .. } => return Err(AudioError::InvalidStream),
        }
        if !self.started {
            self.emit_start(out, initial_bitrate_bps.max(1));
        }
        let id = self.id;
        let TrackBody::Passthrough {
            sample_rate: known,
            samples,
            byte_size,
            hasher,
            chunk_buffer,
        } = &mut self.body
        else {
            return Err(AudioError::InvalidStream);
        };
        *known = Some(sample_rate);
        *samples = samples
            .checked_add(u64::from(samples_per_frame))
            .ok_or(AudioError::BufferOverflow)?;
        *byte_size = byte_size
            .checked_add(frame.len() as u64)
            .ok_or(AudioError::BufferOverflow)?;
        hasher.update(frame);
        chunk_buffer.extend_from_slice(frame);
        while chunk_buffer.len() >= MAX_CHUNK_BYTES {
            let chunk: Vec<u8> = chunk_buffer.drain(..MAX_CHUNK_BYTES).collect();
            out.push(RecordingEvent::Chunk {
                recording_id: id,
                bytes: chunk,
            });
        }
        Ok(())
    }

    pub(super) fn append_ogg_packet(
        &mut self,
        packet: &OggAudioPacket,
        measure: OggPacketMeasure,
        headers: &Arc<OggHeaders>,
        flush_ms: u32,
        out: &mut Vec<RecordingEvent>,
    ) -> Result<(), AudioError> {
        let samples = match (&headers.codec, measure) {
            (OggCodec::Vorbis(_), OggPacketMeasure::VorbisBlock(block)) => {
                let TrackBody::Ogg { prev_block, .. } = &mut self.body else {
                    return Err(AudioError::InvalidStream);
                };
                let samples = match *prev_block {
                    Some(previous) => ((u64::from(previous) + u64::from(block)) / 4) as u32,
                    None => 0,
                };
                *prev_block = Some(block);
                samples
            }
            (OggCodec::Opus(_), OggPacketMeasure::OpusSamples(samples)) => samples,
            _ => return Err(AudioError::InvalidStream),
        };
        if !self.started {
            self.emit_start(out, OGG_TRANSCODE_BITRATE_BPS);
            emit_bytes_as_chunks(&self.id, &headers.header_bytes, out);
        }
        let id = self.id;
        let TrackBody::Ogg {
            headers: stored,
            writer,
            samples: total_samples,
            rate,
            ..
        } = &mut self.body
        else {
            return Err(AudioError::InvalidStream);
        };
        if stored.is_none() {
            *stored = Some(headers.clone());
            *rate = Some(match &headers.codec {
                OggCodec::Vorbis(info) => info.sample_rate,
                OggCodec::Opus(_) => OPUS_SAMPLE_RATE,
            });
            *writer = Some(OggTrackWriter::new(headers, flush_ms));
        }
        let writer = writer.as_mut().ok_or(AudioError::InvalidStream)?;
        *total_samples = total_samples
            .checked_add(u64::from(samples))
            .ok_or(AudioError::BufferOverflow)?;
        let mut emitted = Vec::new();
        writer.add_packet(&packet.data, samples, &mut emitted)?;
        emit_bytes_as_chunks(&id, &emitted, out);
        Ok(())
    }

    pub(super) fn finish(self, min_duration_ms: i32, out: &mut Vec<RecordingEvent>) {
        let id = self.id;
        let started_at = self.started_at;
        let ended_at = self.ended_at.unwrap_or(started_at);
        if !self.started {
            out.push(RecordingEvent::Discard {
                recording_id: None,
                reason: DiscardReason::TooShort,
            });
            return;
        }
        match self.body {
            TrackBody::Passthrough {
                sample_rate,
                samples,
                byte_size,
                hasher,
                chunk_buffer,
            } => {
                let duration = duration_ms(samples, sample_rate.unwrap_or(0));
                if duration <= 0 || duration < min_duration_ms {
                    out.push(RecordingEvent::Discard {
                        recording_id: Some(id),
                        reason: DiscardReason::TooShort,
                    });
                    return;
                }
                if !chunk_buffer.is_empty() {
                    emit_bytes_as_chunks(&id, &chunk_buffer, out);
                }
                let mut sha256 = [0u8; 32];
                sha256.copy_from_slice(&hasher.finalize());
                let bitrate_bps = average_bitrate(byte_size, duration);
                out.push(RecordingEvent::Finish(RecordingFinish {
                    recording_id: id,
                    source_duration_ms: duration,
                    duration_ms: Some(duration),
                    bitrate_bps,
                    expected_byte_size: Some(i64::try_from(byte_size).unwrap_or(i64::MAX)),
                    expected_sha256: Some(sha256),
                    started_at,
                    ended_at,
                }));
            }
            TrackBody::Ogg {
                mut writer,
                samples,
                rate,
                ..
            } => {
                let duration = duration_ms(samples, rate.unwrap_or(0));
                if duration <= 0 || duration < min_duration_ms {
                    out.push(RecordingEvent::Discard {
                        recording_id: Some(id),
                        reason: DiscardReason::TooShort,
                    });
                    return;
                }
                let Some(writer) = writer.as_mut() else {
                    out.push(RecordingEvent::Discard {
                        recording_id: Some(id),
                        reason: DiscardReason::InvalidStream,
                    });
                    return;
                };
                let mut tail = Vec::new();
                if let Err(error) = writer.finish(&mut tail) {
                    out.push(RecordingEvent::Discard {
                        recording_id: Some(id),
                        reason: audio_error_reason(error),
                    });
                    return;
                }
                emit_bytes_as_chunks(&id, &tail, out);
                out.push(RecordingEvent::Finish(RecordingFinish {
                    recording_id: id,
                    source_duration_ms: duration,
                    duration_ms: None,
                    bitrate_bps: OGG_TRANSCODE_BITRATE_BPS,
                    expected_byte_size: None,
                    expected_sha256: None,
                    started_at,
                    ended_at,
                }));
            }
        }
    }

    pub(super) fn discard(self, reason: DiscardReason, out: &mut Vec<RecordingEvent>) {
        out.push(RecordingEvent::Discard {
            recording_id: self.started.then_some(self.id),
            reason,
        });
    }
}

fn passthrough_body() -> TrackBody {
    TrackBody::Passthrough {
        sample_rate: None,
        samples: 0,
        byte_size: 0,
        hasher: Sha256::new(),
        chunk_buffer: Vec::new(),
    }
}

fn ogg_body() -> TrackBody {
    TrackBody::Ogg {
        headers: None,
        writer: None,
        samples: 0,
        rate: None,
        prev_block: None,
    }
}

fn duration_ms(samples: u64, sample_rate: u32) -> i32 {
    if sample_rate == 0 {
        return 0;
    }
    let millis = u128::from(samples) * 1000 / u128::from(sample_rate);
    i32::try_from(millis).unwrap_or(i32::MAX)
}

fn average_bitrate(byte_size: u64, duration_ms: i32) -> i32 {
    if duration_ms <= 0 {
        return 1;
    }
    let duration = u128::try_from(duration_ms).unwrap_or(1);
    let bits = u128::from(byte_size) * 8 * 1000;
    let rounded = (bits + duration / 2) / duration;
    i32::try_from(rounded).unwrap_or(i32::MAX).max(1)
}

fn emit_bytes_as_chunks(id: &Uuid, bytes: &[u8], out: &mut Vec<RecordingEvent>) {
    for chunk in bytes.chunks(MAX_CHUNK_BYTES) {
        if !chunk.is_empty() {
            out.push(RecordingEvent::Chunk {
                recording_id: *id,
                bytes: chunk.to_vec(),
            });
        }
    }
}
