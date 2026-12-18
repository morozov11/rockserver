//! Cross-fixture flow assertions for device-control golden protocol fixtures.

use serde_json::json;

use crate::common::{fixture_at, load_fixture};

/// Checks state, manifest, device-state, and entity-state revision consistency.
pub(super) fn assert_revision_flows() {
    let full = load_fixture("esp32-state-full-client.json");
    let delta = load_fixture("esp32-state-delta-client.json");
    assert_eq!(
        fixture_at(&delta, "/payload/delta/base_revision"),
        fixture_at(&full, "/payload/snapshot/state_revision")
    );
    assert_eq!(
        fixture_at(&delta, "/payload/delta/state_revision").as_i64(),
        fixture_at(&delta, "/payload/delta/base_revision")
            .as_i64()
            .map(|revision| revision + 1)
    );
    assert!(
        fixture_at(
            &load_fixture("stale-manifest-client.json"),
            "/payload/manifest/manifest_revision"
        )
        .as_i64()
            < fixture_at(
                &load_fixture("esp32-manifest-client.json"),
                "/payload/manifest/manifest_revision"
            )
            .as_i64(),
        "stale fixture must carry a lower manifest revision"
    );
    assert!(
        fixture_at(
            &load_fixture("stale-device-state-client.json"),
            "/payload/snapshot/state_revision"
        )
        .as_i64()
            < fixture_at(&full, "/payload/snapshot/state_revision").as_i64(),
        "stale device-state fixture must carry a lower revision"
    );
    assert!(
        fixture_at(
            &load_fixture("stale-entity-state-client.json"),
            "/payload/state/entity_revision"
        )
        .as_i64()
            < fixture_at(
                &load_fixture("esp32-temperature-state-client.json"),
                "/payload/state/entity_revision"
            )
            .as_i64(),
        "stale entity-state fixture must carry a lower revision"
    );
}

/// Verifies station command lifecycle fixtures share one command id and terminal shape.
pub(super) fn assert_command_flow_correlation() {
    let command = load_fixture("station-command-server.json");
    let command_id = fixture_at(&command, "/payload/command_id");
    assert!(
        fixture_at(&command, "/payload/target/device_id").is_string(),
        "commands need an explicit target"
    );
    for file in [
        "station-command-received-server.json",
        "station-command-accepted-rockcast.json",
        "station-command-succeeded-rockcast.json",
        "duplicate-command-received-server.json",
        "duplicate-command-result-server.json",
    ] {
        assert_eq!(
            fixture_at(&load_fixture(file), "/payload/command_id"),
            command_id,
            "{file} must correlate to the station command"
        );
    }
    assert_eq!(
        fixture_at(
            &load_fixture("station-command-received-server.json"),
            "/payload/duplicate"
        ),
        false
    );
    assert_eq!(
        fixture_at(
            &load_fixture("duplicate-command-received-server.json"),
            "/payload/duplicate"
        ),
        true
    );
    assert_eq!(
        fixture_at(
            &load_fixture("station-command-succeeded-rockcast.json"),
            "/payload/status"
        ),
        "succeeded"
    );
    assert_eq!(
        fixture_at(
            &load_fixture("station-command-succeeded-rockcast.json"),
            "/payload/error"
        ),
        &serde_json::Value::Null
    );
    assert_eq!(
        fixture_at(
            &load_fixture("duplicate-command-result-server.json"),
            "/payload/completed_at"
        ),
        fixture_at(
            &load_fixture("station-command-succeeded-rockcast.json"),
            "/payload/completed_at"
        )
    );
    assert_eq!(
        fixture_at(
            &load_fixture("station-command-failed-rockcast.json"),
            "/payload/status"
        ),
        "failed"
    );
    assert!(
        fixture_at(
            &load_fixture("station-command-failed-rockcast.json"),
            "/payload/error"
        )
        .is_object()
    );
}

/// Verifies each error fixture replies to its request with the expected error code.
pub(super) fn assert_error_replies_and_semantic_rejection() {
    for (request, reply, code) in [
        (
            "unknown-command-client.json",
            "unknown-command-error-server.json",
            "unsupported_command",
        ),
        (
            "stale-manifest-client.json",
            "stale-manifest-error-server.json",
            "stale_revision",
        ),
        (
            "stale-device-state-client.json",
            "stale-device-state-error-server.json",
            "stale_revision",
        ),
        (
            "stale-entity-state-client.json",
            "stale-entity-state-error-server.json",
            "stale_revision",
        ),
        (
            "invalid-sensor-unit-value-client.json",
            "invalid-sensor-unit-value-error-server.json",
            "invalid_payload",
        ),
        (
            "offline-target-command-client.json",
            "offline-target-error-server.json",
            "target_offline",
        ),
        (
            "missing-surface-command-server.json",
            "missing-surface-error-server.json",
            "capability_not_supported",
        ),
    ] {
        let request_fixture = load_fixture(request);
        let request_message_id = fixture_at(&request_fixture, "/message_id");
        let error = load_fixture(reply);
        assert_eq!(
            fixture_at(&error, "/payload/in_reply_to_message_id"),
            request_message_id,
            "{reply} must reply to {request}"
        );
        assert_eq!(
            fixture_at(&error, "/payload/error/code"),
            code,
            "{reply} must report {code}"
        );
    }
    let invalid_sensor = load_fixture("invalid-sensor-unit-value-client.json");
    assert_eq!(fixture_at(&invalid_sensor, "/payload/state/unit"), "°C");
    assert!(
        fixture_at(&invalid_sensor, "/payload/state/value").is_string(),
        "the invalid unit/value fixture must require semantic rejection"
    );
}

/// Verifies registration and HA directory projections omit caller-asserted identity.
pub(super) fn assert_registration_and_ha_projections() {
    let registration = load_fixture("rockcast-register-client.json");
    for forbidden in [
        "user_id",
        "device_id",
        "actor",
        "device_secret",
        "access_token",
    ] {
        assert!(
            registration["payload"].get(forbidden).is_none(),
            "registration must not assert {forbidden}"
        );
    }
    let ha = load_fixture("ha-normalized-entity-directory-entry.json");
    assert!(
        ha.get("device_id").is_none() && ha.get("provider_native_id").is_none(),
        "HA projection must not masquerade as a paired device or expose provider IDs"
    );
}

/// Verifies the device dashboard subscribe, revisioned snapshot, and unchanged fixtures agree.
pub(super) fn assert_dashboard_delivery_flow() {
    let subscribe = load_fixture("dashboard-subscribe-client.json");
    assert!(
        subscribe["payload"].get("if_none_match").is_none(),
        "the initial subscription fixture starts without a prior validator"
    );
    let snapshot = load_fixture("dashboard-snapshot-server.json");
    let unchanged = load_fixture("dashboard-unchanged-server.json");
    assert_eq!(
        fixture_at(&snapshot, "/payload/etag"),
        fixture_at(&unchanged, "/payload/etag"),
        "unchanged acknowledgements must repeat the accepted strong ETag"
    );
    assert_eq!(
        fixture_at(&snapshot, "/payload/revision"),
        fixture_at(&unchanged, "/payload/revision"),
        "unchanged acknowledgements must repeat the accepted revision"
    );
    assert!(fixture_at(&snapshot, "/payload/revision").as_i64().unwrap() >= 1);
    assert!(
        unchanged["payload"].get("snapshot").is_none(),
        "unchanged acknowledgements must not carry a snapshot body"
    );
    assert!(
        snapshot
            .pointer("/payload/snapshot/version")
            .and_then(serde_json::Value::as_i64)
            == Some(rockserver::dashboard::DASHBOARD_VERSION.into()),
        "device snapshot fixture must carry the current dashboard contract version"
    );
}

/// Verifies the owner-scoped runtime_state projection in directory snapshot and upsert fixtures.
pub(super) fn assert_runtime_state_directory_projection() {
    // RS-8: the owner-scoped runtime_state projection rides the ordinary directory snapshot
    // and upsert. A target without published state keeps the field absent, and a later
    // upsert carries a strictly higher device state revision than the earlier snapshot.
    let directory_snapshot = load_fixture("directory-snapshot-server.json");
    let devices = directory_snapshot
        .pointer("/payload/directory/devices")
        .and_then(serde_json::Value::as_array)
        .expect("directory snapshot fixture must list devices");
    let rockcast = devices
        .iter()
        .find(|device| {
            device["device_type"] == json!("rockcast") && device["runtime_state"].is_object()
        })
        .expect("one entry must demonstrate the runtime_state projection");
    assert!(
        devices
            .iter()
            .any(|device| device.get("runtime_state").is_none()),
        "one entry must demonstrate absent runtime_state for a target without published state"
    );
    let upsert = load_fixture("directory-upsert-server.json");
    assert_eq!(
        upsert.pointer("/payload/device/device_id"),
        rockcast.get("device_id"),
        "the upsert fixture must project the same device as the snapshot fixture"
    );
    assert!(
        upsert
            .pointer("/payload/device/runtime_state/state_revision")
            .and_then(serde_json::Value::as_i64)
            .expect("upsert runtime_state must be revisioned")
            > rockcast
                .pointer("/runtime_state/state_revision")
                .and_then(serde_json::Value::as_i64)
                .expect("snapshot runtime_state must be revisioned"),
        "the upsert must advance the device's monotonic state_revision over the snapshot"
    );
}
