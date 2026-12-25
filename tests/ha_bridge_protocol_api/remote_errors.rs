//! Sticky `recording.error` propagation across streaming, ready/commit and late frames.

use rockserver::{
    http::RecordingBridgeError,
    recording::{OutputFormat, SourceCodec},
};
use serde_json::json;
use uuid::Uuid;

use super::{
    common::{
        OWNER, commit_and_ack, connect_capable, heartbeat_barrier, passthrough_start, sha, sha_hex,
        snapshot_and_ack, started,
    },
    ws::{TestServer, WsClient},
};

async fn connect_snapshotted() -> (TestServer, WsClient, rockserver::http::RecordingBridgeHub) {
    let (server, mut client, hub) = connect_capable(&["passthrough"]).await;
    snapshot_and_ack(&mut client).await;
    (server, client, hub)
}

fn spec(id: Uuid, path: &str) -> rockserver::http::RecordingStartSpec {
    passthrough_start(id, path, SourceCodec::Mp3, OutputFormat::Mp3, 128_000)
}

fn remote_disk_full() -> RecordingBridgeError {
    RecordingBridgeError::RemoteError {
        code: "disk_full".to_owned(),
    }
}

#[tokio::test]
async fn remote_error_during_streaming_surfaces_on_later_sync_operations() {
    let (_server, mut client, hub) = connect_snapshotted().await;
    let id_chunk = Uuid::new_v4();
    let id_finish = Uuid::new_v4();
    let id_wait = Uuid::new_v4();
    let mut chunk_rec = started(hub.start_recording(OWNER, spec(id_chunk, "recordings/s/c.mp3")));
    let mut finish_rec = started(hub.start_recording(OWNER, spec(id_finish, "recordings/s/f.mp3")));
    let mut wait_rec = started(hub.start_recording(OWNER, spec(id_wait, "recordings/s/w.mp3")));
    for _ in 0..3 {
        let start = client.read_json().await;
        assert_eq!(start["type"], "recording.start");
    }

    client
        .send_json(&json!({
            "type": "recording.error",
            "recording_id": id_chunk.to_string(),
            "code": "disk_full",
        }))
        .await;
    client
        .send_json(&json!({
            "type": "recording.error",
            "recording_id": id_finish.to_string(),
            "code": "disk_full",
        }))
        .await;
    client
        .send_json(&json!({
            "type": "recording.error",
            "recording_id": id_wait.to_string(),
            "code": "disk_full",
        }))
        .await;
    heartbeat_barrier(&mut client).await;

    let chunk_error = chunk_rec.send_chunk(b"audio").unwrap_err();
    assert_eq!(chunk_error, remote_disk_full());
    assert_eq!(chunk_error.reason(), "remote_error");
    assert_eq!(chunk_error.remote_code(), Some("disk_full"));

    assert_eq!(
        finish_rec.finish(30_000, Some(10), Some(sha(1))),
        Err(remote_disk_full())
    );
    assert_eq!(wait_rec.wait_ready().await, Err(remote_disk_full()));

    // No discard/commit frames were queued for bridge-reported failures.
    assert!(hub.push_settings(OWNER, true));
    let next = client.read_json().await;
    assert_eq!(next, json!({"type": "recording.settings", "enabled": true}));
}

#[tokio::test]
async fn remote_error_between_ready_and_commit_blocks_commit_and_keeps_code() {
    let (_server, mut client, hub) = connect_snapshotted().await;
    let id = Uuid::new_v4();
    let mut recording = started(hub.start_recording(OWNER, spec(id, "recordings/s/between.mp3")));
    let _ = client.read_json().await;
    recording.send_chunk(b"data").unwrap();
    let _ = client.read_binary().await;
    let expected_sha = sha(0x71);
    recording
        .finish(30_000, Some(4), Some(expected_sha))
        .unwrap();
    let _ = client.read_json().await;
    client
        .send_json(&json!({
            "type": "recording.ready",
            "recording_id": id.to_string(),
            "byte_size": 4,
            "sha256": sha_hex(&expected_sha),
            "duration_ms": 30_000,
        }))
        .await;
    recording.wait_ready().await.unwrap();

    client
        .send_json(&json!({
            "type": "recording.error",
            "recording_id": id.to_string(),
            "code": "disk_full",
        }))
        .await;
    heartbeat_barrier(&mut client).await;
    assert_eq!(recording.commit().await, Err(remote_disk_full()));

    // Commit must not send recording.commit after the remote error.
    assert!(hub.push_settings(OWNER, true));
    let next = client.read_json().await;
    assert_eq!(
        next,
        json!({"type": "recording.settings", "enabled": true}),
        "no commit or discard frame may follow a remote failure"
    );
}

#[tokio::test]
async fn remote_error_after_commit_sent_fails_commit_wait_without_discard() {
    let (_server, mut client, hub) = connect_capable(&["passthrough"]).await;
    let id = Uuid::new_v4();
    let mut recording = started(hub.start_recording(OWNER, spec(id, "recordings/s/commit.mp3")));
    let _ = client.read_json().await;
    recording.send_chunk(b"data").unwrap();
    let _ = client.read_binary().await;
    let expected_sha = sha(0x72);
    recording
        .finish(30_000, Some(4), Some(expected_sha))
        .unwrap();
    let _ = client.read_json().await;
    client
        .send_json(&json!({
            "type": "recording.ready",
            "recording_id": id.to_string(),
            "byte_size": 4,
            "sha256": sha_hex(&expected_sha),
            "duration_ms": 30_000,
        }))
        .await;
    recording.wait_ready().await.unwrap();

    let commit = recording.commit();
    let bridge = async {
        let frame = client.read_json().await;
        assert_eq!(frame["type"], "recording.commit");
        client
            .send_json(&json!({
                "type": "recording.error",
                "recording_id": id.to_string(),
                "code": "ffmpeg_failed",
            }))
            .await;
    };
    let (result, ()) = tokio::join!(commit, bridge);
    let error = result.unwrap_err();
    assert_eq!(error.reason(), "remote_error");
    assert_eq!(error.remote_code(), Some("ffmpeg_failed"));

    assert!(hub.push_settings(OWNER, true));
    let next = client.read_json().await;
    assert_eq!(next["type"], "recording.settings");
}

#[tokio::test]
async fn remote_error_after_committed_and_for_unknown_id_is_ignored() {
    let (_server, mut client, hub) = connect_capable(&["passthrough"]).await;
    let id_done = Uuid::new_v4();
    let expected_sha = sha(0x73);
    let mut done = started(hub.start_recording(OWNER, spec(id_done, "recordings/s/done.mp3")));
    let _ = client.read_json().await;
    done.send_chunk(b"ok").unwrap();
    let _ = client.read_binary().await;
    done.finish(30_000, Some(2), Some(expected_sha)).unwrap();
    let _ = client.read_json().await;
    client
        .send_json(&json!({
            "type": "recording.ready",
            "recording_id": id_done.to_string(),
            "byte_size": 2,
            "sha256": sha_hex(&expected_sha),
            "duration_ms": 30_000,
        }))
        .await;
    let ready = done.wait_ready().await.unwrap();
    commit_and_ack(&mut client, &mut done).await.unwrap();

    client
        .send_json(&json!({
            "type": "recording.error",
            "recording_id": id_done.to_string(),
            "code": "late_error",
        }))
        .await;
    client
        .send_json(&json!({
            "type": "recording.error",
            "recording_id": Uuid::new_v4().to_string(),
            "code": "unknown_error",
        }))
        .await;
    assert!(hub.push_settings(OWNER, true));
    let next = client.read_json().await;
    assert_eq!(next, json!({"type": "recording.settings", "enabled": true}));
    // The completed handle still returns its cached ready report, unaffected by late errors.
    assert_eq!(done.wait_ready().await, Ok(ready));
}
