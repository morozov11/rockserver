//! Sensor card normalization, source attribution and deterministic duplicate resolution.

use sha2::{Digest, Sha256};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::dashboard::model::{
    MAX_CONDITION_CHARS, MAX_TEXT_CHARS, SectionStatus, SensorCard, SensorFreshness, SensorQuality,
    SensorSource,
};
use crate::ha_bridge::{OwnerSensor, ReadingQuality};
use crate::providers::yandex_home::YandexHomeDevice;

use super::util::{bounded_text, bounded_unit, optional_nonempty, round_value, valid_timestamp};

#[derive(Clone, Debug)]
pub(super) struct CardEntry {
    pub(super) card: SensorCard,
    pub(super) observed_at: Option<String>,
}

pub(super) fn pc_entry(
    sensor: &OwnerSensor,
    public_id: &str,
    label: &str,
    fallback_unit: Option<String>,
) -> CardEntry {
    let quality = quality_from_reading(sensor.quality);
    let freshness = freshness_from_status(sensor.status);
    let (value, quality, freshness) = normalize_value(sensor.value, quality, freshness);
    CardEntry {
        card: SensorCard {
            id: bounded_text(public_id, MAX_TEXT_CHARS, "pc.card"),
            label: label.to_owned(),
            value,
            unit: bounded_unit(sensor.unit.as_deref()).or(fallback_unit),
            quality,
            freshness,
            source: SensorSource::HomeAssistant,
            source_label: SensorSource::HomeAssistant.label().to_owned(),
            group_label: Some("PC".to_owned()),
        },
        observed_at: valid_timestamp(&sensor.observed_at, MAX_CONDITION_CHARS),
    }
}

pub(super) fn home_ha_entry(sensor: &OwnerSensor) -> CardEntry {
    let quality = quality_from_reading(sensor.quality);
    let freshness = freshness_from_status(sensor.status);
    let (value, quality, freshness) = normalize_value(sensor.value, quality, freshness);
    CardEntry {
        card: SensorCard {
            id: bounded_text(&sensor.entity_id, MAX_TEXT_CHARS, "home_assistant.sensor"),
            label: bounded_text(&sensor.display_name, MAX_TEXT_CHARS, "Home Assistant"),
            value,
            unit: bounded_unit(sensor.unit.as_deref()),
            quality,
            freshness,
            source: SensorSource::HomeAssistant,
            source_label: SensorSource::HomeAssistant.label().to_owned(),
            group_label: None,
        },
        observed_at: valid_timestamp(&sensor.observed_at, MAX_CONDITION_CHARS),
    }
}

/// Normalizes Yandex Smart Home devices returned by a live server read.
///
/// RockServer consults the Yandex API on every dashboard read (like the browser Yandex card),
/// so a finite numeric property returned by that read is current regardless of the age of
/// `property.updated_at`: freshness is always `fresh` and quality `ok`. `updated_at` records
/// the last value change and is preserved only as `observed_at` metadata; it never marks a
/// card stale on its own. Missing or malformed timestamps leave `observed_at` empty instead
/// of substituting the read time, keeping snapshot ETags stable between identical reads.
pub(super) fn yandex_entries(devices: &[YandexHomeDevice]) -> Vec<CardEntry> {
    let mut entries = Vec::new();
    for device in devices {
        for property in &device.properties {
            let Some(value) = property.value.as_f64().filter(|n| n.is_finite()) else {
                continue;
            };
            let label = bounded_text(&property.name, MAX_TEXT_CHARS, "Yandex sensor");
            let group = optional_nonempty(&device.room_name, MAX_TEXT_CHARS)
                .or_else(|| optional_nonempty(&Some(device.name.clone()), MAX_TEXT_CHARS));
            let updated_at = property
                .updated_at
                .as_deref()
                .and_then(|stamp| valid_timestamp(stamp, MAX_CONDITION_CHARS));
            entries.push(CardEntry {
                card: SensorCard {
                    id: format!(
                        "yandex_smart_home.{}",
                        short_hash(&format!(
                            "{}\0{}\0{}\0{}",
                            device.id, property.property_type, property.instance, property.name
                        ))
                    ),
                    label,
                    value: round_value(Some(value)),
                    unit: bounded_unit(property.unit.as_deref()),
                    quality: SensorQuality::Ok,
                    freshness: SensorFreshness::Fresh,
                    source: SensorSource::YandexSmartHome,
                    source_label: SensorSource::YandexSmartHome.label().to_owned(),
                    group_label: group,
                },
                observed_at: updated_at,
            });
        }
    }
    entries
}

/// Resolves cross-source duplicates explicitly by deterministically preferring
/// fresh over stale, better quality, then Home Assistant on an exact tie.
pub(super) fn deduplicate(entries: Vec<CardEntry>) -> Vec<CardEntry> {
    let mut resolved: Vec<CardEntry> = Vec::new();
    for candidate in entries {
        if let Some(index) = resolved
            .iter()
            .position(|existing| duplicate_measurement(&existing.card, &candidate.card))
        {
            if should_replace(&candidate.card, &resolved[index].card) {
                resolved[index] = candidate;
            }
        } else {
            resolved.push(candidate);
        }
    }
    resolved
}

fn duplicate_measurement(left: &SensorCard, right: &SensorCard) -> bool {
    let same_label = left.label.to_lowercase() == right.label.to_lowercase();
    let same_unit =
        left.unit.as_deref().map(str::to_lowercase) == right.unit.as_deref().map(str::to_lowercase);
    let same_group = match (&left.group_label, &right.group_label) {
        (Some(left), Some(right)) => left.to_lowercase() == right.to_lowercase(),
        _ => true,
    };
    same_label && same_unit && same_group
}

fn should_replace(candidate: &SensorCard, existing: &SensorCard) -> bool {
    let candidate_rank = (
        freshness_rank(candidate.freshness),
        quality_rank(candidate.quality),
        source_rank(candidate.source),
    );
    let existing_rank = (
        freshness_rank(existing.freshness),
        quality_rank(existing.quality),
        source_rank(existing.source),
    );
    candidate_rank > existing_rank
        || (candidate_rank == existing_rank && candidate.id < existing.id)
}

fn freshness_rank(freshness: SensorFreshness) -> u8 {
    match freshness {
        SensorFreshness::Fresh => 2,
        SensorFreshness::Stale => 1,
        SensorFreshness::Unavailable => 0,
    }
}

fn quality_rank(quality: SensorQuality) -> u8 {
    match quality {
        SensorQuality::Ok => 2,
        SensorQuality::Unknown => 1,
        SensorQuality::Unavailable => 0,
    }
}

fn source_rank(source: SensorSource) -> u8 {
    match source {
        SensorSource::HomeAssistant => 2,
        SensorSource::YandexSmartHome => 1,
    }
}

pub(super) fn sort_key(card: &SensorCard) -> (String, String, String) {
    (
        card.group_label.as_deref().unwrap_or("").to_lowercase(),
        card.label.to_lowercase(),
        card.id.clone(),
    )
}

pub(super) fn section_state(
    entries: &[CardEntry],
    source_issue: bool,
) -> (SectionStatus, Option<String>) {
    let any_fresh = entries
        .iter()
        .any(|entry| entry.card.freshness == SensorFreshness::Fresh);
    let any_stale = entries
        .iter()
        .any(|entry| entry.card.freshness == SensorFreshness::Stale);
    let all_fresh = entries
        .iter()
        .all(|entry| entry.card.freshness == SensorFreshness::Fresh);
    let all_stale = entries
        .iter()
        .all(|entry| entry.card.freshness == SensorFreshness::Stale);
    if any_fresh {
        (
            SectionStatus::Fresh,
            if all_fresh && !source_issue {
                None
            } else {
                Some("partial_data".to_owned())
            },
        )
    } else if any_stale {
        (
            SectionStatus::Stale,
            if all_stale && !source_issue {
                Some("stale_observation".to_owned())
            } else {
                Some("partial_data".to_owned())
            },
        )
    } else {
        (
            SectionStatus::Unavailable,
            Some("sensors_unavailable".to_owned()),
        )
    }
}

fn quality_from_reading(quality: ReadingQuality) -> SensorQuality {
    match quality {
        ReadingQuality::Ok => SensorQuality::Ok,
        ReadingQuality::Unknown => SensorQuality::Unknown,
        ReadingQuality::Unavailable => SensorQuality::Unavailable,
    }
}

fn freshness_from_status(status: &str) -> SensorFreshness {
    match status {
        "fresh" => SensorFreshness::Fresh,
        "stale" => SensorFreshness::Stale,
        _ => SensorFreshness::Unavailable,
    }
}

fn normalize_value(
    value: Option<f64>,
    quality: SensorQuality,
    freshness: SensorFreshness,
) -> (Option<f64>, SensorQuality, SensorFreshness) {
    if quality != SensorQuality::Ok || freshness == SensorFreshness::Unavailable {
        return (None, quality, freshness);
    }
    match round_value(value) {
        Some(value) => (Some(value), quality, freshness),
        None => (
            None,
            SensorQuality::Unavailable,
            SensorFreshness::Unavailable,
        ),
    }
}

pub(super) fn latest_timestamp(entries: &[CardEntry]) -> Option<String> {
    let mut latest: Option<(OffsetDateTime, String)> = None;
    for stamp in entries
        .iter()
        .filter_map(|entry| entry.observed_at.as_deref())
    {
        let Ok(parsed) = OffsetDateTime::parse(stamp, &Rfc3339) else {
            continue;
        };
        if latest.as_ref().is_none_or(|(current, _)| parsed > *current) {
            latest = Some((parsed, stamp.to_owned()));
        }
    }
    latest.map(|(_, stamp)| stamp)
}

fn short_hash(value: &str) -> String {
    Sha256::digest(value.as_bytes())[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
