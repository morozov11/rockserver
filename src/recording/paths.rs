//! Safe relative media path generation for finalized track recordings.

use time::{OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};
use uuid::Uuid;

use super::domain::{OutputFormat, RecordingError};
use super::validation::{MAX_RELATIVE_PATH_CHARS, validate_relative_path};

const MAX_STATION_SLUG_CHARS: usize = 48;
const MAX_TITLE_SLUG_CHARS: usize = 48;

/// Returns whether an instant can be safely normalized to UTC and represented in paths.
pub(crate) fn timestamp_is_valid(instant: OffsetDateTime) -> bool {
    instant
        .checked_to_offset(UtcOffset::UTC)
        .is_some_and(|utc| utc.format(&Rfc3339).is_ok())
}

/// Builds a bounded safe relative path ending in the declared output extension.
///
/// The path uses an ASCII slug of the station id, UTC start timestamp, ASCII slug of the raw
/// title (falling back to `track`), and the full 32-hex-digit recording UUID for uniqueness.
/// It never contains path traversal segments, backslashes, colons, or control characters and
/// passes [`validate_relative_path`]. Returns a validation error when `started_at` cannot be
/// safely converted to UTC/represented in RFC 3339 (for example extreme dates with offsets).
pub fn build_recording_relative_path(
    station_id: &str,
    raw_title: &str,
    recording_id: Uuid,
    started_at: OffsetDateTime,
    output_format: OutputFormat,
) -> Result<String, RecordingError> {
    let utc = started_at
        .checked_to_offset(UtcOffset::UTC)
        .filter(|utc| utc.format(&Rfc3339).is_ok())
        .ok_or(RecordingError::Validation("started_at"))?;
    let station = slug_or(station_id, "station", MAX_STATION_SLUG_CHARS);
    let title = slug_or(raw_title, "track", MAX_TITLE_SLUG_CHARS);
    let timestamp = format_timestamp(utc);
    let id = recording_id.simple().to_string();
    let candidate = format!(
        "recordings/{station}/{timestamp}-{title}-{id}{}",
        output_format.extension()
    );
    if candidate.chars().count() <= MAX_RELATIVE_PATH_CHARS
        && validate_relative_path(&candidate, output_format).is_ok()
    {
        return Ok(candidate);
    }
    let fallback = format!("recordings/{id}{}", output_format.extension());
    if validate_relative_path(&fallback, output_format).is_ok() {
        Ok(fallback)
    } else {
        Err(RecordingError::Validation("relative_path"))
    }
}

fn slug_or(input: &str, fallback: &str, max_chars: usize) -> String {
    let mut slug = String::new();
    let mut saw_separator = false;
    for character in input.chars() {
        if character.is_ascii_alphanumeric() {
            if saw_separator
                && !slug.is_empty()
                && slug.len().saturating_add(2) <= max_chars
                && slug.len() < max_chars
            {
                slug.push('-');
            }
            saw_separator = false;
            if slug.len() >= max_chars {
                break;
            }
            slug.push(character.to_ascii_lowercase());
        } else {
            saw_separator = true;
        }
    }
    if slug.is_empty() {
        fallback.to_owned()
    } else {
        slug
    }
}

fn format_timestamp(utc: OffsetDateTime) -> String {
    let year = utc.year().rem_euclid(10_000);
    format!(
        "{year:04}{:02}{:02}-{:02}{:02}{:02}",
        u8::from(utc.month()),
        utc.day(),
        utc.hour(),
        utc.minute(),
        utc.second()
    )
}
