//! Snapshot contract, freshness, partial/empty, revoked and mixed-source cases.

use super::support::{
    HOME_PUBLIC, HOME_SENSOR, OBSERVED, WEATHER_ENTITY, fixed_now, fixture, fresh_ha,
    fresh_weather, sensor, yandex_fresh_device, yandex_property,
};
use crate::dashboard::builder::{HaReadState, YandexReadState, build_snapshot};
use crate::dashboard::config::{DashboardConfig, default_pc_cards};
use crate::dashboard::model::{SectionStatus, SensorFreshness, SensorQuality, SensorSource};
use crate::ha_bridge::{OwnerHaRead, ReadingQuality, StoredWeather, WeatherReading};

#[test]
fn canonical_fresh_fixture_is_deterministic_and_mixed_source() {
    let config = DashboardConfig::default();
    let first = build_snapshot(
        HaReadState::Read(Box::new(fresh_ha())),
        YandexReadState::Devices(vec![yandex_fresh_device()]),
        &config,
        fixed_now(),
    );
    let second = build_snapshot(
        HaReadState::Read(Box::new(fresh_ha())),
        YandexReadState::Devices(vec![yandex_fresh_device()]),
        &config,
        fixed_now(),
    );
    assert_eq!(first, second);
    let value = serde_json::to_value(&first).unwrap();
    assert_eq!(value, fixture("fresh.json"));
    assert_eq!(first.home.items.len(), 2);
    assert_eq!(first.home.items[0].source, SensorSource::HomeAssistant);
    assert_eq!(first.home.items[1].source, SensorSource::YandexSmartHome);
    assert_eq!(first.home.items[1].source_label, "Яндекс Дом");
}

#[test]
fn unavailable_fixture_has_no_fabricated_values() {
    let snapshot = build_snapshot(
        HaReadState::Read(Box::new(OwnerHaRead::disconnected())),
        YandexReadState::NotConfigured,
        &DashboardConfig::default(),
        fixed_now(),
    );
    assert_eq!(
        serde_json::to_value(&snapshot).unwrap(),
        fixture("unavailable.json")
    );
    assert!(snapshot.weather.current.is_none());
    assert!(snapshot.weather.forecast.is_empty());
    assert!(snapshot.pc.items.iter().all(|card| card.value.is_none()));
    assert!(snapshot.home.items.is_empty());
    assert_eq!(snapshot.weather.status, SectionStatus::Unavailable);
}

#[test]
fn stale_weather_pc_and_home_retain_values_but_are_labeled_stale() {
    let mut ha = fresh_ha();
    ha.online = false;
    for sensor in &mut ha.sensors {
        sensor.status = "stale";
        sensor.observed_at = "2026-11-12T11:00:00Z".to_owned();
    }
    ha.weather = Some(StoredWeather {
        reading: WeatherReading {
            observed_at: "2026-11-12T11:00:00Z".to_owned(),
            ..fresh_weather().reading
        },
        received_at: "2026-11-12T11:00:01Z".to_owned(),
        status: "stale",
        forecast_status: "stale",
        online: false,
    });
    // Stale Home coverage comes from the stale HA bridge sensor/section, not from Yandex
    // value-change timestamps: Yandex cards are fetched live and stay fresh.
    let snapshot = build_snapshot(
        HaReadState::Read(Box::new(ha)),
        YandexReadState::NotConnected,
        &DashboardConfig::default(),
        fixed_now(),
    );
    assert_eq!(snapshot.weather.status, SectionStatus::Stale);
    assert_eq!(
        snapshot.weather.reason.as_deref(),
        Some("stale_observation")
    );
    assert_eq!(
        snapshot.weather.updated_at.as_deref(),
        Some("2026-11-12T11:00:00Z")
    );
    assert_eq!(snapshot.pc.status, SectionStatus::Stale);
    assert_eq!(snapshot.pc.items[0].freshness, SensorFreshness::Stale);
    assert_eq!(snapshot.pc.items[0].value, Some(17.4));
    assert_eq!(snapshot.home.status, SectionStatus::Stale);
    assert_eq!(snapshot.home.reason.as_deref(), Some("stale_observation"));
    assert_eq!(
        snapshot.home.updated_at.as_deref(),
        Some("2026-11-12T11:00:00Z")
    );
    assert_eq!(snapshot.home.items.len(), 1);
    let card = &snapshot.home.items[0];
    assert_eq!(card.source, SensorSource::HomeAssistant);
    assert_eq!(card.freshness, SensorFreshness::Stale);
    assert_eq!(card.quality, SensorQuality::Ok);
    assert_eq!(card.value, Some(21.5));
}

#[test]
fn yandex_live_reads_stay_fresh_and_ok_regardless_of_old_or_missing_updated_at() {
    let config = DashboardConfig::new(Vec::new());
    let empty_ha = OwnerHaRead {
        connected: true,
        online: true,
        allowed_sensors: Vec::new(),
        weather_entity: Some(WEATHER_ENTITY.to_owned()),
        sensors: Vec::new(),
        weather: None,
    };
    let mut old_device = yandex_fresh_device();
    old_device.properties[0].updated_at = Some("2020-01-01T00:00:00Z".to_owned());
    let snapshot = build_snapshot(
        HaReadState::Read(Box::new(empty_ha.clone())),
        YandexReadState::Devices(vec![old_device]),
        &config,
        fixed_now(),
    );
    assert_eq!(snapshot.home.status, SectionStatus::Fresh);
    assert_eq!(snapshot.home.reason, None);
    // The old value-change timestamp is preserved as observation metadata, not replaced
    // by the read time and not used as a stale cutoff.
    assert_eq!(
        snapshot.home.updated_at.as_deref(),
        Some("2020-01-01T00:00:00Z")
    );
    let card = &snapshot.home.items[0];
    assert_eq!(card.source, SensorSource::YandexSmartHome);
    assert_eq!(card.freshness, SensorFreshness::Fresh);
    assert_eq!(card.quality, SensorQuality::Ok);
    assert_eq!(card.value, Some(21.2));

    // Missing or malformed updated_at keeps the card fresh with no fabricated observed_at;
    // non-numeric properties are still skipped.
    let mut device = yandex_fresh_device();
    device.properties[0].updated_at = None;
    let mut invalid = yandex_property("humidity", "Влажность", 52.0, "%", Some("not-a-time"));
    invalid.instance = "humidity_invalid".to_owned();
    let mut non_numeric = yandex_property("battery", "Батарея", 0.0, "%", Some(OBSERVED));
    non_numeric.value = serde_json::json!("unavailable");
    let mut empty = yandex_property("signal", "Сигнал", 0.0, "%", Some(OBSERVED));
    empty.value = serde_json::Value::Null;
    let temperature = device.properties.remove(0);
    device.properties = vec![temperature, invalid, non_numeric, empty];
    let snapshot = build_snapshot(
        HaReadState::Read(Box::new(empty_ha)),
        YandexReadState::Devices(vec![device]),
        &config,
        fixed_now(),
    );
    assert_eq!(snapshot.home.status, SectionStatus::Fresh);
    assert_eq!(snapshot.home.updated_at, None);
    assert_eq!(snapshot.home.items.len(), 2);
    assert!(snapshot.home.items.iter().all(|card| {
        card.source == SensorSource::YandexSmartHome
            && card.freshness == SensorFreshness::Fresh
            && card.quality == SensorQuality::Ok
            && card.value.is_some()
    }));
}

#[test]
fn fresh_yandex_with_stale_ha_home_sensor_reports_partial_fresh_section() {
    let mut ha = fresh_ha();
    for sensor in &mut ha.sensors {
        if sensor.native_id == HOME_SENSOR {
            sensor.status = "stale";
            sensor.observed_at = "2026-11-12T11:00:00Z".to_owned();
        }
    }
    let snapshot = build_snapshot(
        HaReadState::Read(Box::new(ha)),
        YandexReadState::Devices(vec![yandex_fresh_device()]),
        &DashboardConfig::default(),
        fixed_now(),
    );
    assert_eq!(snapshot.home.status, SectionStatus::Fresh);
    assert_eq!(snapshot.home.reason.as_deref(), Some("partial_data"));
    let ha_card = snapshot
        .home
        .items
        .iter()
        .find(|card| card.source == SensorSource::HomeAssistant)
        .expect("stale HA home card must stay visible in the contract");
    assert_eq!(ha_card.freshness, SensorFreshness::Stale);
    assert_eq!(ha_card.value, Some(21.5));
    let yandex_card = snapshot
        .home
        .items
        .iter()
        .find(|card| card.source == SensorSource::YandexSmartHome)
        .expect("live Yandex home card must be present");
    assert_eq!(yandex_card.freshness, SensorFreshness::Fresh);
    assert_eq!(yandex_card.quality, SensorQuality::Ok);
}

#[test]
fn partial_weather_and_pc_report_fresh_section_with_explicit_reason() {
    let mut ha = fresh_ha();
    ha.sensors.truncate(3);
    ha.weather = Some(StoredWeather {
        reading: WeatherReading {
            forecast_observed_at: None,
            forecast: Vec::new(),
            ..fresh_weather().reading
        },
        forecast_status: "unavailable",
        ..fresh_weather()
    });
    let snapshot = build_snapshot(
        HaReadState::Read(Box::new(ha)),
        YandexReadState::NotConnected,
        &DashboardConfig::default(),
        fixed_now(),
    );
    assert_eq!(snapshot.weather.status, SectionStatus::Fresh);
    assert_eq!(snapshot.weather.forecast_status, SectionStatus::Unavailable);
    assert_eq!(
        snapshot.weather.reason.as_deref(),
        Some("forecast_unavailable")
    );
    assert!(snapshot.weather.current.is_some());
    assert!(snapshot.weather.forecast.is_empty());
    assert_eq!(snapshot.pc.status, SectionStatus::Fresh);
    assert_eq!(snapshot.pc.reason.as_deref(), Some("partial_data"));
    assert_eq!(snapshot.pc.items.len(), 6);
    assert!(snapshot.pc.items[3].value.is_none());
    assert_eq!(snapshot.pc.items[3].freshness, SensorFreshness::Unavailable);
}

#[test]
fn empty_configuration_and_empty_sources_return_unavailable_sections() {
    let empty_ha = OwnerHaRead {
        connected: true,
        online: true,
        allowed_sensors: Vec::new(),
        weather_entity: Some(WEATHER_ENTITY.to_owned()),
        sensors: Vec::new(),
        weather: None,
    };
    let snapshot = build_snapshot(
        HaReadState::Read(Box::new(empty_ha)),
        YandexReadState::Devices(Vec::new()),
        &DashboardConfig::new(Vec::new()),
        fixed_now(),
    );
    assert_eq!(snapshot.weather.status, SectionStatus::Unavailable);
    assert_eq!(
        snapshot.weather.reason.as_deref(),
        Some("weather_unavailable")
    );
    assert_eq!(snapshot.pc.status, SectionStatus::Unavailable);
    assert_eq!(snapshot.pc.reason.as_deref(), Some("no_configured_sensors"));
    assert!(snapshot.pc.items.is_empty());
    assert_eq!(snapshot.home.status, SectionStatus::Unavailable);
    assert_eq!(snapshot.home.reason.as_deref(), Some("no_home_sensors"));
    assert!(snapshot.home.items.is_empty());
}

#[test]
fn storage_failure_and_revoked_yandex_produce_explicit_unavailable_reasons() {
    let snapshot = build_snapshot(
        HaReadState::Unavailable,
        YandexReadState::ReconnectRequired,
        &DashboardConfig::default(),
        fixed_now(),
    );
    assert_eq!(
        snapshot.weather.reason.as_deref(),
        Some("home_assistant_unavailable")
    );
    assert_eq!(
        snapshot.pc.reason.as_deref(),
        Some("home_assistant_unavailable")
    );
    assert_eq!(
        snapshot.home.reason.as_deref(),
        Some("home_assistant_unavailable")
    );
    assert!(snapshot.weather.current.is_none());
    assert!(snapshot.pc.items.iter().all(|card| card.value.is_none()));
    let mut ha = fresh_ha();
    ha.sensors.retain(|sensor| {
        default_pc_cards()
            .iter()
            .any(|card| card.entity_id == sensor.native_id)
    });
    let home_only = build_snapshot(
        HaReadState::Read(Box::new(ha)),
        YandexReadState::ReconnectRequired,
        &DashboardConfig::default(),
        fixed_now(),
    );
    assert_eq!(home_only.home.status, SectionStatus::Unavailable);
    assert_eq!(
        home_only.home.reason.as_deref(),
        Some("yandex_reconnect_required")
    );
}

#[test]
fn duplicate_cross_source_measurements_keep_winner_provenance() {
    let config = DashboardConfig::new(Vec::new());
    let mut ha = OwnerHaRead {
        connected: true,
        online: true,
        allowed_sensors: vec![HOME_SENSOR.to_owned()],
        weather_entity: Some(WEATHER_ENTITY.to_owned()),
        sensors: vec![sensor(
            HOME_SENSOR,
            HOME_PUBLIC,
            "Температура",
            Some(21.5),
            Some("°C"),
            Some("temperature"),
            ReadingQuality::Ok,
            "fresh",
            OBSERVED,
        )],
        weather: None,
    };
    let yandex = yandex_fresh_device();
    let snapshot = build_snapshot(
        HaReadState::Read(Box::new(ha.clone())),
        YandexReadState::Devices(vec![yandex.clone()]),
        &config,
        fixed_now(),
    );
    assert_eq!(snapshot.home.items.len(), 1);
    assert_eq!(snapshot.home.items[0].source, SensorSource::HomeAssistant);
    assert_eq!(snapshot.home.items[0].source_label, "Home Assistant");
    assert_eq!(snapshot.home.items[0].value, Some(21.5));

    ha.sensors[0].status = "stale";
    let snapshot = build_snapshot(
        HaReadState::Read(Box::new(ha)),
        YandexReadState::Devices(vec![yandex]),
        &config,
        fixed_now(),
    );
    assert_eq!(snapshot.home.items.len(), 1);
    assert_eq!(snapshot.home.items[0].source, SensorSource::YandexSmartHome);
    assert_eq!(snapshot.home.items[0].source_label, "Яндекс Дом");
    assert_eq!(snapshot.home.items[0].value, Some(21.2));
    assert_eq!(
        snapshot.home.items[0].group_label.as_deref(),
        Some("Спальня")
    );
}
