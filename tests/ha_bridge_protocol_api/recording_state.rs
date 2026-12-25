//! Recording lifecycle state-machine tests: early ready, wait_ready ordering and idempotence.

use std::time::Duration;

use rockserver::{
    http::RecordingBridgeError,
    recording::{OutputFormat, SourceCodec},
};
use serde_json::json;
use uuid::Uuid;

use super::common::{
    OWNER, assert_discard, commit_and_ack, connect_capable, decode_chunk_frame, passthrough_start,
    sha, sha_hex, started,
};

fn passthrough(id: Uuid, path: &str) -> rockserver::http::RecordingStartSpec {
    passthrough_start(id, path, SourceCodec::Mp3, OutputFormat::Mp3, 128_000)
}

#[tokio::test]
async fn wait_ready_before_finish_is_immediate_invalid_state_without_discard() {
    let (_server, mut client, hub) = connect_capable(&["passthrough"]).await;
    let id = Uuid::new_v4();
    let mut recording =
        started(hub.start_recording(OWNER, passthrough(id, "recordings/s/pre.mp3")));
    let _ = client.read_json().await;

    let result = tokio::time::timeout(Duration::from_millis(300), recording.wait_ready())
        .await
        .expect("wait_ready before finish must not call the configured timeout");
    assert_eq!(result, Err(RecordingBridgeError::InvalidState));

    // The streaming slot is untouched and the normal finish -> ready -> commit order still works.
    recording.send_chunk(b"abc").unwrap();
    let chunk = decode_chunk_frame(&client.read_binary().await);
    assert_eq!(chunk.payload, b"abc");
    let expected_sha = sha(0x61);
    recording
        .finish(30_000, Some(3), Some(expected_sha))
        .unwrap();
    let finish = client.read_json().await;
    assert_eq!(finish["type"], "recording.finish");
    client
        .send_json(&json!({
            "type": "recording.ready",
            "recording_id": id.to_string(),
            "byte_size": 3,
            "sha256": sha_hex(&expected_sha),
            "duration_ms": 30_000,
        }))
        .await;
    recording.wait_ready().await.unwrap();
    commit_and_ack(&mut client, &mut recording).await.unwrap();
}

#[tokio::test]
async fn ready_before_finish_is_protocol_error_with_one_discard_and_no_wrong_drop() {
    let (_server, mut client, hub) = connect_capable(&["passthrough"]).await;
    let id = Uuid::new_v4();
    let mut recording =
        started(hub.start_recording(OWNER, passthrough(id, "recordings/s/early.mp3")));
    let _ = client.read_json().await;

    client
        .send_json(&json!({
            "type": "recording.ready",
            "recording_id": id.to_string(),
            "byte_size": 10,
            "sha256": sha_hex(&sha(0x62)),
            "duration_ms": 30_000,
        }))
        .await;
    assert_discard(&mut client, id, "protocol_error").await;

    assert_eq!(
        recording.finish(30_000, Some(10), Some(sha(0x62))),
        Err(RecordingBridgeError::ProtocolError),
        "early ready must not turn a later finish into InvalidState"
    );
    assert_eq!(
        recording.wait_ready().await,
        Err(RecordingBridgeError::ProtocolError)
    );
    drop(recording);
    // Drop must not emit a second/incorrect discard for the already failed slot.
    assert!(hub.push_settings(OWNER, true));
    let next = client.read_json().await;
    assert_eq!(next, json!({"type": "recording.settings", "enabled": true}));
}

#[tokio::test]
async fn wait_ready_is_idempotent_and_commit_requires_ready() {
    let (_server, mut client, hub) = connect_capable(&["passthrough"]).await;
    let id = Uuid::new_v4();
    let mut recording =
        started(hub.start_recording(OWNER, passthrough(id, "recordings/s/idem.mp3")));
    let _ = client.read_json().await;

    assert_eq!(
        recording.commit().await,
        Err(RecordingBridgeError::InvalidState)
    );
    recording.send_chunk(b"abcd").unwrap();
    let _ = client.read_binary().await;
    let expected_sha = sha(0x63);
    recording
        .finish(30_000, Some(4), Some(expected_sha))
        .unwrap();
    let _ = client.read_json().await;
    assert_eq!(
        recording.commit().await,
        Err(RecordingBridgeError::InvalidState),
        "commit before recording.ready is rejected locally"
    );

    client
        .send_json(&json!({
            "type": "recording.ready",
            "recording_id": id.to_string(),
            "byte_size": 4,
            "sha256": sha_hex(&expected_sha),
            "duration_ms": 30_000,
        }))
        .await;
    let first = recording.wait_ready().await.unwrap();
    let second = tokio::time::timeout(Duration::from_millis(200), recording.wait_ready())
        .await
        .expect("cached ready must not wait")
        .unwrap();
    assert_eq!(first, second);
    assert_eq!(first.byte_size, 4);
    assert_eq!(first.duration_ms, 30_000);

    commit_and_ack(&mut client, &mut recording).await.unwrap();
    assert!(hub.push_settings(OWNER, true));
    let next = client.read_json().await;
    assert_eq!(
        next["type"], "recording.settings",
        "repeated wait_ready/commit must not emit a spurious discard/commit frame"
    );
}
