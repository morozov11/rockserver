//! Domain models and storage contract for track recordings.
//!
//! Limits and field validators live in [`super::validation`].

use async_trait::async_trait;
use time::OffsetDateTime;
use uuid::Uuid;

use super::validation::{
    OGG_TRANSCODE_BITRATE_BPS, SHA256_LEN, validate_optional_track_text, validate_raw_title,
    validate_relative_path, validate_station_id, validate_timestamp,
};

/// Persistence strategy for one finalized recording file.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StorageMode {
    /// Original MP3 or AAC-ADTS frames are stored unchanged.
    Passthrough,
    /// Source OGG Vorbis or Opus is transcoded to MP3 by the owner's Home Assistant bridge.
    OggTranscode,
}

impl StorageMode {
    /// Returns the canonical bounded storage label.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Passthrough => "passthrough",
            Self::OggTranscode => "ogg_transcode",
        }
    }
}

/// Audio codec of the source station stream.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceCodec {
    /// MPEG Layer III frames.
    Mp3,
    /// AAC audio data transport stream frames.
    Aac,
    /// Ogg Vorbis packets.
    Vorbis,
    /// Ogg Opus packets.
    Opus,
}

impl SourceCodec {
    /// Returns the canonical bounded source codec label.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::Aac => "aac",
            Self::Vorbis => "vorbis",
            Self::Opus => "opus",
        }
    }
}

/// Container format of the finalized file stored in Home Assistant.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutputFormat {
    /// MPEG Layer III file (`.mp3`, `audio/mpeg`).
    Mp3,
    /// Raw AAC-ADTS file (`.aac`, `audio/aac`).
    Aac,
}

impl OutputFormat {
    /// Returns the canonical bounded format label.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::Aac => "aac",
        }
    }

    /// Returns the required lowercase file extension including the leading dot.
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Mp3 => ".mp3",
            Self::Aac => ".aac",
        }
    }

    /// Returns the MIME type of the finalized file.
    pub const fn mime(self) -> &'static str {
        match self {
            Self::Mp3 => "audio/mpeg",
            Self::Aac => "audio/aac",
        }
    }
}

/// Finalized track metadata accepted by the persistence boundary for insertion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewTrackRecording {
    /// Server-generated recording identifier.
    pub id: Uuid,
    /// Owning account identifier.
    pub user_id: Uuid,
    /// Opaque station identifier from the catalog.
    pub station_id: String,
    /// Raw untrimmed ICY `StreamTitle` value (non-empty, <=512 characters, no control characters).
    pub raw_title: String,
    /// Deterministically split artist, when confidently derivable.
    pub artist: Option<String>,
    /// Deterministically split track title, when confidently derivable.
    pub title: Option<String>,
    /// Persistence strategy used for the final file.
    pub storage_mode: StorageMode,
    /// Source station codec.
    pub source_codec: SourceCodec,
    /// Finalized output container format.
    pub output_format: OutputFormat,
    /// Output bitrate in bits per second (source bitrate for passthrough, 192000 for transcode).
    pub bitrate_bps: i32,
    /// Instant the recorded track started.
    pub started_at: OffsetDateTime,
    /// Instant the recorded track ended.
    pub ended_at: OffsetDateTime,
    /// Finalized file duration in milliseconds.
    pub duration_ms: i32,
    /// Finalized file size in bytes.
    pub byte_size: i64,
    /// Finalized file SHA-256 digest bytes (exactly 32 bytes).
    pub sha256: Vec<u8>,
    /// Safe relative media path under the Home Assistant media root.
    pub relative_path: String,
}

impl NewTrackRecording {
    /// Validates every field, enum compatibility rule, timestamp, and safe relative path.
    pub fn validate(&self) -> Result<(), RecordingError> {
        validate_station_id(&self.station_id)?;
        validate_raw_title(&self.raw_title)?;
        validate_optional_track_text("artist", self.artist.as_deref())?;
        validate_optional_track_text("title", self.title.as_deref())?;
        if self.sha256.len() != SHA256_LEN {
            return Err(RecordingError::Validation("sha256"));
        }
        validate_timestamp("started_at", self.started_at)?;
        validate_timestamp("ended_at", self.ended_at)?;
        if self.ended_at < self.started_at {
            return Err(RecordingError::Validation("ended_at"));
        }
        if self.duration_ms <= 0 {
            return Err(RecordingError::Validation("duration_ms"));
        }
        if self.byte_size <= 0 {
            return Err(RecordingError::Validation("byte_size"));
        }
        if self.bitrate_bps <= 0 {
            return Err(RecordingError::Validation("bitrate_bps"));
        }
        match (self.storage_mode, self.source_codec, self.output_format) {
            (StorageMode::Passthrough, SourceCodec::Mp3, OutputFormat::Mp3)
            | (StorageMode::Passthrough, SourceCodec::Aac, OutputFormat::Aac) => {}
            (StorageMode::Passthrough, SourceCodec::Mp3 | SourceCodec::Aac, _) => {
                return Err(RecordingError::Validation("output_format"));
            }
            (StorageMode::Passthrough, _, _) => {
                return Err(RecordingError::Validation("source_codec"));
            }
            (
                StorageMode::OggTranscode,
                SourceCodec::Vorbis | SourceCodec::Opus,
                OutputFormat::Mp3,
            ) => {
                if self.bitrate_bps != OGG_TRANSCODE_BITRATE_BPS {
                    return Err(RecordingError::Validation("bitrate_bps"));
                }
            }
            (StorageMode::OggTranscode, SourceCodec::Vorbis | SourceCodec::Opus, _) => {
                return Err(RecordingError::Validation("output_format"));
            }
            (StorageMode::OggTranscode, _, _) => {
                return Err(RecordingError::Validation("source_codec"));
            }
        }
        validate_relative_path(&self.relative_path, self.output_format)
    }
}

/// Persisted finalized track recording row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackRecording {
    /// Recording identifier.
    pub id: Uuid,
    /// Owning account identifier.
    pub user_id: Uuid,
    /// Opaque station identifier from the catalog.
    pub station_id: String,
    /// Raw untrimmed ICY `StreamTitle` value (non-empty, <=512 characters, no control characters).
    pub raw_title: String,
    /// Deterministically split artist, when confidently derivable.
    pub artist: Option<String>,
    /// Deterministically split track title, when confidently derivable.
    pub title: Option<String>,
    /// Persistence strategy used for the final file.
    pub storage_mode: StorageMode,
    /// Source station codec.
    pub source_codec: SourceCodec,
    /// Finalized output container format.
    pub output_format: OutputFormat,
    /// Output bitrate in bits per second.
    pub bitrate_bps: i32,
    /// Instant the recorded track started.
    pub started_at: OffsetDateTime,
    /// Instant the recorded track ended.
    pub ended_at: OffsetDateTime,
    /// Finalized file duration in milliseconds.
    pub duration_ms: i32,
    /// Finalized file size in bytes.
    pub byte_size: i64,
    /// Finalized file SHA-256 digest bytes.
    pub sha256: Vec<u8>,
    /// Safe relative media path under the Home Assistant media root.
    pub relative_path: String,
    /// Instant the metadata row was persisted.
    pub created_at: OffsetDateTime,
}

/// Owner-scoped recording list projection with the current optional catalog station name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackRecordingListItem {
    /// Recording identifier.
    pub id: Uuid,
    /// Opaque station identifier from the catalog.
    pub station_id: String,
    /// Current catalog station name when the station row still exists.
    pub station_name: Option<String>,
    /// Raw untrimmed ICY `StreamTitle` value (non-empty, <=512 characters, no control characters).
    pub raw_title: String,
    /// Deterministically split artist, when confidently derivable.
    pub artist: Option<String>,
    /// Deterministically split track title, when confidently derivable.
    pub title: Option<String>,
    /// Persistence strategy used for the final file.
    pub storage_mode: StorageMode,
    /// Source station codec.
    pub source_codec: SourceCodec,
    /// Finalized output container format.
    pub output_format: OutputFormat,
    /// Output bitrate in bits per second.
    pub bitrate_bps: i32,
    /// Instant the recorded track started (`recorded_at` in API projections).
    pub started_at: OffsetDateTime,
    /// Finalized file duration in milliseconds.
    pub duration_ms: i32,
    /// Finalized file size in bytes.
    pub byte_size: i64,
    /// Safe relative media path under the Home Assistant media root.
    pub relative_path: String,
}

/// Outcome of inserting one finalized recording row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecordingOutcome {
    /// The new recording row was persisted.
    Inserted,
    /// The identifier already existed or the owning account is not active; nothing changed.
    Ignored,
}

/// Safe domain failure for track recordings; persistence details are never exposed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecordingError {
    /// Input failed validation; the value names the offending field.
    Validation(&'static str),
    /// The persistence backend failed without exposing raw error text.
    Database,
}

impl std::fmt::Display for RecordingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Validation(field) => write!(f, "track recording validation failed: {field}"),
            Self::Database => f.write_str("track recording persistence unavailable"),
        }
    }
}

impl std::error::Error for RecordingError {}

/// Persistence boundary for the owner track-recording setting and finalized recording metadata.
#[async_trait]
pub trait RecordingStore: Send + Sync {
    /// Returns whether the owner's active Home Assistant integration enables track recording.
    async fn record_tracks_enabled(&self, user_id: Uuid) -> Result<bool, RecordingError>;
    /// Updates the owner's active integration setting; returns `false` without changing state
    /// when no active integration exists.
    async fn set_record_tracks_enabled(
        &self,
        user_id: Uuid,
        enabled: bool,
    ) -> Result<bool, RecordingError>;
    /// Inserts one validated finalized recording idempotently by identifier.
    async fn insert_recording(
        &self,
        recording: NewTrackRecording,
    ) -> Result<RecordingOutcome, RecordingError>;
    /// Returns owner-scoped recordings ordered by `started_at DESC, id DESC`, optionally
    /// filtered to one station, capped to `limit` rows at `offset`.
    async fn list_recordings_for_user(
        &self,
        user_id: Uuid,
        station_id: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<TrackRecordingListItem>, RecordingError>;
}
