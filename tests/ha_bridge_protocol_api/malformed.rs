//! Malformed and semantically invalid bridge frames close with bounded reasons.

use std::{net::SocketAddr, time::Duration};

use rockserver::http::RecordingBridgeHub;
use serde_json::{Value, json};
use uuid::Uuid;

use super::{
    common::{FakeBridgeStore, OWNER, TOKEN, build_router, fast_hub, hello_v2, sha, sha_hex},
    ws::{WsClient, spawn_server},
};

const BINARY_MARKER: &[u8] = b"binary bridge frame";

async fn wait_offline(hub: &RecordingBridgeHub) {
    for _ in 0..100 {
        if !hub.is_online(OWNER) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(!hub.is_online(OWNER), "bridge registration was not removed");
}

async fn authenticated_v2(address: SocketAddr) -> WsClient {
    let (mut client, _) = WsClient::connect(address, TOKEN).await;
    hello_v2(&mut client, &["passthrough"]).await;
    client
}

async fn assert_closed(client: &mut WsClient, hub: &RecordingBridgeHub, code: u16, reason: &str) {
    let (actual_code, actual_reason) = client.read_close().await;
    assert_eq!(actual_code, Some(code));
    assert_eq!(actual_reason, reason);
    wait_offline(hub).await;
}

#[tokio::test]
async fn malformed_json_unknown_types_and_binary_frames_close_with_bounded_reasons() {
    let bridge = FakeBridgeStore::new(OWNER, TOKEN, &["sensor.room_temperature"], "weather.home");
    let hub = fast_hub();
    let server = spawn_server(build_router(bridge, None, hub.clone())).await;

    let mut client = authenticated_v2(server.address).await;
    client.send_text("not json").await;
    assert_closed(&mut client, &hub, 1007, "invalid_message").await;

    let mut client = authenticated_v2(server.address).await;
    client
        .send_json(&json!({"type": "unknown.frame", "value": 1}))
        .await;
    assert_closed(&mut client, &hub, 1007, "invalid_message").await;

    let mut client = authenticated_v2(server.address).await;
    client.send_binary(BINARY_MARKER).await;
    assert_closed(&mut client, &hub, 1003, "unsupported_data").await;

    let mut client = authenticated_v2(server.address).await;
    client.send_text(&"x".repeat(65_537)).await;
    assert_closed(&mut client, &hub, 1009, "frame_too_large").await;
}

#[tokio::test]
async fn invalid_ready_and_error_field_values_close_with_invalid_sequence_reason() {
    let bridge = FakeBridgeStore::new(OWNER, TOKEN, &["sensor.room_temperature"], "weather.home");
    let hub = fast_hub();
    let server = spawn_server(build_router(bridge, None, hub.clone())).await;

    let cases: Vec<Value> = vec![
        json!({
            "type": "recording.ready",
            "recording_id": Uuid::new_v4().to_string(),
            "byte_size": 10,
            "sha256": "z".repeat(64),
            "duration_ms": 30_000,
        }),
        json!({
            "type": "recording.ready",
            "recording_id": Uuid::new_v4().to_string(),
            "byte_size": 10,
            "sha256": "a".repeat(63),
            "duration_ms": 30_000,
        }),
        json!({
            "type": "recording.ready",
            "recording_id": Uuid::new_v4().to_string(),
            "byte_size": 0,
            "sha256": sha_hex(&sha(1)),
            "duration_ms": 30_000,
        }),
        json!({
            "type": "recording.ready",
            "recording_id": Uuid::new_v4().to_string(),
            "byte_size": 10,
            "sha256": sha_hex(&sha(1)),
            "duration_ms": 0,
        }),
        json!({
            "type": "recording.ready",
            "recording_id": Uuid::new_v4().to_string(),
            "byte_size": 10,
            "sha256": sha_hex(&sha(1)),
            "duration_ms": 999_999_999_999_i64,
        }),
        json!({
            "type": "recording.ready",
            "recording_id": Uuid::new_v4().to_string(),
            "byte_size": 1024_i64 * 1024 * 1024 + 1,
            "sha256": sha_hex(&sha(1)),
            "duration_ms": 30_000,
        }),
        json!({
            "type": "recording.ready",
            "recording_id": Uuid::new_v4().to_string(),
            "byte_size": -1,
            "sha256": sha_hex(&sha(1)),
            "duration_ms": 30_000,
        }),
        json!({
            "type": "recording.ready",
            "recording_id": Uuid::new_v4().to_string(),
            "byte_size": 10,
            "sha256": sha_hex(&sha(1)),
            "duration_ms": 86_400_001_i64,
        }),
        json!({
            "type": "recording.ready",
            "recording_id": Uuid::new_v4().to_string(),
            "byte_size": 10,
            "sha256": sha_hex(&sha(1)),
            "duration_ms": -1,
        }),
        json!({
            "type": "recording.error",
            "recording_id": Uuid::new_v4().to_string(),
            "code": "NOT A CODE!",
        }),
        json!({
            "type": "recording.error",
            "recording_id": Uuid::new_v4().to_string(),
            "code": "a".repeat(65),
        }),
    ];
    for payload in cases {
        let mut client = authenticated_v2(server.address).await;
        client.send_json(&payload).await;
        assert_closed(&mut client, &hub, 1008, "invalid_sequence_or_payload").await;
    }
}
