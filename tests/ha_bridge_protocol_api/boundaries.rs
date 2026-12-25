//! Boundary tests for recording sizes, durations, discard reasons and error codes.

use rockserver::{
    http::RecordingBridgeError,
    recording::{OutputFormat, SourceCodec},
};
use serde_json::json;
use uuid::Uuid;

use super::common::{
    OWNER, assert_discard, connect_capable, passthrough_start, sha, sha_hex, started,
    transcode_start,
};

const MAX_BYTE_SIZE: i64 = 1024 * 1024 * 1024;
const MAX_DURATION_MS: i32 = 24 * 60 * 60 * 1000;

#[tokio::test]
async fn ready_and_finish_accept_exact_minimum_and_maximum_durations_and_sizes() {
    let (_server, mut client, hub) = connect_capable(&["passthrough", "ogg_transcode"]).await;

    let id = Uuid::new_v4();
    let mut recording = started(hub.start_recording(
        OWNER,
        passthrough_start(
            id,
            "recordings/s/min.mp3",
            SourceCodec::Mp3,
            OutputFormat::Mp3,
            128_000,
        ),
    ));
    let _ = client.read_json().await;
    let digest = sha(0x81);
    recording.send_chunk(b"x").unwrap();
    let _ = client.read_binary().await;
    recording.finish(20_000, Some(1), Some(digest)).unwrap();
    let finish = client.read_json().await;
    assert_eq!(finish["source_duration_ms"], 20_000);
    assert_eq!(finish["expected_byte_size"], 1);
    client
        .send_json(&json!({
            "type": "recording.ready",
            "recording_id": id.to_string(),
            "byte_size": 1,
            "sha256": sha_hex(&digest),
            "duration_ms": 20_000,
        }))
        .await;
    assert_eq!(recording.wait_ready().await.unwrap().duration_ms, 20_000);
    recording.discard("user_cancelled").unwrap();
    assert_discard(&mut client, id, "user_cancelled").await;

    let id = Uuid::new_v4();
    let mut recording = started(hub.start_recording(
        OWNER,
        passthrough_start(
            id,
            "recordings/s/max.mp3",
            SourceCodec::Mp3,
            OutputFormat::Mp3,
            128_000,
        ),
    ));
    let _ = client.read_json().await;
    recording
        .finish(MAX_DURATION_MS, Some(MAX_BYTE_SIZE), Some(digest))
        .unwrap();
    let _ = client.read_json().await;
    client
        .send_json(&json!({
            "type": "recording.ready",
            "recording_id": id.to_string(),
            "byte_size": MAX_BYTE_SIZE,
            "sha256": sha_hex(&digest),
            "duration_ms": MAX_DURATION_MS,
        }))
        .await;
    let ready = recording.wait_ready().await.unwrap();
    assert_eq!(ready.byte_size, MAX_BYTE_SIZE);
    assert_eq!(ready.duration_ms, MAX_DURATION_MS);
    recording.discard("user_cancelled").unwrap();
    assert_discard(&mut client, id, "user_cancelled").await;

    // Transcode accepts the maximum report duration and size while meeting the 20 s floor.
    let id = Uuid::new_v4();
    let mut recording = started(hub.start_recording(
        OWNER,
        transcode_start(id, "recordings/s/max-transcode.mp3", SourceCodec::Vorbis),
    ));
    let _ = client.read_json().await;
    recording.finish(30_000, None, None).unwrap();
    let _ = client.read_json().await;
    client
        .send_json(&json!({
            "type": "recording.ready",
            "recording_id": id.to_string(),
            "byte_size": MAX_BYTE_SIZE,
            "sha256": sha_hex(&digest),
            "duration_ms": MAX_DURATION_MS,
        }))
        .await;
    assert_eq!(
        recording.wait_ready().await.unwrap().duration_ms,
        MAX_DURATION_MS
    );
    recording.discard("user_cancelled").unwrap();
    assert_discard(&mut client, id, "user_cancelled").await;
}

#[tokio::test]
async fn finish_rejects_out_of_range_durations_and_sizes_without_closing() {
    let (_server, mut client, hub) = connect_capable(&["passthrough"]).await;
    let id = Uuid::new_v4();
    let mut recording = started(hub.start_recording(
        OWNER,
        passthrough_start(
            id,
            "recordings/s/out-of-range.mp3",
            SourceCodec::Mp3,
            OutputFormat::Mp3,
            128_000,
        ),
    ));
    let _ = client.read_json().await;
    for result in [
        recording.finish(19_999, Some(1), Some(sha(1))),
        recording.finish(MAX_DURATION_MS + 1, Some(1), Some(sha(1))),
        recording.finish(-1, Some(1), Some(sha(1))),
        recording.finish(30_000, Some(MAX_BYTE_SIZE + 1), Some(sha(1))),
        recording.finish(30_000, Some(-1), Some(sha(1))),
        recording.finish(30_000, Some(0), Some(sha(1))),
        recording.finish(30_000, Some(1), None),
    ] {
        assert_eq!(result, Err(RecordingBridgeError::InvalidRequest));
    }
    recording.finish(20_000, Some(1), Some(sha(1))).unwrap();
    let finish = client.read_json().await;
    assert_eq!(finish["type"], "recording.finish");
    recording.discard("user_cancelled").unwrap();
    assert_discard(&mut client, id, "user_cancelled").await;
    assert!(hub.is_online(OWNER));
}

#[tokio::test]
async fn code_and_discard_reason_accept_exactly_64_bytes_and_reject_65() {
    let (_server, mut client, hub) = connect_capable(&["passthrough"]).await;
    let id = Uuid::new_v4();
    let mut recording = started(hub.start_recording(
        OWNER,
        passthrough_start(
            id,
            "recordings/s/code64.mp3",
            SourceCodec::Mp3,
            OutputFormat::Mp3,
            128_000,
        ),
    ));
    let _ = client.read_json().await;
    recording.finish(30_000, Some(1), Some(sha(1))).unwrap();
    let _ = client.read_json().await;
    let code64 = "a".repeat(64);
    client
        .send_json(&json!({
            "type": "recording.error",
            "recording_id": id.to_string(),
            "code": code64,
        }))
        .await;
    let error = recording.wait_ready().await.unwrap_err();
    assert_eq!(error.reason(), "remote_error");
    assert_eq!(error.remote_code(), Some(code64.as_str()));
    assert_eq!(error.remote_code().unwrap().len(), 64);

    let id = Uuid::new_v4();
    let mut second = started(hub.start_recording(
        OWNER,
        passthrough_start(
            id,
            "recordings/s/reason64.mp3",
            SourceCodec::Mp3,
            OutputFormat::Mp3,
            128_000,
        ),
    ));
    let _ = client.read_json().await;
    let reason64 = "b".repeat(64);
    assert_eq!(
        second.discard(&"b".repeat(65)),
        Err(RecordingBridgeError::InvalidRequest)
    );
    second.discard(&reason64).unwrap();
    assert_discard(&mut client, id, &reason64).await;
    assert!(hub.push_settings(OWNER, true));
    let next = client.read_json().await;
    assert_eq!(next, json!({"type": "recording.settings", "enabled": true}));
}
