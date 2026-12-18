//! Bounded text, unit, numeric and timestamp normalization helpers.
//!
//! All output helpers here are deterministic for a fixed input and never emit
//! control characters, non-finite numbers, or unbounded strings.

use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::dashboard::model::{MAX_UNIT_CHARS, SectionStatus};

/// Validates and trims an RFC 3339 timestamp within the requested character bound.
pub(super) fn valid_timestamp(value: &str, max_chars: usize) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.chars().count() > max_chars
        || trimmed.chars().any(char::is_control)
    {
        return None;
    }
    OffsetDateTime::parse(trimmed, &Rfc3339)
        .ok()
        .map(|_| trimmed.to_owned())
}

/// Collapses whitespace, removes control characters and bounds text by Unicode scalar count.
pub(super) fn bounded_text(value: &str, max_chars: usize, fallback: &str) -> String {
    let cleaned = value
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect::<String>();
    let normalized = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let base = if normalized.is_empty() {
        fallback
    } else {
        normalized.as_str()
    };
    base.chars()
        .take(max_chars)
        .collect::<String>()
        .trim_end()
        .to_owned()
}

/// Returns bounded text only when it is non-empty after normalization.
pub(super) fn optional_nonempty(value: &Option<String>, max_chars: usize) -> Option<String> {
    let text = value.as_deref()?;
    let bounded = bounded_text(text, max_chars, "");
    (!bounded.is_empty()).then_some(bounded)
}

/// Applies [`optional_nonempty`] to an optional borrowed string.
pub(super) fn optional_text(value: Option<&str>, max_chars: usize) -> Option<String> {
    value.and_then(|text| optional_nonempty(&Some(text.to_owned()), max_chars))
}

/// Validates a unit symbol against the hard length and control-character bounds.
pub(super) fn bounded_unit(unit: Option<&str>) -> Option<String> {
    let text = unit?.trim();
    if text.is_empty()
        || text.chars().count() > MAX_UNIT_CHARS
        || text.chars().any(char::is_control)
    {
        return None;
    }
    Some(text.to_owned())
}

/// Accepts only a bounded unit from the explicit allowlist.
pub(super) fn supported_unit(unit: Option<&str>, allowed: &[&str]) -> Option<String> {
    let unit = bounded_unit(unit)?;
    allowed.contains(&unit.as_str()).then_some(unit)
}

/// Keeps finite numbers rounded to at most two decimal places, normalizing negative zero.
pub(super) fn round_value(value: Option<f64>) -> Option<f64> {
    let value = value.filter(|number| number.is_finite())?;
    let rounded = (value * 100.0).round();
    let output = if rounded.is_finite() {
        rounded / 100.0
    } else {
        value
    };
    Some(if output == 0.0 { 0.0 } else { output })
}

/// Keeps only finite non-negative numbers.
pub(super) fn finite_non_negative(value: Option<f64>) -> Option<f64> {
    value.filter(|number| number.is_finite() && *number >= 0.0)
}

/// Keeps only finite numbers inside an inclusive range.
pub(super) fn finite_in_range(value: Option<f64>, min: f64, max: f64) -> Option<f64> {
    value.filter(|number| number.is_finite() && (min..=max).contains(number))
}

/// Maps a stored server freshness string onto the bounded contract enum.
pub(super) fn section_status(status: &str) -> SectionStatus {
    match status {
        "fresh" => SectionStatus::Fresh,
        "stale" => SectionStatus::Stale,
        _ => SectionStatus::Unavailable,
    }
}
