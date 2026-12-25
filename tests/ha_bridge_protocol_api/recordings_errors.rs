//! Error-frame isolation between parallel bridge recording slots.

use uuid::Uuid;

use rockserver::recording::{OutputFormat, SourceCodec};
use serde_json::json;

use super::common::{
    OWNER, commit_and_ack, connect_capable, passthrough_start, sha, sha_hex, started,
};

#[tokio::test]
async fn bridge_error_unknown_and_duplicate_frames_are_isolated_per_recording() {
    let (_server, mut client, hub) = connect_capable(&["passthrough"]).await;
    let id_a = Uuid::new_v4();
    let id_b = Uuid::new_v4();
    let mut recording_a = started(hub.start_recording(
        OWNER,
        passthrough_start(
            id_a,
            "recordings/station/a.mp3",
            SourceCodec::Mp3,
            OutputFormat::Mp3,
            128_000,
        ),
    ));
    let mut recording_b = started(hub.start_recording(
        OWNER,
        passthrough_start(
            id_b,
            "recordings/station/b.mp3",
            SourceCodec::Mp3,
            OutputFormat::Mp3,
            128_000,
        ),
    ));
    for _ in 0..2 {
        let frame = client.read_json().await;
        assert_eq!(frame["type"], "recording.start");
    }

    // Unknown identifiers are ignored without closing the bridge.
    let unknown = Uuid::new_v4();
    client
        .send_json(&json!({
            "type": "recording.ready",
            "recording_id": unknown.to_string(),
            "byte_size": 100,
            "sha256": sha_hex(&sha(1)),
            "duration_ms": 30_000,
        }))
        .await;
    client
        .send_json(&json!({"type": "recording.committed", "recording_id": unknown.to_string()}))
        .await;
    client
        .send_json(&json!({"type": "recording.error", "recording_id": unknown.to_string(), "code": "disk_full"}))
        .await;

    let sha_a = sha(0x21);
    let sha_b = sha(0x22);
    recording_a.finish(30_000, Some(10), Some(sha_a)).unwrap();
    recording_b.finish(30_000, Some(10), Some(sha_b)).unwrap();
    for _ in 0..2 {
        let frame = client.read_json().await;
        assert_eq!(frame["type"], "recording.finish");
    }
    client
        .send_json(&json!({
            "type": "recording.ready",
            "recording_id": id_a.to_string(),
            "byte_size": 10,
            "sha256": sha_hex(&sha_a),
            "duration_ms": 30_000,
        }))
        .await;
    recording_a.wait_ready().await.unwrap();
    // Duplicate ready after the slot reached Ready is ignored safely.
    client
        .send_json(&json!({
            "type": "recording.ready",
            "recording_id": id_a.to_string(),
            "byte_size": 10,
            "sha256": sha_hex(&sha_a),
            "duration_ms": 30_000,
        }))
        .await;

    // A bounded remote error fails only that awaiting recording.
    client
        .send_json(&json!({"type": "recording.error", "recording_id": id_b.to_string(), "code": "disk_full"}))
        .await;
    let error = recording_b.wait_ready().await.unwrap_err();
    assert_eq!(error.reason(), "remote_error");
    assert_eq!(error.remote_code(), Some("disk_full"));
    // A late ready for an already failed slot is ignored.
    client
        .send_json(&json!({
            "type": "recording.ready",
            "recording_id": id_b.to_string(),
            "byte_size": 10,
            "sha256": sha_hex(&sha_b),
            "duration_ms": 30_000,
        }))
        .await;

    commit_and_ack(&mut client, &mut recording_a).await.unwrap();
    // Duplicate committed after completion is ignored; connection stays healthy.
    client
        .send_json(&json!({"type": "recording.committed", "recording_id": id_a.to_string()}))
        .await;
    assert!(hub.push_settings(OWNER, true));
    let settings = client.read_json().await;
    assert_eq!(
        settings,
        json!({"type": "recording.settings", "enabled": true})
    );
}
