//! Unit tests for dashboard content ETags and owner-scoped revision monotonicity.

use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

use serde_json::json;

use super::{DashboardRevisions, snapshot_etag};
use crate::dashboard::builder::{HaReadState, YandexReadState, build_snapshot};
use crate::dashboard::config::DashboardConfig;
use crate::dashboard::model::{SectionStatus, SensorFreshness, SensorQuality};
use crate::ha_bridge::OwnerHaRead;
use crate::providers::yandex_home::{YandexHomeDevice, YandexSensorProperty};

fn now(value: &str) -> OffsetDateTime {
    OffsetDateTime::parse(value, &Rfc3339).unwrap()
}

fn snapshot_at(value: &str) -> crate::dashboard::DashboardSnapshot {
    build_snapshot(
        HaReadState::Read(Box::new(OwnerHaRead::disconnected())),
        YandexReadState::NotConfigured,
        &DashboardConfig::default(),
        now(value),
    )
}

#[test]
fn identical_content_keeps_etag_and_revision_across_generated_at_changes() {
    let first = snapshot_at("2026-12-18T10:00:00Z");
    let second = snapshot_at("2026-12-18T10:01:00Z");
    assert_ne!(first.generated_at, second.generated_at);
    assert_eq!(snapshot_etag(&first), snapshot_etag(&second));

    let revisions = DashboardRevisions::default();
    let owner = Uuid::new_v4();
    let etag = snapshot_etag(&first);
    assert_eq!(revisions.observe(owner, &etag), 1);
    assert_eq!(revisions.observe(owner, &etag), 1);
}

#[test]
fn live_yandex_snapshot_keeps_etag_and_revision_across_read_times() {
    let mut device = YandexHomeDevice {
        id: "dev-1".to_owned(),
        name: "Климат".to_owned(),
        device_type: Some("devices.types.sensor.climate".to_owned()),
        room_name: Some("Спальня".to_owned()),
        properties: vec![YandexSensorProperty {
            property_type: "devices.properties.float".to_owned(),
            instance: "temperature".to_owned(),
            name: "Температура".to_owned(),
            value: json!(21.2),
            unit: Some("°C".to_owned()),
            formatted_value: "21.2 °C".to_owned(),
            updated_at: Some("2020-01-01T00:00:00Z".to_owned()),
        }],
    };
    let build = |generated_at: &str, device: &YandexHomeDevice| {
        build_snapshot(
            HaReadState::Read(Box::new(OwnerHaRead::disconnected())),
            YandexReadState::Devices(vec![device.clone()]),
            &DashboardConfig::default(),
            now(generated_at),
        )
    };
    // Reads more than 45 minutes apart must still produce the same semantic content:
    // the live Yandex card stays fresh and observed metadata uses the provider's
    // updated_at instead of the volatile server time.
    let first = build("2026-12-18T10:00:00Z", &device);
    let second = build("2026-12-18T11:30:00Z", &device);
    assert_ne!(first.generated_at, second.generated_at);
    assert_eq!(first.home.status, SectionStatus::Fresh);
    assert_eq!(
        first.home.updated_at.as_deref(),
        Some("2020-01-01T00:00:00Z")
    );
    assert_eq!(first.home.updated_at, second.home.updated_at);
    let card = &first.home.items[0];
    assert_eq!(card.freshness, SensorFreshness::Fresh);
    assert_eq!(card.quality, SensorQuality::Ok);
    assert_eq!(card.value, Some(21.2));
    assert_eq!(snapshot_etag(&first), snapshot_etag(&second));

    let revisions = DashboardRevisions::default();
    let owner = Uuid::new_v4();
    let etag = snapshot_etag(&first);
    assert_eq!(revisions.observe(owner, &etag), 1);
    assert_eq!(revisions.observe(owner, &snapshot_etag(&second)), 1);

    // Missing provider updated_at also keeps semantic timestamps absent and ETag stable.
    device.properties[0].updated_at = None;
    let missing_first = build("2026-12-18T10:00:00Z", &device);
    let missing_second = build("2026-12-18T11:30:00Z", &device);
    assert_eq!(missing_first.home.updated_at, None);
    assert_eq!(
        snapshot_etag(&missing_first),
        snapshot_etag(&missing_second)
    );
}

#[test]
fn changed_content_advances_revision_and_isolation_is_per_owner() {
    let revisions = DashboardRevisions::default();
    let one = Uuid::new_v4();
    let two = Uuid::new_v4();
    let stable = snapshot_at("2026-12-18T10:00:00Z");
    let stable_etag = snapshot_etag(&stable);
    let changed = crate::dashboard::DashboardSnapshot {
        weather: crate::dashboard::WeatherSection {
            status: SectionStatus::Unavailable,
            reason: Some("changed".to_owned()),
            ..stable.weather.clone()
        },
        ..stable.clone()
    };
    let changed_etag = snapshot_etag(&changed);
    assert_ne!(stable_etag, changed_etag);

    assert_eq!(revisions.observe(one, &stable_etag), 1);
    assert_eq!(revisions.observe(one, &changed_etag), 2);
    assert_eq!(revisions.observe(two, &stable_etag), 1);
    assert_eq!(revisions.observe(two, &changed_etag), 2);
    // Returning to earlier content is still a new revision for the owner.
    assert_eq!(revisions.observe(one, &stable_etag), 3);
    assert_eq!(revisions.observe(one, &changed_etag), 4);
}

#[test]
fn etag_never_contains_native_identifiers_or_secrets() {
    let snapshot = snapshot_at("2026-12-18T10:00:00Z");
    let etag = snapshot_etag(&snapshot);
    assert!(etag.starts_with("\"sha256:"));
    assert!(etag.ends_with('"'));
    assert_eq!(etag.len(), 73);
    assert!(
        etag[1..etag.len() - 1]
            .strip_prefix("sha256:")
            .unwrap()
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    );
}
