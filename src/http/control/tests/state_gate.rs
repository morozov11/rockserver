//! Full-state admission gate and snapshot projection tests.

use uuid::Uuid;

use super::*;
use crate::device_control::{
    DeviceRole, DeviceRuntimeState, DeviceStateSnapshot, PlaybackState, Timestamp,
};

#[test]
fn controller_only_connections_do_not_require_a_runtime_snapshot() {
    assert!(!requires_full_state(&[DeviceRole::Controller]));
    assert!(requires_full_state(&[DeviceRole::Player]));
    assert!(requires_full_state(&[
        DeviceRole::Controller,
        DeviceRole::Player
    ]));
}

#[test]
fn stale_persisted_full_snapshot_is_a_valid_reconnect_handshake() {
    assert!(accepted_full_snapshot(Ok(
        crate::device_control::StoreOutcome::Stale
    )));
}

/// Builds a single-revision runtime snapshot with the given playback status.
fn runtime_snapshot(state_revision: u64, status: &str) -> DeviceStateSnapshot {
    DeviceStateSnapshot {
        state_revision,
        observed_at: Timestamp::parse("2026-09-03T00:00:00Z").unwrap(),
        received_at: None,
        state: DeviceRuntimeState {
            playback: Some(PlaybackState {
                status: status.into(),
                station_id: None,
                track_title: None,
            }),
            volume: None,
            display: None,
        },
    }
}

#[test]
fn full_state_replay_is_idempotent_and_forward_revision_resyncs() {
    let hub = StateHub::default();
    let user = Uuid::new_v4();
    let device = Uuid::new_v4();
    let snapshot = runtime_snapshot(1, "idle");
    assert_eq!(
        accept_snapshot(&hub, user, device, snapshot.clone()),
        RevisionOrder::Next
    );
    assert_eq!(
        accept_snapshot(&hub, user, device, snapshot.clone()),
        RevisionOrder::Replay
    );
    let forward = DeviceStateSnapshot {
        state_revision: 3,
        ..snapshot.clone()
    };
    assert_eq!(
        accept_snapshot(&hub, user, device, forward),
        RevisionOrder::Next
    );
    assert_eq!(
        hub.device_state(user, DeviceId(device))
            .expect("forward resync is published")
            .state_revision,
        3
    );
    let stale = DeviceStateSnapshot {
        state_revision: 2,
        ..snapshot.clone()
    };
    assert_eq!(
        accept_snapshot(&hub, user, device, stale),
        RevisionOrder::Stale
    );
    assert_eq!(
        hub.device_state(user, DeviceId(device))
            .expect("a stale revision never resurrects the directory projection")
            .state_revision,
        3
    );
    let conflict = runtime_snapshot(3, "playing");
    assert_eq!(
        accept_snapshot(&hub, user, device, conflict),
        RevisionOrder::Conflict
    );
    assert_eq!(
        hub.device_state(user, DeviceId(device))
            .expect("a conflicting revision never mutates the directory projection")
            .state_revision,
        3
    );
}
