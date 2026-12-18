//! Unit tests for the device-control directory projection.

use super::{
    dto::{DirectoryDeviceDto, PresenceDto},
    projection::{freshness, runtime_state_projection},
};
use crate::device_control::{DeviceRuntimeState, PlaybackState, VolumeState};
use uuid::Uuid;

fn playing_snapshot(revision: u64, level: u8) -> crate::device_control::DeviceStateSnapshot {
    crate::device_control::DeviceStateSnapshot {
        state_revision: revision,
        observed_at: crate::device_control::Timestamp::parse("2026-09-02T12:01:58Z").unwrap(),
        received_at: Some(crate::device_control::Timestamp::parse("2026-09-02T12:01:59Z").unwrap()),
        state: DeviceRuntimeState {
            playback: Some(PlaybackState {
                status: "playing".to_owned(),
                station_id: Some("station-rock-001".to_owned()),
                track_title: None,
            }),
            volume: Some(VolumeState {
                level,
                muted: false,
            }),
            display: None,
        },
    }
}

/// Builds an entry the way `snapshot`/`get` do: `state_freshness` always renders the
/// loaded store snapshot, while `runtime_state` receives the scope-gated projection.
fn dto(
    loaded: Option<&crate::device_control::DeviceStateSnapshot>,
    runtime_state: Option<crate::device_control::DeviceStateSnapshot>,
) -> DirectoryDeviceDto {
    DirectoryDeviceDto {
        device_id: crate::device_control::DeviceId(Uuid::new_v4()),
        device_display_name: "Living room RockCast".to_owned(),
        device_type: "rockcast".to_owned(),
        roles: vec![crate::device_control::DeviceRole::Player],
        capabilities: crate::device_control::DeviceCapabilities {
            revision: 1,
            items: Vec::new(),
        },
        presence: PresenceDto {
            status: "online",
            last_seen_at: None,
        },
        state_freshness: freshness(loaded),
        runtime_state,
        entities: Vec::new(),
        surfaces: Vec::new(),
    }
}

#[test]
fn runtime_state_round_trips_the_latest_snapshot_for_state_scoped_callers() {
    let mut snapshot = playing_snapshot(9, 62);
    snapshot.state.playback.as_mut().unwrap().track_title = Some("Artist - Track".into());
    let payload = serde_json::to_value(dto(
        Some(&snapshot),
        runtime_state_projection(Some(snapshot.clone()), true),
    ))
    .unwrap();
    assert_eq!(
        payload["runtime_state"],
        serde_json::to_value(&snapshot).unwrap(),
        "the projection must expose the stored snapshot verbatim"
    );
    assert_eq!(payload["runtime_state"]["state_revision"], 9);
    assert_eq!(
        payload["runtime_state"]["state"]["playback"]["status"],
        "playing"
    );
    assert_eq!(
        payload["runtime_state"]["state"]["playback"]["station_id"],
        "station-rock-001"
    );
    assert_eq!(
        payload["runtime_state"]["state"]["playback"]["track_title"],
        "Artist - Track"
    );
    assert_eq!(payload["runtime_state"]["state"]["volume"]["level"], 62);
    assert_eq!(payload["runtime_state"]["state"]["volume"]["muted"], false);
}

#[test]
fn runtime_state_stays_absent_without_the_state_read_scope() {
    let snapshot = playing_snapshot(9, 62);
    let payload = serde_json::to_value(dto(
        Some(&snapshot),
        runtime_state_projection(Some(snapshot.clone()), false),
    ))
    .unwrap();
    assert!(
        payload.get("runtime_state").is_none(),
        "callers without entity.state.read must not receive the runtime state"
    );
    // Freshness stays a separate, always-present directory fact.
    assert_eq!(payload["state_freshness"]["status"], "fresh");
    assert_eq!(
        payload["state_freshness"]["observed_at"],
        snapshot.observed_at.as_str()
    );
}

#[test]
fn runtime_state_stays_absent_when_the_target_never_published_state() {
    let payload = serde_json::to_value(dto(None, runtime_state_projection(None, true))).unwrap();
    assert!(
        payload.get("runtime_state").is_none(),
        "absence must be an absent field, not a null object or fabricated playback values"
    );
    assert!(!payload["runtime_state"].is_object());
    assert_eq!(payload["state_freshness"]["status"], "unknown");
}
