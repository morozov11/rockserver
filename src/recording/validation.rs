//! Domain limits and field validators for track recordings.

use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use super::domain::{OutputFormat, RecordingError};

/// Maximum opaque station identifier length accepted by track recordings.
pub const MAX_STATION_ID_LEN: usize = 256;
/// Maximum raw ICY `StreamTitle` length in Unicode scalar values.
pub const MAX_RAW_TITLE_CHARS: usize = 512;
/// Maximum optional artist or title length in Unicode scalar values.
pub const MAX_TRACK_TEXT_CHARS: usize = 512;
/// Maximum relative media path length in Unicode scalar values.
pub const MAX_RELATIVE_PATH_CHARS: usize = 512;
/// Required SHA-256 digest length in bytes.
pub const SHA256_LEN: usize = 32;
/// Fixed output bitrate of the Home Assistant OGG/Opus to MP3 transcode.
pub const OGG_TRANSCODE_BITRATE_BPS: i32 = 192_000;
/// Minimum source duration for a track worth keeping; enforced by the recording state machine.
pub const MIN_RECORDING_DURATION_MS: i32 = 20_000;
/// Default page size of owner-scoped recording list reads.
pub const DEFAULT_RECORDING_PAGE_LIMIT: usize = 20;
/// Maximum page size accepted by owner-scoped recording list reads.
pub const MAX_RECORDING_PAGE_LIMIT: usize = 50;
/// Maximum offset accepted by owner-scoped recording list reads.
pub const MAX_RECORDING_PAGE_OFFSET: usize = 10_000;
/// Maximum rows a read-store query may fetch (`requested limit + 1` for `has_more`).
pub const MAX_RECORDING_READ_ROWS: usize = MAX_RECORDING_PAGE_LIMIT + 1;

/// Validates an internal read-store page window; handlers request `limit + 1` rows.
pub fn validate_recording_read_window(limit: usize, offset: usize) -> Result<(), RecordingError> {
    if limit == 0 || limit > MAX_RECORDING_READ_ROWS {
        return Err(RecordingError::Validation("limit"));
    }
    if offset > MAX_RECORDING_PAGE_OFFSET {
        return Err(RecordingError::Validation("offset"));
    }
    Ok(())
}

/// Validates an opaque station identifier for recording storage and filters.
pub fn validate_station_id(station_id: &str) -> Result<(), RecordingError> {
    (!station_id.is_empty()
        && station_id.chars().count() <= MAX_STATION_ID_LEN
        && !station_id.chars().any(char::is_control))
    .then_some(())
    .ok_or(RecordingError::Validation("station_id"))
}

/// Validates that an instant is representable by the RFC 3339 persistence format.
pub(super) fn validate_timestamp(
    field: &'static str,
    instant: OffsetDateTime,
) -> Result<(), RecordingError> {
    instant
        .format(&Rfc3339)
        .map(|_| ())
        .map_err(|_| RecordingError::Validation(field))
}

/// Validates one raw ICY title for non-emptiness, the 512-character cap, and no control characters.
pub fn validate_raw_title(raw_title: &str) -> Result<(), RecordingError> {
    (!raw_title.is_empty()
        && raw_title.chars().count() <= MAX_RAW_TITLE_CHARS
        && !raw_title.chars().any(char::is_control))
    .then_some(())
    .ok_or(RecordingError::Validation("raw_title"))
}

/// Validates an optional artist or title for non-empty bounded single-line metadata.
pub(super) fn validate_optional_track_text(
    field: &'static str,
    value: Option<&str>,
) -> Result<(), RecordingError> {
    match value {
        None => Ok(()),
        Some(text)
            if !text.is_empty()
                && text.chars().count() <= MAX_TRACK_TEXT_CHARS
                && !text.chars().any(char::is_control) =>
        {
            Ok(())
        }
        Some(_) => Err(RecordingError::Validation(field)),
    }
}

/// Validates a safe relative media path and its extension for the declared output format.
pub fn validate_relative_path(
    relative_path: &str,
    output_format: OutputFormat,
) -> Result<(), RecordingError> {
    if relative_path.is_empty()
        || relative_path.chars().count() > MAX_RELATIVE_PATH_CHARS
        || relative_path.chars().any(char::is_control)
        || relative_path.starts_with('/')
        || relative_path.contains('\\')
        || relative_path.contains(':')
        || relative_path
            .split('/')
            .any(|segment| segment.is_empty() || segment == "." || segment == "..")
        || !relative_path.ends_with(output_format.extension())
    {
        return Err(RecordingError::Validation("relative_path"));
    }
    Ok(())
}
