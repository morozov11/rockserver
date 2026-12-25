//! Public event, discard-reason, identifier, and configuration types for `TrackRecorder`.

use time::OffsetDateTime;
use uuid::Uuid;

use super::super::audio::{
    AudioError, DEFAULT_OGG_PAGE_FLUSH_MS, MAX_OGG_PAGE_FLUSH_MS, MIN_OGG_PAGE_FLUSH_MS,
};
use super::super::domain::{OutputFormat, SourceCodec, StorageMode};
use super::super::validation::MIN_RECORDING_DURATION_MS;

/// Bounded reason describing why a composition or session recording was discarded.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum DiscardReason {
    /// Track duration was below the configured minimum (default 20 s).
    TooShort,
    /// Metadata title became stale while the track was active.
    TitleStale,
    /// Session ended (disconnect, lifetime limit, or explicit finish) with an active track.
    SessionEnded,
    /// Recording was aborted by an external transport/bridge failure.
    Interrupted,
    /// A title change supplied an empty, overlong, or control-character title.
    InvalidTitle,
    /// A title event timestamp could not be safely normalized/represented.
    InvalidTimestamp,
    /// The stream is HLS or an unsupported/unknown container.
    UnsupportedFormat,
    /// The stream violated codec/container structure (sync, CRC, continuity, truncation).
    InvalidStream,
    /// Ogg Vorbis/Opus was detected but the bridge lacks `ogg_transcode`.
    TranscoderUnavailable,
    /// Ogg headers were absent when the session started (tap joined mid-stream).
    OggHeadersMissing,
    /// Opus packet frame-count code 2 or 3 was encountered.
    UnsupportedOpusPacket,
    /// A bounded parser/header/track buffer or event limit was exceeded.
    BufferOverflow,
}

impl DiscardReason {
    /// Returns the bounded snake_case label used by metrics and bridge discard frames.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TooShort => "too_short",
            Self::TitleStale => "title_stale",
            Self::SessionEnded => "session_ended",
            Self::Interrupted => "interrupted",
            Self::InvalidTitle => "invalid_title",
            Self::InvalidTimestamp => "invalid_timestamp",
            Self::UnsupportedFormat => "unsupported_format",
            Self::InvalidStream => "invalid_stream",
            Self::TranscoderUnavailable => "transcoder_unavailable",
            Self::OggHeadersMissing => "ogg_headers_missing",
            Self::UnsupportedOpusPacket => "unsupported_opus_packet",
            Self::BufferOverflow => "buffer_overflow",
        }
    }
}

/// Start metadata emitted once before the first chunk of a composition.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecordingStart {
    /// Server-generated recording identifier.
    pub recording_id: Uuid,
    /// Raw valid ICY `StreamTitle` of the composition (never logged).
    pub raw_title: String,
    /// Persistence strategy for this track.
    pub storage_mode: StorageMode,
    /// Source stream codec.
    pub source_codec: SourceCodec,
    /// Finalized output container format.
    pub output_format: OutputFormat,
    /// Initial/source bitrate in bits per second (192000 for `ogg_transcode`).
    pub bitrate_bps: i32,
    /// Safe relative media path ending in `.mp3` or `.aac`.
    pub relative_path: String,
    /// Timestamp when the composition started (title transition time).
    pub started_at: OffsetDateTime,
}

/// Finalized composition metadata emitted after all chunks and before commit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecordingFinish {
    /// Recording identifier matching the preceding `Start` and `Chunk` events.
    pub recording_id: Uuid,
    /// Source duration in milliseconds derived from frames/packets (always present).
    pub source_duration_ms: i32,
    /// Expected file duration for passthrough (`Some(source_duration_ms)`); `None` for
    /// `ogg_transcode` (Step 4 must not serialize this field separately for transcode).
    pub duration_ms: Option<i32>,
    /// Final bitrate in bits per second (source average or 192000 for transcode).
    pub bitrate_bps: i32,
    /// Exact final byte size for passthrough; `None` for `ogg_transcode`.
    pub expected_byte_size: Option<i64>,
    /// Exact SHA-256 digest for passthrough; `None` for `ogg_transcode`.
    pub expected_sha256: Option<[u8; 32]>,
    /// Timestamp when the composition started.
    pub started_at: OffsetDateTime,
    /// Timestamp when the next title transition closed the composition.
    pub ended_at: OffsetDateTime,
}

/// Ordered output event of the track-recording state machine.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RecordingEvent {
    /// A new composition started; all following matching-id chunks precede `Finish`/`Discard`.
    Start(RecordingStart),
    /// Bounded bytes (`<= MAX_CHUNK_BYTES`) of the final stream for the recording.
    Chunk {
        /// Owning recording identifier.
        recording_id: Uuid,
        /// Streamed bytes in order.
        bytes: Vec<u8>,
    },
    /// The composition reached a normal boundary and is complete; commit may proceed.
    Finish(RecordingFinish),
    /// The composition (or stream) was discarded.
    Discard {
        /// Matching `Start` identifier only when `Start` was already emitted for this
        /// composition; `None` for never-started/zero-frame slots and session-level skips.
        recording_id: Option<Uuid>,
        /// Bounded discard reason.
        reason: DiscardReason,
    },
}

/// Source of recording identifiers, injectable for deterministic tests.
pub trait RecordingIdGenerator: Send {
    /// Returns the identifier for the next composition slot.
    fn next_recording_id(&mut self) -> Uuid;
}

/// Default production identifier generator using random UUID v4 values.
#[derive(Clone, Copy, Debug, Default)]
pub struct UuidRecordingIdGenerator;

impl RecordingIdGenerator for UuidRecordingIdGenerator {
    fn next_recording_id(&mut self) -> Uuid {
        Uuid::new_v4()
    }
}

/// Configuration for [`super::TrackRecorder`].
pub struct RecorderConfig {
    station_id: String,
    ogg_transcode: bool,
    ogg_page_flush_ms: u32,
    min_duration_ms: i32,
    id_generator: Box<dyn RecordingIdGenerator>,
}

impl RecorderConfig {
    /// Creates a configuration for one relay session with default limits and UUID v4 ids.
    pub fn new(station_id: impl Into<String>, ogg_transcode: bool) -> Self {
        Self {
            station_id: station_id.into(),
            ogg_transcode,
            ogg_page_flush_ms: DEFAULT_OGG_PAGE_FLUSH_MS,
            min_duration_ms: MIN_RECORDING_DURATION_MS,
            id_generator: Box::new(UuidRecordingIdGenerator),
        }
    }

    /// Replaces the deterministic id source (used by unit tests).
    pub fn with_id_generator(mut self, generator: impl RecordingIdGenerator + 'static) -> Self {
        self.id_generator = Box::new(generator);
        self
    }

    /// Sets the Ogg audio-page flush interval, clamped to the supported range.
    pub fn with_ogg_page_flush_ms(mut self, flush_ms: u32) -> Self {
        self.ogg_page_flush_ms = flush_ms.clamp(MIN_OGG_PAGE_FLUSH_MS, MAX_OGG_PAGE_FLUSH_MS);
        self
    }

    /// Overrides the minimum source duration threshold (defaults to 20 seconds).
    pub fn with_min_duration_ms(mut self, min_duration_ms: i32) -> Self {
        self.min_duration_ms = min_duration_ms.max(1);
        self
    }

    pub(super) fn station_id(&self) -> &str {
        &self.station_id
    }

    pub(super) fn ogg_transcode(&self) -> bool {
        self.ogg_transcode
    }

    pub(super) fn ogg_page_flush_ms(&self) -> u32 {
        self.ogg_page_flush_ms
    }

    pub(super) fn min_duration_ms(&self) -> i32 {
        self.min_duration_ms
    }

    pub(super) fn next_recording_id(&mut self) -> Uuid {
        self.id_generator.next_recording_id()
    }
}

pub(crate) fn audio_error_reason(error: AudioError) -> DiscardReason {
    match error {
        AudioError::InvalidStream => DiscardReason::InvalidStream,
        AudioError::UnsupportedFormat => DiscardReason::UnsupportedFormat,
        AudioError::OggHeadersMissing => DiscardReason::OggHeadersMissing,
        AudioError::UnsupportedOpusPacket => DiscardReason::UnsupportedOpusPacket,
        AudioError::BufferOverflow => DiscardReason::BufferOverflow,
    }
}
