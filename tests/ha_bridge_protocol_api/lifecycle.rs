//! Bridge lifecycle cleanup, replacement, revocation and timeout tests.

use std::time::Duration;

use rockserver::{
    http::{RecordingBridgeError, RecordingCapabilities},
    recording::{OutputFormat, SourceCodec},
};
use serde_json::json;
use uuid::Uuid;

use super::{
    common::{
        FakeBridgeStore, OWNER, TOKEN, assert_discard, build_router, connect_capable,
        connect_with_hub, fast_hub, hello_v2, passthrough_start, recording_store, set_enabled, sha,
        sha_hex, started,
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
    assert!(!hub.is_online(OWNER), "bridge registration was not removed");
}

fn valid_passthrough(id: Uuid) -> rockserver::http::RecordingStartSpec {
    passthrough_start(
        id,
        &format!("recordings/station/life-{id}.mp3"),
        SourceCodec::Mp3,
        OutputFormat::Mp3,
        128_000,
    )
}

/// Sends chunk + finish and reads both frames so `wait_ready` can block on a pending slot.
async fn finish_to_wait(client: &mut WsClient, recording: &mut rockserver::http::BridgeRecording) {
    recording.send_chunk(b"x").unwrap();
    let _ = client.read_binary().await;
    recording.finish(30_000, Some(1), Some(sha(1))).unwrap();
    let finish = client.read_json().await;
    assert_eq!(finish["type"], "recording.finish");
}

#[tokio::test]
async fn replacement_closes_old_bridge_and_fails_its_pending_recordings() {
    let bridge = FakeBridgeStore::new(OWNER, TOKEN, &["sensor.room_temperature"], "weather.home");
    let store = recording_store(OWNER);
    set_enabled(&store, OWNER, true).await;
    let hub = fast_hub();
    let server = spawn_server(build_router(bridge, Some(store), hub.clone())).await;

    let (mut old_client, _) = WsClient::connect(server.address, TOKEN).await;
    hello_v2(&mut old_client, &["passthrough"]).await;
    let mut pending = started(hub.start_recording(OWNER, valid_passthrough(Uuid::new_v4())));
    let start = old_client.read_json().await;
    assert_eq!(start["type"], "recording.start");
    finish_to_wait(&mut old_client, &mut pending).await;

    let (mut new_client, _) = WsClient::connect(server.address, TOKEN).await;
    hello_v2(&mut new_client, &["ogg_transcode"]).await;
    let (code, reason) = old_client.read_close().await;
    assert_eq!(code, Some(1008));
    assert_eq!(reason, "stale_session");

    assert_eq!(
        pending.wait_ready().await,
        Err(RecordingBridgeError::Disconnected)
    );
    assert!(hub.is_online(OWNER));
    assert_eq!(
        hub.active_capabilities(OWNER),
        Some(RecordingCapabilities {
            passthrough: false,
            ogg_transcode: true,
        })
    );
    assert!(hub.push_settings(OWNER, true));
    assert_eq!(
        new_client.read_json().await,
        json!({"type": "recording.settings", "enabled": true})
    );
    assert_eq!(
        hub.start_recording(OWNER, valid_passthrough(Uuid::new_v4()))
            .err(),
        Some(RecordingBridgeError::CapabilityMissing),
        "replacement capabilities are authoritative"
    );
}

#[tokio::test]
async fn disconnect_owner_closes_bridge_and_fails_pending_recordings() {
    let (_server, mut client, hub) = connect_capable(&["passthrough"]).await;
    let mut pending = started(hub.start_recording(OWNER, valid_passthrough(Uuid::new_v4())));
    let start = client.read_json().await;
    assert_eq!(start["type"], "recording.start");
    finish_to_wait(&mut client, &mut pending).await;

    assert!(hub.disconnect_owner(OWNER));
    let (code, reason) = client.read_close().await;
    assert_eq!(code, Some(1008));
    assert_eq!(reason, "stale_session");
    assert_eq!(
        pending.wait_ready().await,
        Err(RecordingBridgeError::Disconnected)
    );
    assert!(!hub.is_online(OWNER));
    assert!(!hub.disconnect_owner(OWNER));
    assert!(!hub.push_settings(OWNER, true));
}

#[tokio::test]
async fn stale_epoch_heartbeat_closes_bridge_and_cleans_registry() {
    let bridge = FakeBridgeStore::new(OWNER, TOKEN, &["sensor.room_temperature"], "weather.home");
    let store = recording_store(OWNER);
    set_enabled(&store, OWNER, true).await;
    let hub = fast_hub();
    let server = spawn_server(build_router(bridge.clone(), Some(store), hub.clone())).await;
    let (mut client, _) = WsClient::connect(server.address, TOKEN).await;
    hello_v2(&mut client, &["passthrough"]).await;

    client
        .send_json(&json!({
            "type": "integration.snapshot",
            "revision": 1,
            "sensors": [],
        }))
        .await;
    assert_eq!(
        client.read_json().await,
        json!({"type": "integration.ack", "revision": 1})
    );
    let mut pending = started(hub.start_recording(OWNER, valid_passthrough(Uuid::new_v4())));
    let start = client.read_json().await;
    assert_eq!(start["type"], "recording.start");
    finish_to_wait(&mut client, &mut pending).await;

    bridge.rotate_epoch(OWNER);
    client
        .send_json(&json!({"type": "integration.heartbeat"}))
        .await;
    let (code, reason) = client.read_close().await;
    assert_eq!(code, Some(1008));
    assert_eq!(reason, "stale_session");
    assert_eq!(
        pending.wait_ready().await,
        Err(RecordingBridgeError::Disconnected)
    );
    wait_offline(&hub).await;
}

#[tokio::test]
async fn ready_timeout_discards_recording_and_frees_the_slot() {
    let hub = fast_hub();
    let (_server, mut client) = connect_with_hub(hub.clone(), &["passthrough"]).await;
    let id = Uuid::new_v4();
    let mut recording = started(hub.start_recording(OWNER, valid_passthrough(id)));
    let _ = client.read_json().await;
    recording.finish(30_000, Some(10), Some(sha(0x51))).unwrap();
    let _ = client.read_json().await;

    assert_eq!(
        recording.wait_ready().await,
        Err(RecordingBridgeError::Timeout)
    );
    assert_discard(&mut client, id, "timeout").await;
    assert_eq!(
        recording.commit().await,
        Err(RecordingBridgeError::InvalidState)
    );

    // The aborted slot no longer counts against the bridge limit.
    let second_id = Uuid::new_v4();
    let second = started(hub.start_recording(OWNER, valid_passthrough(second_id)));
    let start = client.read_json().await;
    assert_eq!(start["recording_id"], second_id.to_string());
    drop(second);
    assert_discard(&mut client, second_id, "interrupted").await;
}

#[tokio::test]
async fn commit_timeout_discards_and_returns_timeout() {
    let hub = fast_hub();
    let (_server, mut client) = connect_with_hub(hub.clone(), &["passthrough"]).await;
    let id = Uuid::new_v4();
    let mut recording = started(hub.start_recording(OWNER, valid_passthrough(id)));
    let _ = client.read_json().await;
    let expected_sha = sha(0x52);
    recording
        .finish(30_000, Some(10), Some(expected_sha))
        .unwrap();
    let _ = client.read_json().await;
    client
        .send_json(&json!({
            "type": "recording.ready",
            "recording_id": id.to_string(),
            "byte_size": 10,
            "sha256": sha_hex(&expected_sha),
            "duration_ms": 30_000,
        }))
        .await;
    recording.wait_ready().await.unwrap();

    assert_eq!(recording.commit().await, Err(RecordingBridgeError::Timeout));
    let commit = client.read_json().await;
    assert_eq!(commit["type"], "recording.commit");
    assert_eq!(commit["recording_id"], id.to_string());
    assert_discard(&mut client, id, "timeout").await;
}

#[tokio::test]
async fn transport_loss_fails_pending_waiter_and_cleans_registry() {
    let (_server, mut client, hub) = connect_capable(&["passthrough"]).await;
    let mut pending = started(hub.start_recording(OWNER, valid_passthrough(Uuid::new_v4())));
    let start = client.read_json().await;
    assert_eq!(start["type"], "recording.start");
    finish_to_wait(&mut client, &mut pending).await;

    drop(client);
    assert_eq!(
        pending.wait_ready().await,
        Err(RecordingBridgeError::Disconnected)
    );
    wait_offline(&hub).await;
}
