//! Bounded sensor state projection and presentation value formatting.

use serde_json::Value;

use super::model::DirectoryDevice;
use crate::device_control::{
    Entity, EntityDomain, EntityState, Freshness, Quality, SensorCard, Timestamp,
};

/// Builds one sensor card, keeping missing or unavailable state explicitly non-current.
pub(super) fn sensor_card(
    entity: &Entity,
    state: Option<&EntityState>,
    now: &Timestamp,
) -> SensorCard {
    let Some(state) = state else {
        return SensorCard {
            entity_id: entity.entity_id.clone(),
            label: entity.label.clone(),
            value: Value::Null,
            unit: entity.unit.clone(),
            quality: Quality::Unavailable,
            freshness: Freshness::Unknown,
        };
    };
    let (value, quality, freshness) = sensor_value(state, now);
    SensorCard {
        entity_id: entity.entity_id.clone(),
        label: entity.label.clone(),
        value,
        unit: state.unit.clone().or_else(|| entity.unit.clone()),
        quality,
        freshness,
    }
}

/// Projects one observed entity state into bounded value, quality, and freshness fields.
pub(super) fn sensor_value(state: &EntityState, now: &Timestamp) -> (Value, Quality, Freshness) {
    let freshness = state.freshness_at(now);
    if state.quality == Quality::Unavailable {
        // An unavailable observation has no current value even when its transport timestamp is new.
        (Value::Null, Quality::Unavailable, Freshness::Unknown)
    } else {
        (state.value.clone(), state.quality.clone(), freshness)
    }
}

/// Formats a sensor value as bounded text including quality and freshness annotations.
pub(super) fn format_sensor_text(
    entity: &Entity,
    value: &Value,
    unit: Option<&str>,
    quality: &Quality,
    freshness: &Freshness,
) -> String {
    match value {
        Value::Null => format!("{}: unavailable ({quality:?}, {freshness:?})", entity.label),
        Value::String(value) => format!(
            "{}: {value}{} ({quality:?}, {freshness:?})",
            entity.label,
            unit.map(|unit| format!(" {unit}")).unwrap_or_default()
        ),
        value => format!(
            "{}: {value}{} ({quality:?}, {freshness:?})",
            entity.label,
            unit.map(|unit| format!(" {unit}")).unwrap_or_default()
        ),
    }
}

/// Finds the latest projected state for one entity on a directory device.
pub(super) fn state_for<'a>(
    device: &'a DirectoryDevice,
    entity_id: &str,
) -> Option<&'a EntityState> {
    device
        .entity_states
        .iter()
        .find(|state| state.entity_id == entity_id)
}

/// Counts readable sensor entities declared by a device manifest.
pub(super) fn readable_sensor_count(device: &DirectoryDevice) -> usize {
    device
        .manifest
        .entities
        .iter()
        .filter(|entity| entity.domain == EntityDomain::Sensor && entity.readable)
        .count()
}
