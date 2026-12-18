//! Boundary limits, route auth, and owner-isolation tests.

use std::collections::HashMap;

use serde_json::json;
use uuid::Uuid;

use super::support::{
    FakeBridgeStore, FakeYandex, HOME_SENSOR, OBSERVED, WEATHER_ENTITY, fixed_now, fresh_ha,
    fresh_weather, sensor, yandex_fresh_device, yandex_property,
};
use crate::dashboard::builder::{HaReadState, YandexReadState, build_snapshot};
use crate::dashboard::config::{DashboardConfig, PcCardSpec, default_pc_cards};
use crate::dashboard::model::{
    MAX_FORECAST_PERIODS, MAX_SECTION_ITEMS, MAX_TEXT_CHARS, SectionStatus,
};
use crate::dashboard::service::DashboardService;
use crate::ha_bridge::{ForecastDay, OwnerHaRead, ReadingQuality};
use crate::integration_reads::YandexReadError;
use crate::providers::yandex_home::YandexHomeDevice;

#[test]
fn over_limit_inputs_are_truncated_and_serialized_size_is_bounded() {
    let config = DashboardConfig::new(
        (0..12)
            .map(|index| PcCardSpec {
                public_id: format!("pc.extra_{index}"),
                label: "x".repeat(300),
                entity_id: format!("sensor.extra_{index}"),
                unit: "u".repeat(40),
            })
            .collect(),
    );
    let mut weather = fresh_weather();
    weather.reading.forecast = (0..10)
        .map(|index| ForecastDay {
            datetime: format!("2026-11-{:02}T00:00:00Z", index + 13),
            condition: Some("c".repeat(200)),
            temperature: Some(index as f64),
            templow: Some(-1.0),
            precipitation: Some(1.0),
        })
        .collect();
    let ha = OwnerHaRead {
        connected: true,
        online: true,
        allowed_sensors: (0..40)
            .map(|index| format!("sensor.home_{index:03}"))
            .collect(),
        weather_entity: Some(WEATHER_ENTITY.to_owned()),
        sensors: (0..40)
            .map(|index| {
                sensor(
                    &format!("sensor.home_{index:03}"),
                    &format!("home_assistant.00000000000000000000000000000001.{index:016x}"),
                    &format!("Sensor {index:03} {}", "y".repeat(200)),
                    Some(index as f64),
                    Some("%"),
                    None,
                    ReadingQuality::Ok,
                    "fresh",
                    OBSERVED,
                )
            })
            .collect(),
        weather: Some(weather),
    };
    let devices = vec![YandexHomeDevice {
        id: "dev-many".to_owned(),
        name: "Много датчиков".to_owned(),
        device_type: None,
        room_name: Some("Комната".to_owned()),
        properties: (0..12)
            .map(|index| {
                yandex_property(
                    &format!("metric_{index}"),
                    &format!("Yandex {index} {}", "z".repeat(200)),
                    index as f64,
                    "%",
                    Some(OBSERVED),
                )
            })
            .collect(),
    }];
    let snapshot = build_snapshot(
        HaReadState::Read(Box::new(ha)),
        YandexReadState::Devices(devices),
        &config,
        fixed_now(),
    );
    assert_eq!(snapshot.weather.forecast.len(), MAX_FORECAST_PERIODS);
    assert_eq!(snapshot.pc.items.len(), MAX_SECTION_ITEMS);
    assert_eq!(snapshot.home.items.len(), MAX_SECTION_ITEMS);
    for card in snapshot.pc.items.iter().chain(&snapshot.home.items) {
        assert!(card.label.chars().count() <= MAX_TEXT_CHARS);
        assert!(
            card.unit
                .as_ref()
                .is_none_or(|unit| unit.chars().count() <= 16)
        );
        assert!(card.source_label.chars().count() <= 32);
        assert!(!card.label.chars().any(char::is_control));
    }
    let bytes = serde_json::to_vec(&snapshot).unwrap();
    assert!(
        bytes.len() < 16_384,
        "bounded snapshot leaked size {}",
        bytes.len()
    );
}

#[test]
fn response_size_is_independent_of_total_ha_entity_count() {
    let build = |count: usize| {
        let sensors = (0..count)
            .map(|index| {
                sensor(
                    &format!("sensor.bulk_{index:03}"),
                    &format!("home_assistant.00000000000000000000000000000001.{index:016x}"),
                    &format!("Bulk {index:03}"),
                    Some(index as f64),
                    Some("%"),
                    None,
                    ReadingQuality::Ok,
                    "fresh",
                    OBSERVED,
                )
            })
            .collect::<Vec<_>>();
        let allowed = sensors
            .iter()
            .map(|sensor| sensor.native_id.clone())
            .collect();
        let ha = OwnerHaRead {
            connected: true,
            online: true,
            allowed_sensors: allowed,
            weather_entity: Some(WEATHER_ENTITY.to_owned()),
            sensors,
            weather: None,
        };
        build_snapshot(
            HaReadState::Read(Box::new(ha)),
            YandexReadState::NotConnected,
            &DashboardConfig::default(),
            fixed_now(),
        )
    };
    let small = build(12);
    let large = build(250);
    assert_eq!(small.home.items.len(), MAX_SECTION_ITEMS);
    assert_eq!(large.home.items.len(), MAX_SECTION_ITEMS);
    assert_eq!(
        serde_json::to_vec(&small).unwrap().len(),
        serde_json::to_vec(&large).unwrap().len()
    );
}

#[tokio::test]
async fn browser_dashboard_route_requires_trusted_proxy_and_owner_cookie() {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    let app = crate::http::RouterBuilder::default()
        .with_trusted_proxy_token("dashboard-proxy")
        .build();
    let denied = app
        .clone()
        .oneshot(
            Request::get("/api/v1/browser/dashboard")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);
    let unauthenticated = app
        .oneshot(
            Request::get("/api/v1/browser/dashboard")
                .header("x-rockserver-proxy", "dashboard-proxy")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauthenticated.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn service_keeps_owner_data_isolated_across_ha_and_yandex_sources() {
    let owner_a = Uuid::new_v4();
    let owner_b = Uuid::new_v4();
    let other = Uuid::new_v4();
    let mut ha_b = fresh_ha();
    ha_b.sensors
        .retain(|sensor| sensor.native_id == HOME_SENSOR);
    ha_b.sensors[0].display_name = "Owner B secret".to_owned();
    ha_b.sensors[0].value = Some(99.9);
    let mut device_b = yandex_fresh_device();
    device_b.name = "Owner B Device".to_owned();
    device_b.properties[0].value = json!(88.8);
    let service = DashboardService::new(
        Some(std::sync::Arc::new(FakeBridgeStore {
            owners: HashMap::from([(owner_a, fresh_ha()), (owner_b, ha_b)]),
        })),
        Some(std::sync::Arc::new(FakeYandex {
            owners: HashMap::from([
                (owner_a, Ok(vec![yandex_fresh_device()])),
                (owner_b, Ok(vec![device_b])),
            ]),
        })),
        DashboardConfig::default(),
    );
    let a = serde_json::to_value(service.snapshot_at(owner_a, fixed_now()).await).unwrap();
    assert!(a.to_string().contains("Living room temperature"));
    assert!(!a.to_string().contains("Owner B"));
    let b = serde_json::to_value(service.snapshot_at(owner_b, fixed_now()).await).unwrap();
    assert!(b.to_string().contains("Owner B"));
    assert!(!b.to_string().contains("Living room temperature"));
    let unknown = service.snapshot_at(other, fixed_now()).await;
    assert_eq!(unknown.weather.status, SectionStatus::Unavailable);
    assert!(unknown.home.items.is_empty());
}

#[tokio::test]
async fn service_maps_yandex_revocation_and_reconnect_errors() {
    let owner = Uuid::new_v4();
    let mut ha = fresh_ha();
    ha.sensors.retain(|sensor| {
        default_pc_cards()
            .iter()
            .any(|card| card.entity_id == sensor.native_id)
    });
    let service = DashboardService::new(
        Some(std::sync::Arc::new(FakeBridgeStore {
            owners: HashMap::from([(owner, ha)]),
        })),
        Some(std::sync::Arc::new(FakeYandex {
            owners: HashMap::from([(owner, Err(YandexReadError::ReconnectRequired))]),
        })),
        DashboardConfig::default(),
    );
    let snapshot = service.snapshot_at(owner, fixed_now()).await;
    assert_eq!(snapshot.home.status, SectionStatus::Unavailable);
    assert_eq!(
        snapshot.home.reason.as_deref(),
        Some("yandex_reconnect_required")
    );
    assert_eq!(snapshot.pc.status, SectionStatus::Fresh);
    assert_eq!(snapshot.weather.status, SectionStatus::Fresh);
}
