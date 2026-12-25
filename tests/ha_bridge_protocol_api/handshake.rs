//! Handshake, welcome, capability parsing, settings push and v1 compatibility tests.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use rockserver::{
    http::{RecordingBridgeHub, RecordingBridgeTimeouts, RecordingCapabilities},
    recording::{
        NewTrackRecording, RecordingError, RecordingOutcome, RecordingStore, TrackRecordingListItem,
    },
};
use serde_json::json;
use uuid::Uuid;

use super::{
    common::{
        FakeBridgeStore, OWNER, TOKEN, build_router, fast_hub, hello_v1, hello_v2, recording_store,
        sensor_payload, set_enabled, weather_payload,
    },
    ws::{WsClient, spawn_server},
};

struct FailingRecordingStore;

#[async_trait]
impl RecordingStore for FailingRecordingStore {
    async fn record_tracks_enabled(&self, _: Uuid) -> Result<bool, RecordingError> {
        Err(RecordingError::Database)
    }

    async fn set_record_tracks_enabled(&self, _: Uuid, _: bool) -> Result<bool, RecordingError> {
        Err(RecordingError::Database)
    }

    async fn insert_recording(
        &self,
        _: NewTrackRecording,
    ) -> Result<RecordingOutcome, RecordingError> {
        Err(RecordingError::Database)
    }

    async fn list_recordings_for_user(
        &self,
        _: Uuid,
        _: Option<&str>,
        _: usize,
        _: usize,
    ) -> Result<Vec<TrackRecordingListItem>, RecordingError> {
        Err(RecordingError::Database)
    }
}

struct HangingRecordingStore;

#[async_trait]
impl RecordingStore for HangingRecordingStore {
    async fn record_tracks_enabled(&self, _: Uuid) -> Result<bool, RecordingError> {
        std::future::pending().await
    }

    async fn set_record_tracks_enabled(&self, _: Uuid, _: bool) -> Result<bool, RecordingError> {
        Err(RecordingError::Database)
    }

    async fn insert_recording(
        &self,
        _: NewTrackRecording,
    ) -> Result<RecordingOutcome, RecordingError> {
        Err(RecordingError::Database)
    }

    async fn list_recordings_for_user(
        &self,
        _: Uuid,
        _: Option<&str>,
        _: usize,
        _: usize,
    ) -> Result<Vec<TrackRecordingListItem>, RecordingError> {
        Err(RecordingError::Database)
    }
}

#[tokio::test]
async fn v1_hello_welcome_and_sensor_weather_heartbeat_remain_compatible() {
    let bridge = FakeBridgeStore::new(OWNER, TOKEN, &["sensor.room_temperature"], "weather.home");
    let store = recording_store(OWNER);
    set_enabled(&store, OWNER, true).await;
    let hub = RecordingBridgeHub::default();
    let server = spawn_server(build_router(bridge, Some(store), hub.clone())).await;
    let (mut client, response) = WsClient::connect(server.address, TOKEN).await;
    assert!(response.starts_with("HTTP/1.1 101"));

    let welcome = hello_v1(&mut client).await;
    assert!(Uuid::parse_str(welcome["integration_id"].as_str().unwrap()).is_ok());
    assert!(Uuid::parse_str(welcome["epoch"].as_str().unwrap()).is_ok());
    assert_eq!(
        welcome["allowed_sensors"],
        json!(["sensor.room_temperature"])
    );
    assert_eq!(welcome["weather_entity"], "weather.home");
    assert_eq!(welcome["max_frame_bytes"], 65_536);
    assert_eq!(welcome["heartbeat_seconds"], 30);
    assert!(!hub.is_online(OWNER));
    assert_eq!(hub.active_capabilities(OWNER), None);

    client
        .send_json(&json!({
            "type": "integration.snapshot",
            "revision": 1,
            "sensors": [sensor_payload()],
        }))
        .await;
    assert_eq!(
        client.read_json().await,
        json!({"type": "integration.ack", "revision": 1})
    );

    client
        .send_json(&json!({
            "type": "integration.state",
            "revision": 2,
            "sensors": [sensor_payload()],
        }))
        .await;
    assert_eq!(
        client.read_json().await,
        json!({"type": "integration.ack", "revision": 2})
    );
    // Same revision is a replay acknowledgement and must not advance the cursor.
    client
        .send_json(&json!({
            "type": "integration.state",
            "revision": 2,
            "sensors": [sensor_payload()],
        }))
        .await;
    assert_eq!(
        client.read_json().await,
        json!({"type": "integration.ack", "revision": 2})
    );

    client
        .send_json(&json!({
            "type": "integration.weather",
            "revision": 3,
            "weather": weather_payload(),
        }))
        .await;
    assert_eq!(
        client.read_json().await,
        json!({"type": "integration.ack", "revision": 3})
    );

    client
        .send_json(&json!({"type": "integration.heartbeat"}))
        .await;
    assert_eq!(
        client.read_json().await,
        json!({"type": "integration.heartbeat", "revision": 3})
    );
    assert!(!hub.is_online(OWNER));
}

#[tokio::test]
async fn v2_hello_welcome_reports_recordings_capability_and_current_setting() {
    let bridge = FakeBridgeStore::new(OWNER, TOKEN, &["sensor.room_temperature"], "weather.home");
    let store = recording_store(OWNER);
    set_enabled(&store, OWNER, true).await;
    let hub = RecordingBridgeHub::default();
    let server = spawn_server(build_router(bridge, Some(store), hub.clone())).await;
    let (mut client, _) = WsClient::connect(server.address, TOKEN).await;

    let welcome = hello_v2(&mut client, &["passthrough", "ogg_transcode"]).await;
    assert_eq!(welcome["recording_enabled"], true);
    assert_eq!(
        welcome["allowed_sensors"],
        json!(["sensor.room_temperature"])
    );
    assert_eq!(welcome["weather_entity"], "weather.home");
    assert_eq!(welcome["max_frame_bytes"], 65_536);
    assert_eq!(welcome["heartbeat_seconds"], 30);
    assert_eq!(
        hub.active_capabilities(OWNER),
        Some(RecordingCapabilities {
            passthrough: true,
            ogg_transcode: true,
        })
    );

    client
        .send_json(&json!({
            "type": "integration.snapshot",
            "revision": 1,
            "sensors": [sensor_payload()],
        }))
        .await;
    assert_eq!(
        client.read_json().await,
        json!({"type": "integration.ack", "revision": 1})
    );
    client
        .send_json(&json!({"type": "integration.heartbeat"}))
        .await;
    assert_eq!(
        client.read_json().await,
        json!({"type": "integration.heartbeat", "revision": 1})
    );
}

#[tokio::test]
async fn v2_welcome_reports_false_without_store_on_error_or_on_timeout() {
    // Missing store.
    let bridge = FakeBridgeStore::new(OWNER, TOKEN, &["sensor.room_temperature"], "weather.home");
    let hub = fast_hub();
    let server = spawn_server(build_router(bridge, None, hub.clone())).await;
    let (mut client, _) = WsClient::connect(server.address, TOKEN).await;
    let welcome = hello_v2(&mut client, &["passthrough"]).await;
    assert_eq!(welcome["recording_enabled"], false);
    assert_eq!(
        hub.active_capabilities(OWNER),
        Some(RecordingCapabilities {
            passthrough: true,
            ogg_transcode: false,
        })
    );

    // Failing store.
    let bridge = FakeBridgeStore::new(OWNER, TOKEN, &["sensor.room_temperature"], "weather.home");
    let failing_hub = fast_hub();
    let server = spawn_server(build_router(
        bridge,
        Some(Arc::new(FailingRecordingStore)),
        failing_hub.clone(),
    ))
    .await;
    let (mut client, _) = WsClient::connect(server.address, TOKEN).await;
    let welcome = hello_v2(&mut client, &[]).await;
    assert_eq!(welcome["recording_enabled"], false);
    assert_eq!(
        failing_hub.active_capabilities(OWNER),
        Some(RecordingCapabilities::default())
    );

    // Hanging store must not block welcome indefinitely.
    let bridge = FakeBridgeStore::new(OWNER, TOKEN, &["sensor.room_temperature"], "weather.home");
    let server = spawn_server(build_router(
        bridge,
        Some(Arc::new(HangingRecordingStore)),
        fast_hub(),
    ))
    .await;
    let (mut client, _) = WsClient::connect(server.address, TOKEN).await;
    let welcome = tokio::time::timeout(Duration::from_secs(1), hello_v2(&mut client, &[]))
        .await
        .expect("welcome must not wait indefinitely for a hanging store");
    assert_eq!(welcome["recording_enabled"], false);
}

#[tokio::test]
async fn hello_rejects_invalid_capability_lists_versions_and_extra_fields() {
    let bridge = FakeBridgeStore::new(OWNER, TOKEN, &["sensor.room_temperature"], "weather.home");
    let hub = RecordingBridgeHub::default();
    let server = spawn_server(build_router(bridge, None, hub.clone())).await;

    let invalid_payloads = [
        json!({"type": "integration.hello", "protocol_version": 1, "recording_capabilities": []}),
        json!({"type": "integration.hello", "protocol_version": 1, "recording_capabilities": null}),
        json!({"type": "integration.hello", "protocol_version": 2}),
        json!({"type": "integration.hello", "protocol_version": 2, "recording_capabilities": null}),
        json!({"type": "integration.hello", "protocol_version": 2, "recording_capabilities": ["flac"]}),
        json!({"type": "integration.hello", "protocol_version": 2, "recording_capabilities": ["x".repeat(33)]}),
        json!({"type": "integration.hello", "protocol_version": 2, "recording_capabilities": ["passthrough", "passthrough"]}),
        json!({"type": "integration.hello", "protocol_version": 2, "recording_capabilities": ["passthrough", "ogg_transcode", "passthrough"]}),
        json!({"type": "integration.hello", "protocol_version": 3}),
    ];
    for payload in invalid_payloads {
        let (mut client, _) = WsClient::connect(server.address, TOKEN).await;
        client.send_json(&payload).await;
        let (code, reason) = client.read_close().await;
        assert_eq!(code, Some(1008), "payload: {payload}");
        assert_eq!(reason, "invalid_sequence_or_payload");
        assert!(!hub.is_online(OWNER));
    }

    // Unknown field fails strict serde decoding before handshake validation.
    let (mut client, _) = WsClient::connect(server.address, TOKEN).await;
    client
        .send_json(&json!({
            "type": "integration.hello",
            "protocol_version": 2,
            "recording_capabilities": [],
            "unexpected": true,
        }))
        .await;
    let (code, reason) = client.read_close().await;
    assert_eq!(code, Some(1007));
    assert_eq!(reason, "invalid_message");

    // Empty capability list is valid and still registers the v2 bridge.
    let (mut client, _) = WsClient::connect(server.address, TOKEN).await;
    let welcome = hello_v2(&mut client, &[]).await;
    assert_eq!(welcome["protocol_version"], 2);
    assert_eq!(
        hub.active_capabilities(OWNER),
        Some(RecordingCapabilities::default())
    );
    // A second hello on the same socket is an invalid sequence.
    client
        .send_json(&json!({"type": "integration.hello", "protocol_version": 2, "recording_capabilities": []}))
        .await;
    let (code, reason) = client.read_close().await;
    assert_eq!(code, Some(1008));
    assert_eq!(reason, "invalid_sequence_or_payload");
}

#[tokio::test]
async fn recording_settings_push_targets_active_bridge_and_reconnect_reads_store() {
    let bridge = FakeBridgeStore::new(OWNER, TOKEN, &["sensor.room_temperature"], "weather.home");
    let store = recording_store(OWNER);
    let hub = RecordingBridgeHub::default();
    let server = spawn_server(build_router(bridge, Some(store.clone()), hub.clone())).await;

    assert!(
        !hub.push_settings(OWNER, true),
        "no active bridge to push to"
    );

    let (mut client, _) = WsClient::connect(server.address, TOKEN).await;
    let welcome = hello_v2(&mut client, &["passthrough"]).await;
    assert_eq!(welcome["recording_enabled"], false);

    set_enabled(&store, OWNER, true).await;
    assert!(hub.push_settings(OWNER, true));
    assert_eq!(
        client.read_json().await,
        json!({"type": "recording.settings", "enabled": true})
    );
    set_enabled(&store, OWNER, false).await;
    assert!(hub.push_settings(OWNER, false));
    assert_eq!(
        client.read_json().await,
        json!({"type": "recording.settings", "enabled": false})
    );

    // Disconnect and change the stored setting; reconnect gets the current value.
    client.close().await;
    drop(client);
    for _ in 0..50 {
        if !hub.is_online(OWNER) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(!hub.is_online(OWNER));
    set_enabled(&store, OWNER, true).await;
    assert!(
        !hub.push_settings(OWNER, true),
        "disconnected bridge is not pushed"
    );

    let (mut client, _) = WsClient::connect(server.address, TOKEN).await;
    let welcome = hello_v2(&mut client, &["passthrough"]).await;
    assert_eq!(welcome["recording_enabled"], true);
}

#[tokio::test]
async fn configurable_timeouts_hub_starts_offline() {
    let hub = RecordingBridgeHub::with_timeouts(RecordingBridgeTimeouts::default());
    assert!(!hub.is_online(OWNER));
    assert!(!hub.push_settings(OWNER, true));
    assert!(!hub.disconnect_owner(OWNER));
}
