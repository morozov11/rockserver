//! Deterministic bounded normalization of Radio Browser station DTOs.

use std::collections::BTreeSet;

use serde::Deserialize;
use url::Url;
use uuid::Uuid;

use crate::catalog::{ImportedStation, ImportedStream};

/// Stable catalog ownership name for Radio Browser records.
pub const SOURCE: &str = "radio_browser";

const MAX_URL_CHARS: usize = 2_048;
const MAX_NAME_CHARS: usize = 200;
const MAX_TAGS: usize = 32;
const MAX_TAG_CHARS: usize = 64;
const MAX_CODEC_CHARS: usize = 32;
const MAX_BITRATE_KBPS: i64 = 2_000;

/// Upstream JSON station record before bounded normalization.
#[derive(Debug, Deserialize)]
pub(super) struct RadioBrowserStationDto {
    #[serde(default)]
    stationuuid: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    url_resolved: String,
    #[serde(default)]
    homepage: String,
    #[serde(default)]
    favicon: String,
    #[serde(default)]
    tags: String,
    #[serde(default)]
    countrycode: String,
    #[serde(default)]
    languagecodes: String,
    #[serde(default)]
    codec: String,
    #[serde(default)]
    bitrate: i64,
    #[serde(default)]
    lastcheckok: i64,
}

/// Reasons a malformed or unplayable upstream station record is skipped.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum SkipReason {
    Broken,
    InvalidIdentity,
    EmptyName,
    InvalidStreamUrl,
}

impl TryFrom<RadioBrowserStationDto> for ImportedStation {
    type Error = SkipReason;

    fn try_from(dto: RadioBrowserStationDto) -> Result<Self, Self::Error> {
        if dto.lastcheckok != 1 {
            return Err(SkipReason::Broken);
        }
        let source_station_id = Uuid::parse_str(dto.stationuuid.trim())
            .map_err(|_| SkipReason::InvalidIdentity)?
            .hyphenated()
            .to_string();
        let name = normalized_text(&dto.name, MAX_NAME_CHARS);
        if name.is_empty() {
            return Err(SkipReason::EmptyName);
        }
        let stream_url =
            normalized_url(&dto.url_resolved, true).ok_or(SkipReason::InvalidStreamUrl)?;

        Ok(Self {
            source: SOURCE,
            id: format!("rb-{source_station_id}"),
            source_station_id: source_station_id.clone(),
            name,
            homepage_url: normalized_url(&dto.homepage, false),
            favicon_source_url: normalized_url(&dto.favicon, false),
            tags: normalized_tags(&dto.tags),
            language: normalized_language(&dto.languagecodes),
            country_code: normalized_country_code(&dto.countrycode),
            streams: vec![ImportedStream {
                source_stream_id: source_station_id.clone(),
                stream_url,
                codec: normalized_codec(&dto.codec),
                bitrate_kbps: (1..=MAX_BITRATE_KBPS)
                    .contains(&dto.bitrate)
                    .then_some(dto.bitrate as u32),
                is_primary: true,
            }],
        })
    }
}

// Collapses whitespace and truncates to a bounded character count.
fn normalized_text(value: &str, max_chars: usize) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max_chars)
        .collect()
}

// Accepts only credential-free HTTP(S) URLs and strips fragments.
fn normalized_url(value: &str, required: bool) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let mut parsed = Url::parse(value).ok()?;
    if !matches!(parsed.scheme(), "http" | "https")
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return None;
    }
    parsed.set_fragment(None);
    let normalized = parsed.to_string();
    if normalized.chars().count() > MAX_URL_CHARS || (required && normalized.is_empty()) {
        None
    } else {
        Some(normalized)
    }
}

// Splits, normalizes, deduplicates, and bounds the comma-separated tag list.
fn normalized_tags(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|tag| normalized_text(tag, MAX_TAG_CHARS).to_lowercase())
        .filter(|tag| !tag.is_empty())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .take(MAX_TAGS)
        .collect()
}

// Chooses one ISO 639 language code, preferring two-letter codes over three-letter ones.
pub(super) fn normalized_language(value: &str) -> Option<String> {
    // Search locales produce two-letter constraints, so prefer any ISO 639-1-shaped candidate.
    let codes = value
        .split(',')
        .map(|code| code.trim().to_ascii_lowercase())
        .filter(|code| {
            (2..=3).contains(&code.len()) && code.bytes().all(|byte| byte.is_ascii_lowercase())
        })
        .collect::<Vec<_>>();
    codes
        .iter()
        .find(|code| code.len() == 2)
        .cloned()
        .or_else(|| codes.into_iter().find(|code| code.len() == 3))
}

// Returns an uppercase two-letter ISO 3166 country code when the source is valid.
fn normalized_country_code(value: &str) -> Option<String> {
    let code = value.trim().to_ascii_uppercase();
    (code.len() == 2 && code.bytes().all(|byte| byte.is_ascii_uppercase())).then_some(code)
}

// Returns a bounded uppercase codec name when present.
fn normalized_codec(value: &str) -> Option<String> {
    let codec = normalized_text(value, MAX_CODEC_CHARS).to_ascii_uppercase();
    (!codec.is_empty()).then_some(codec)
}
