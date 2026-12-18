//! Unit tests for dashboard content ETags and owner-scoped revision monotonicity.

use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

use super::{DashboardRevisions, snapshot_etag};
use crate::dashboard::builder::{HaReadState, YandexReadState, build_snapshot};
use crate::dashboard::config::DashboardConfig;
use crate::dashboard::model::SectionStatus;
use crate::ha_bridge::OwnerHaRead;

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
