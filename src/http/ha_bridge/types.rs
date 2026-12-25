//! Public transport types for server-to-bridge track recordings.

use std::time::Duration;

use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

use crate::recording::{
    OGG_TRANSCODE_BITRATE_BPS, OutputFormat, RecordingStart, SourceCodec, StorageMode,
    validate_relative_path,
};

/// Timeouts used by the recording bridge transport.
#[derive(Clone, Copy, Debug)]
pub struct RecordingBridgeTimeouts {
    /// Maximum wait for `recording.ready` after sending `recording.finish`.
    pub ready: Duration,
    /// Maximum wait for `recording.committed` after sending `recording.commit`.
    pub commit: Duration,
    /// Bound on reading the owner's `record_tracks` setting during v2 welcome.
    pub settings_read: Duration,
    /// Bound on one outbound WebSocket frame write to a slow bridge peer.
    pub outbound_send: Duration,
}

impl Default for RecordingBridgeTimeouts {
    fn default() -> Self {
        Self {
            ready: Duration::from_secs(10),
            commit: Duration::from_secs(10),
            settings_read: Duration::from_secs(2),
            outbound_send: Duration::from_secs(10),
        }
    }
}

/// Metadata needed to start one track recording on an active bridge.
///
/// The bridge never receives the raw ICY title; only the pre-validated safe relative path
/// and bounded codec/format metadata are serialized.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecordingStartSpec {
    /// Server-generated recording identifier.
    pub recording_id: Uuid,
    /// Safe relative media path ending in `.mp3` or `.aac`.
    pub relative_path: String,
    /// Storage strategy: passthrough frames or Ogg transcode on the bridge.
    pub storage_mode: StorageMode,
    /// Source stream codec.
    pub source_codec: SourceCodec,
    /// Finalized output container format.
    pub output_format: OutputFormat,
    /// Source bitrate for passthrough or 192000 for `ogg_transcode`.
    pub bitrate_bps: i32,
    /// Instant the recorded composition started.
    pub started_at: OffsetDateTime,
}

impl From<&RecordingStart> for RecordingStartSpec {
    fn from(start: &RecordingStart) -> Self {
        Self {
            recording_id: start.recording_id,
            relative_path: start.relative_path.clone(),
            storage_mode: start.storage_mode,
            source_codec: start.source_codec,
            output_format: start.output_format,
            bitrate_bps: start.bitrate_bps,
            started_at: start.started_at,
        }
    }
}

impl RecordingStartSpec {
    /// Validates fields and returns the RFC 3339 start timestamp for the wire frame.
    pub(super) fn validate(&self) -> Result<String, RecordingBridgeError> {
        validate_relative_path(&self.relative_path, self.output_format)
            .map_err(|_| RecordingBridgeError::InvalidRequest)?;
        let format_compatible = match (self.storage_mode, self.source_codec, self.output_format) {
            (StorageMode::Passthrough, SourceCodec::Mp3, OutputFormat::Mp3)
            | (StorageMode::Passthrough, SourceCodec::Aac, OutputFormat::Aac) => {
                self.bitrate_bps > 0
            }
            (
                StorageMode::OggTranscode,
                SourceCodec::Vorbis | SourceCodec::Opus,
                OutputFormat::Mp3,
            ) => self.bitrate_bps == OGG_TRANSCODE_BITRATE_BPS,
            _ => false,
        };
        if !format_compatible {
            return Err(RecordingBridgeError::InvalidRequest);
        }
        self.started_at
            .format(&Rfc3339)
            .map_err(|_| RecordingBridgeError::InvalidRequest)
    }
}

/// Validated `recording.ready` report received from a bridge.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RecordingReady {
    /// Final file size in bytes.
    pub byte_size: i64,
    /// Final file SHA-256 digest.
    pub sha256: [u8; 32],
    /// Final file duration in milliseconds.
    pub duration_ms: i32,
}

/// Bounded failure reason returned by recording bridge transport operations.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RecordingBridgeError {
    /// No active v2 bridge is connected for the owner.
    BridgeOffline,
    /// The owner's recording setting or active integration no longer permits recording.
    RecordingDisabled,
    /// The active bridge did not advertise the capability required by the recording mode.
    CapabilityMissing,
    /// The bridge already has the maximum number of concurrent recordings.
    TooManyRecordings,
    /// The recording identifier is already active on this bridge.
    DuplicateRecording,
    /// Local start/finish/discard arguments failed validation.
    InvalidRequest,
    /// A chunk was empty, oversized, or out of sequence for its current stage.
    InvalidChunk,
    /// The bounded outbound bridge queue is full; the recording was aborted.
    QueueFull,
    /// The bridge connection ended, was replaced, or became stale.
    Disconnected,
    /// The bridge did not answer `ready`/`committed` within the configured timeout.
    Timeout,
    /// The bridge sent an unexpected event for the recording's lifecycle stage.
    ProtocolError,
    /// The operation is invalid for the recording's current lifecycle stage.
    InvalidState,
    /// The bridge's `recording.ready` report did not match validated expectations.
    BadReady,
    /// The bridge reported a bounded `recording.error` code.
    RemoteError {
        /// Bounded sanitized code token (lowercase ASCII letters, digits, `_`, `-`).
        code: String,
    },
}

impl RecordingBridgeError {
    /// Returns a stable bounded snake_case reason suitable for logs and discard frames.
    pub fn reason(&self) -> &'static str {
        match self {
            Self::BridgeOffline => "bridge_offline",
            Self::RecordingDisabled => "recording_disabled",
            Self::CapabilityMissing => "capability_missing",
            Self::TooManyRecordings => "too_many_recordings",
            Self::DuplicateRecording => "duplicate_recording",
            Self::InvalidRequest => "invalid_request",
            Self::InvalidChunk => "invalid_chunk",
            Self::QueueFull => "queue_full",
            Self::Disconnected => "disconnected",
            Self::Timeout => "timeout",
            Self::ProtocolError => "protocol_error",
            Self::InvalidState => "invalid_state",
            Self::BadReady => "bad_ready",
            Self::RemoteError { .. } => "remote_error",
        }
    }

    /// Returns the validated bounded remote error code, when this is a remote failure.
    pub fn remote_code(&self) -> Option<&str> {
        match self {
            Self::RemoteError { code } => Some(code),
            _ => None,
        }
    }
}

impl std::fmt::Display for RecordingBridgeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::RemoteError { code } => write!(formatter, "remote_error: {code}"),
            other => formatter.write_str(other.reason()),
        }
    }
}

impl std::error::Error for RecordingBridgeError {}

/// Internal event routed from the bridge connection to one pending recording handle.
pub(super) enum RecordingEvent {
    Ready(RecordingReady),
    Committed,
    Error(String),
}
