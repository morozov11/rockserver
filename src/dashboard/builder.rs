//! Deterministic normalization of owner-scoped HA and Yandex inputs into a bounded snapshot.

use std::collections::HashSet;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::dashboard::config::DashboardConfig;
use crate::dashboard::model::{
    DASHBOARD_VERSION, DashboardSnapshot, ForecastPeriod, MAX_CONDITION_CHARS,
    MAX_FORECAST_PERIODS, MAX_SECTION_ITEMS, MAX_TEXT_CHARS, SectionStatus, SensorCard,
    SensorFreshness, SensorQuality, SensorSection, SensorSource, WeatherCurrent, WeatherSection,
    WeatherUnits,
};
use crate::ha_bridge::{OwnerHaRead, ReadingQuality, StoredWeather};
use crate::integration_reads::YandexReadError;
use crate::providers::yandex_home::YandexHomeDevice;

use cards::{
    CardEntry, deduplicate, home_ha_entry, latest_timestamp, pc_entry, section_state, sort_key,
    yandex_entries,
};
use util::{
    bounded_text, bounded_unit, finite_in_range, finite_non_negative, optional_text, round_value,
    section_status, supported_unit, valid_timestamp,
};

#[path = "builder/cards.rs"]
mod cards;
#[path = "builder/util.rs"]
mod util;

/// Result of the shared owner-scoped HA read for snapshot construction.
#[derive(Clone, Debug)]
pub enum HaReadState {
    /// Owner-scoped HA read returned a projection (possibly disconnected).
    Read(Box<OwnerHaRead>),
    /// HA storage could not be read; no fabricated values are substituted.
    Unavailable,
}

/// Result of the shared owner-scoped Yandex Smart Home read.
#[derive(Clone, Debug)]
pub enum YandexReadState {
    /// Owner's normalized devices were returned.
    Devices(Vec<YandexHomeDevice>),
    /// Yandex Smart Home OAuth is not configured on this server.
    NotConfigured,
    /// The owner has no active Yandex Smart Home connection.
    NotConnected,
    /// Stored authorization was rejected and revoked; reconnect is required.
    ReconnectRequired,
    /// Account or connection storage could not be read.
    StorageUnavailable,
    /// Yandex Smart Home was temporarily unreachable or returned unusable data.
    UpstreamUnavailable,
}

impl From<YandexReadError> for YandexReadState {
    fn from(error: YandexReadError) -> Self {
        match error {
            YandexReadError::NotConnected => Self::NotConnected,
            YandexReadError::ReconnectRequired => Self::ReconnectRequired,
            YandexReadError::StorageUnavailable => Self::StorageUnavailable,
            YandexReadError::UpstreamUnavailable => Self::UpstreamUnavailable,
        }
    }
}

/// Builds a deterministic snapshot from fixed owner-scoped inputs and a fixed server time.
pub fn build_snapshot(
    ha: HaReadState,
    yandex: YandexReadState,
    config: &DashboardConfig,
    now: OffsetDateTime,
) -> DashboardSnapshot {
    let generated_at = now
        .format(&Rfc3339)
        .expect("RFC 3339 formatting of valid OffsetDateTime");
    DashboardSnapshot {
        version: DASHBOARD_VERSION,
        generated_at,
        weather: build_weather(&ha),
        pc: build_pc(&ha, config),
        home: build_home(&ha, yandex, config, now),
    }
}

fn ha_failure(ha: &HaReadState) -> Option<&'static str> {
    match ha {
        HaReadState::Unavailable => Some("home_assistant_unavailable"),
        HaReadState::Read(read) if !read.connected => Some("home_assistant_not_connected"),
        HaReadState::Read(_) => None,
    }
}

fn connected_ha(ha: &HaReadState) -> Option<&OwnerHaRead> {
    match ha {
        HaReadState::Read(read) if read.connected => Some(read.as_ref()),
        _ => None,
    }
}

fn build_weather(ha: &HaReadState) -> WeatherSection {
    let empty = WeatherSection {
        status: SectionStatus::Unavailable,
        updated_at: None,
        reason: None,
        forecast_status: SectionStatus::Unavailable,
        units: WeatherUnits {
            temperature: None,
            humidity: None,
            wind_speed: None,
            precipitation: None,
        },
        current: None,
        forecast: Vec::new(),
    };
    if let Some(reason) = ha_failure(ha) {
        return WeatherSection {
            reason: Some(reason.to_owned()),
            ..empty
        };
    }
    let Some(weather) = connected_ha(ha).and_then(|read| read.weather.as_ref()) else {
        return WeatherSection {
            reason: Some("weather_unavailable".to_owned()),
            ..empty
        };
    };
    weather_section(weather)
}

fn weather_section(stored: &StoredWeather) -> WeatherSection {
    let reading = &stored.reading;
    let status = section_status(stored.status);
    let forecast_status = section_status(stored.forecast_status);
    let temperature_unit = supported_unit(reading.temperature_unit.as_deref(), &["°C", "°F"]);
    let wind_unit = supported_unit(reading.wind_speed_unit.as_deref(), &["km/h", "m/s", "mph"]);
    let precipitation_unit = supported_unit(reading.precipitation_unit.as_deref(), &["mm", "in"]);
    let humidity = finite_in_range(reading.humidity, 0.0, 100.0);
    let units = WeatherUnits {
        temperature: temperature_unit.clone(),
        humidity: humidity.map(|_| "%".to_owned()),
        wind_speed: wind_unit.clone(),
        precipitation: precipitation_unit.clone(),
    };
    let current = (status != SectionStatus::Unavailable && reading.quality == ReadingQuality::Ok)
        .then(|| WeatherCurrent {
            condition: optional_text(reading.condition.as_deref(), MAX_CONDITION_CHARS),
            temperature: temperature_unit
                .as_ref()
                .and_then(|_| round_value(reading.temperature)),
            humidity: humidity.and_then(|value| round_value(Some(value))),
            wind_speed: wind_unit
                .as_ref()
                .and_then(|_| finite_non_negative(reading.wind_speed))
                .and_then(|value| round_value(Some(value))),
            observed_at: bounded_text(&reading.observed_at, MAX_CONDITION_CHARS, ""),
        })
        .filter(|current| !current.observed_at.is_empty());
    let forecast = if forecast_status == SectionStatus::Unavailable {
        Vec::new()
    } else {
        reading
            .forecast
            .iter()
            .take(MAX_FORECAST_PERIODS)
            .filter_map(|day| {
                let datetime = valid_timestamp(&day.datetime, MAX_CONDITION_CHARS)?;
                Some(ForecastPeriod {
                    datetime,
                    condition: optional_text(day.condition.as_deref(), MAX_CONDITION_CHARS),
                    temperature: temperature_unit
                        .as_ref()
                        .and_then(|_| round_value(day.temperature)),
                    templow: temperature_unit
                        .as_ref()
                        .and_then(|_| round_value(day.templow)),
                    precipitation: precipitation_unit
                        .as_ref()
                        .and_then(|_| round_value(day.precipitation)),
                })
            })
            .collect()
    };
    let reason = if status == SectionStatus::Unavailable {
        Some("weather_unavailable".to_owned())
    } else if status == SectionStatus::Stale {
        Some("stale_observation".to_owned())
    } else if forecast_status == SectionStatus::Stale {
        Some("forecast_stale".to_owned())
    } else if forecast_status == SectionStatus::Unavailable {
        Some("forecast_unavailable".to_owned())
    } else {
        None
    };
    WeatherSection {
        status,
        updated_at: current.as_ref().map(|current| current.observed_at.clone()),
        reason,
        forecast_status,
        units,
        current,
        forecast,
    }
}

fn build_pc(ha: &HaReadState, config: &DashboardConfig) -> SensorSection {
    let failure = ha_failure(ha);
    let owner = connected_ha(ha);
    let specs = config
        .pc_cards()
        .iter()
        .take(MAX_SECTION_ITEMS)
        .collect::<Vec<_>>();
    if specs.is_empty() {
        return SensorSection {
            status: SectionStatus::Unavailable,
            updated_at: None,
            reason: Some("no_configured_sensors".to_owned()),
            items: Vec::new(),
        };
    }
    let mut entries = Vec::with_capacity(specs.len());
    for spec in specs {
        let label = bounded_text(&spec.label, MAX_TEXT_CHARS, "PC");
        let placeholder_unit = bounded_unit(Some(&spec.unit));
        let matched = owner.and_then(|read| {
            read.sensors.iter().find(|sensor| {
                sensor.native_id == spec.entity_id
                    && read
                        .allowed_sensors
                        .iter()
                        .any(|allowed| allowed == &sensor.native_id)
            })
        });
        let entry = match matched {
            Some(sensor) => pc_entry(sensor, &spec.public_id, &label, placeholder_unit),
            None => CardEntry {
                card: SensorCard {
                    id: bounded_text(&spec.public_id, MAX_TEXT_CHARS, "pc.card"),
                    label,
                    value: None,
                    unit: placeholder_unit,
                    quality: SensorQuality::Unavailable,
                    freshness: SensorFreshness::Unavailable,
                    source: SensorSource::HomeAssistant,
                    source_label: SensorSource::HomeAssistant.label().to_owned(),
                    group_label: Some("PC".to_owned()),
                },
                observed_at: None,
            },
        };
        entries.push(entry);
    }
    let updated_at = latest_timestamp(&entries);
    if let Some(reason) = failure {
        return SensorSection {
            status: SectionStatus::Unavailable,
            updated_at,
            reason: Some(reason.to_owned()),
            items: entries.into_iter().map(|entry| entry.card).collect(),
        };
    }
    let source_issue = entries
        .iter()
        .any(|entry| entry.card.freshness == SensorFreshness::Unavailable);
    let (status, reason) = section_state(&entries, source_issue);
    SensorSection {
        status,
        updated_at,
        reason,
        items: entries.into_iter().map(|entry| entry.card).collect(),
    }
}

fn build_home(
    ha: &HaReadState,
    yandex: YandexReadState,
    config: &DashboardConfig,
    now: OffsetDateTime,
) -> SensorSection {
    let ha_failed = ha_failure(ha);
    let owner = connected_ha(ha);
    let pc_entities = config
        .pc_cards()
        .iter()
        .map(|spec| spec.entity_id.as_str())
        .collect::<HashSet<_>>();
    let mut entries = Vec::new();
    if let Some(read) = owner {
        for sensor in &read.sensors {
            if !read
                .allowed_sensors
                .iter()
                .any(|allowed| allowed == &sensor.native_id)
                || pc_entities.contains(sensor.native_id.as_str())
            {
                continue;
            }
            entries.push(home_ha_entry(sensor));
        }
    }
    let (yandex_devices, yandex_failure, yandex_issue) = match yandex {
        YandexReadState::Devices(devices) => (Some(devices), None, false),
        YandexReadState::NotConfigured => (None, None, false),
        YandexReadState::NotConnected => (None, None, false),
        YandexReadState::ReconnectRequired => (None, Some("yandex_reconnect_required"), true),
        YandexReadState::StorageUnavailable => (None, Some("yandex_storage_unavailable"), true),
        YandexReadState::UpstreamUnavailable => (None, Some("yandex_unavailable"), true),
    };
    if let Some(devices) = yandex_devices {
        entries.extend(yandex_entries(&devices, now));
    }
    let mut items = deduplicate(entries);
    items.sort_by_key(|entry| sort_key(&entry.card));
    items.truncate(MAX_SECTION_ITEMS);
    if items.is_empty() {
        let reason = ha_failed.or(yandex_failure).unwrap_or("no_home_sensors");
        return SensorSection {
            status: SectionStatus::Unavailable,
            updated_at: None,
            reason: Some(reason.to_owned()),
            items: Vec::new(),
        };
    }
    let source_issue = ha_failed.is_some() || yandex_issue;
    let (status, reason) = section_state(&items, source_issue);
    let updated_at = latest_timestamp(&items);
    let cards = items.into_iter().map(|entry| entry.card).collect();
    SensorSection {
        status,
        updated_at,
        reason,
        items: cards,
    }
}
