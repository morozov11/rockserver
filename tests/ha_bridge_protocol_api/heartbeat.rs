//! Heartbeat capability update (v2) and strict rejection rules (v1/v2).

use std::time::Duration;

use rockserver::{
    http::RecordingCapabilities,
    recording::{OutputFormat, SourceCodec},
};
use serde_json::{Value, json};
use uuid::Uuid;

use super::{
    common::{
        FakeBridgeStore, OWNER, TOKEN, build_router, connect_capable, heartbeat_barrier, hello_v1,
        hello_v2, passthrough_start, snapshot_and_ack, started, transcode_start,
    },
    ws::{WsClient, spawn_server},
};

async fn wait_offline(hub: &rockserver::http::RecordingBridgeHub) {
    for _ in 0..100 {
        if !hub.is_online(OWNER) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(!hub.is_online(OWNER));
}

#[tokio::test]
async fn v2_heartbeat_updates_capabilities_and_omission_keeps_current() {
    let (_server, mut client, hub) = connect_capable(&["passthrough"]).await;
    snapshot_and_ack(&mut client).await;
    assert_eq!(
        hub.active_capabilities(OWNER),
        Some(RecordingCapabilities {
            passthrough: true,
            ogg_transcode: false,
        })
    );

    let reply = heartbeat_barrier(&mut client).await;
    assert_eq!(
        reply,
        json!({"type": "integration.heartbeat", "revision": 1})
    );
    assert_eq!(
        hub.active_capabilities(OWNER),
        Some(RecordingCapabilities {
            passthrough: true,
            ogg_transcode: false,
        })
    );

    client
        .send_json(&json!({
            "type": "integration.heartbeat",
            "recording_capabilities": ["passthrough", "ogg_transcode"],
        }))
        .await;
    assert_eq!(
        client.read_json().await,
        json!({"type": "integration.heartbeat", "revision": 1})
    );
    assert_eq!(
        hub.active_capabilities(OWNER),
        Some(RecordingCapabilities {
            passthrough: true,
            ogg_transcode: true,
        })
    );

    // Updated capabilities apply to future recording starts.
    let transcoded = transcode_start(
        Uuid::new_v4(),
        "recordings/s/after-update.mp3",
        SourceCodec::Vorbis,
    );
    let mut recording = started(hub.start_recording(OWNER, transcoded));
    let start = client.read_json().await;
    assert_eq!(start["type"], "recording.start");
    recording.discard("user_cancelled").unwrap();
    let discard = client.read_json().await;
    assert_eq!(discard["type"], "recording.discard");

    client
        .send_json(&json!({
            "type": "integration.heartbeat",
            "recording_capabilities": ["passthrough"],
        }))
        .await;
    assert_eq!(
        client.read_json().await,
        json!({"type": "integration.heartbeat", "revision": 1})
    );
    assert_eq!(
        hub.active_capabilities(OWNER),
        Some(RecordingCapabilities {
            passthrough: true,
            ogg_transcode: false,
        })
    );
    assert_eq!(
        hub.start_recording(
            OWNER,
            transcode_start(
                Uuid::new_v4(),
                "recordings/s/no-transcode.mp3",
                SourceCodec::Opus,
            ),
        )
        .unwrap_err(),
        rockserver::http::RecordingBridgeError::CapabilityMissing
    );

    client
        .send_json(&json!({
            "type": "integration.heartbeat",
            "recording_capabilities": [],
        }))
        .await;
    let reply = client.read_json().await;
    assert_eq!(reply["type"], "integration.heartbeat");
    assert_eq!(reply["revision"], 1);
    assert_eq!(
        hub.active_capabilities(OWNER),
        Some(RecordingCapabilities::default())
    );
    assert_eq!(
        hub.start_recording(
            OWNER,
            passthrough_start(
                Uuid::new_v4(),
                "recordings/s/no-cap.mp3",
                SourceCodec::Mp3,
                OutputFormat::Mp3,
                128_000,
            ),
        )
        .unwrap_err(),
        rockserver::http::RecordingBridgeError::CapabilityMissing
    );
}

#[tokio::test]
async fn v2_heartbeat_rejects_null_invalid_and_overlong_capabilities() {
    let bridge = FakeBridgeStore::new(OWNER, TOKEN, &["sensor.room_temperature"], "weather.home");
    let hub = rockserver::http::RecordingBridgeHub::default();
    let server = spawn_server(build_router(bridge, None, hub.clone())).await;
    let invalid: Vec<Value> = vec![
        json!(null),
        json!(["flac"]),
        json!(["passthrough", "passthrough"]),
        json!(["passthrough", "ogg_transcode", "passthrough"]),
        json!(["x".repeat(33)]),
    ];
    for capabilities in invalid {
        let (mut client, _) = WsClient::connect(server.address, TOKEN).await;
        hello_v2(&mut client, &["passthrough"]).await;
        snapshot_and_ack(&mut client).await;
        client
            .send_json(&json!({
                "type": "integration.heartbeat",
                "recording_capabilities": capabilities,
            }))
            .await;
        let (code, reason) = client.read_close().await;
        assert_eq!(code, Some(1008), "capabilities: {capabilities}");
        assert_eq!(reason, "invalid_sequence_or_payload");
        wait_offline(&hub).await;
    }

    let (mut client, _) = WsClient::connect(server.address, TOKEN).await;
    hello_v2(&mut client, &["passthrough"]).await;
    snapshot_and_ack(&mut client).await;
    client
        .send_json(&json!({
            "type": "integration.heartbeat",
            "recording_capabilities": [],
            "extra": true,
        }))
        .await;
    let (code, reason) = client.read_close().await;
    assert_eq!(code, Some(1007));
    assert_eq!(reason, "invalid_message");
}

#[tokio::test]
async fn v1_heartbeat_has_no_capability_field_and_rejects_presence() {
    let bridge = FakeBridgeStore::new(OWNER, TOKEN, &["sensor.room_temperature"], "weather.home");
    let hub = rockserver::http::RecordingBridgeHub::default();
    let server = spawn_server(build_router(bridge, None, hub.clone())).await;

    let (mut client, _) = WsClient::connect(server.address, TOKEN).await;
    hello_v1(&mut client).await;
    snapshot_and_ack(&mut client).await;
    let reply = heartbeat_barrier(&mut client).await;
    assert_eq!(
        reply,
        json!({"type": "integration.heartbeat", "revision": 1})
    );

    for capabilities in [json!(null), json!([]), json!(["passthrough"])] {
        let (mut client, _) = WsClient::connect(server.address, TOKEN).await;
        hello_v1(&mut client).await;
        snapshot_and_ack(&mut client).await;
        client
            .send_json(&json!({
                "type": "integration.heartbeat",
                "recording_capabilities": capabilities,
            }))
            .await;
        let (code, reason) = client.read_close().await;
        assert_eq!(code, Some(1008), "capabilities: {capabilities}");
        assert_eq!(reason, "invalid_sequence_or_payload");
    }

    let (mut client, _) = WsClient::connect(server.address, TOKEN).await;
    hello_v1(&mut client).await;
    snapshot_and_ack(&mut client).await;
    client
        .send_json(&json!({
            "type": "integration.heartbeat",
            "unexpected": true,
        }))
        .await;
    let (code, reason) = client.read_close().await;
    assert_eq!(code, Some(1007));
    assert_eq!(reason, "invalid_message");
}
