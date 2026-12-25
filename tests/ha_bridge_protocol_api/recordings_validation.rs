//! Start/finish/capability request validation and concurrency limit tests.

use uuid::Uuid;

use rockserver::{
    http::RecordingBridgeError,
    recording::{OutputFormat, SourceCodec},
};
use serde_json::json;

use super::{
    common::{
        OWNER, assert_discard, connect_capable, passthrough_start, sha, sha_hex, started,
        transcode_start,
    },
    ws::{Frame, WsClient},
};

async fn start_finished_passthrough(
    client: &mut WsClient,
    hub: &rockserver::http::RecordingBridgeHub,
    id: Uuid,
    source_duration_ms: i32,
    expected_size: i64,
    expected_sha: [u8; 32],
) -> rockserver::http::BridgeRecording {
    let path = format!("recordings/station/error-{id}.mp3");
    let spec = passthrough_start(id, &path, SourceCodec::Mp3, OutputFormat::Mp3, 128_000);
    let mut recording = started(hub.start_recording(OWNER, spec));
    let start = client.read_json().await;
    assert_eq!(start["type"], "recording.start");
    assert_eq!(start["recording_id"], id.to_string());
    recording.send_chunk(b"payload").unwrap();
    let chunk = client.read_binary().await;
    assert_eq!(chunk.len(), 21 + 7);
    recording
        .finish(source_duration_ms, Some(expected_size), Some(expected_sha))
        .unwrap();
    let finish = client.read_json().await;
    assert_eq!(finish["type"], "recording.finish");
    recording
}

#[tokio::test]
async fn bad_ready_reports_return_bad_ready_and_emit_discard() {
    let (_server, mut client, hub) = connect_capable(&["passthrough", "ogg_transcode"]).await;
    let size = 10_i64;
    let good_sha = sha(0x31);

    let cases = [
        ("wrong_size", size + 1, good_sha, 30_000_i32),
        ("wrong_sha", size, sha(0x32), 30_000),
        ("wrong_duration", size, good_sha, 30_001),
    ];
    for (name, ready_size, ready_sha, ready_duration) in cases {
        let id = Uuid::new_v4();
        let mut recording =
            start_finished_passthrough(&mut client, &hub, id, 30_000, size, good_sha).await;
        client
            .send_json(&json!({
                "type": "recording.ready",
                "recording_id": id.to_string(),
                "byte_size": ready_size,
                "sha256": sha_hex(&ready_sha),
                "duration_ms": ready_duration,
            }))
            .await;
        assert_eq!(
            recording.wait_ready().await,
            Err(RecordingBridgeError::BadReady),
            "case {name}"
        );
        assert_discard(&mut client, id, "bad_ready").await;
    }

    // Transcode duration below the 20-second threshold is a bad report, not a disconnect.
    let id = Uuid::new_v4();
    let spec = transcode_start(
        id,
        "recordings/station/bad-duration.mp3",
        SourceCodec::Vorbis,
    );
    let mut recording = started(hub.start_recording(OWNER, spec));
    let _ = client.read_json().await;
    recording.finish(25_000, None, None).unwrap();
    let finish = client.read_json().await;
    assert_eq!(finish["type"], "recording.finish");
    client
        .send_json(&json!({
            "type": "recording.ready",
            "recording_id": id.to_string(),
            "byte_size": 1000,
            "sha256": sha_hex(&sha(0x33)),
            "duration_ms": 19_999,
        }))
        .await;
    assert_eq!(
        recording.wait_ready().await,
        Err(RecordingBridgeError::BadReady)
    );
    assert_discard(&mut client, id, "bad_ready").await;
}

#[tokio::test]
async fn invalid_starts_finishes_and_discard_requests_do_not_break_the_bridge() {
    let (_server, mut client, hub) = connect_capable(&["passthrough", "ogg_transcode"]).await;

    let base = || {
        passthrough_start(
            Uuid::new_v4(),
            "recordings/station/valid.mp3",
            SourceCodec::Mp3,
            OutputFormat::Mp3,
            128_000,
        )
    };
    let mut invalid_path = base();
    invalid_path.relative_path = "recordings/../escape.mp3".into();
    let mut absolute = base();
    absolute.relative_path = "/recordings/absolute.mp3".into();
    let mut wrong_extension = base();
    wrong_extension.relative_path = "recordings/station/wrong.aac".into();
    let mut codec_mismatch = base();
    codec_mismatch.source_codec = SourceCodec::Aac;
    let mut zero_bitrate = base();
    zero_bitrate.bitrate_bps = 0;
    let mut transcode_bitrate = transcode_start(
        Uuid::new_v4(),
        "recordings/station/transcode.mp3",
        SourceCodec::Opus,
    );
    transcode_bitrate.bitrate_bps = 128_000;
    let mut vorbis_passthrough = base();
    vorbis_passthrough.source_codec = SourceCodec::Vorbis;
    for spec in [
        invalid_path,
        absolute,
        wrong_extension,
        codec_mismatch,
        zero_bitrate,
        transcode_bitrate,
        vorbis_passthrough,
    ] {
        assert_eq!(
            hub.start_recording(OWNER, spec).unwrap_err(),
            RecordingBridgeError::InvalidRequest
        );
    }

    // Missing transcode capability keeps the bridge usable for passthrough.
    let passthrough = base();
    let valid_id = passthrough.recording_id;
    let mut recording = started(hub.start_recording(OWNER, passthrough));
    let start = client.read_json().await;
    assert_eq!(start["recording_id"], valid_id.to_string());

    // Same id while active is rejected.
    let duplicate = passthrough_start(
        valid_id,
        "recordings/station/duplicate.mp3",
        SourceCodec::Mp3,
        OutputFormat::Mp3,
        128_000,
    );
    assert_eq!(
        hub.start_recording(OWNER, duplicate).unwrap_err(),
        RecordingBridgeError::DuplicateRecording
    );

    // Finish validation keeps the slot streaming until a valid finish is sent.
    assert_eq!(
        recording.finish(1_000, Some(10), Some(sha(1))),
        Err(RecordingBridgeError::InvalidRequest)
    );
    assert_eq!(
        recording.finish(30_000, None, None),
        Err(RecordingBridgeError::InvalidRequest)
    );
    assert_eq!(
        recording.finish(30_000, Some(0), Some(sha(1))),
        Err(RecordingBridgeError::InvalidRequest)
    );
    recording.finish(30_000, Some(10), Some(sha(1))).unwrap();
    let finish = client.read_json().await;
    assert_eq!(finish["type"], "recording.finish");
    assert_eq!(
        recording.finish(30_000, Some(10), Some(sha(1))),
        Err(RecordingBridgeError::InvalidState)
    );
    assert_eq!(
        recording.discard("Bad Reason!"),
        Err(RecordingBridgeError::InvalidRequest)
    );
    recording.discard("user_cancelled").unwrap();
    assert_discard(&mut client, valid_id, "user_cancelled").await;

    // Transcode finish rejects non-null expectations.
    let id = Uuid::new_v4();
    let mut transcode = started(hub.start_recording(
        OWNER,
        transcode_start(id, "recordings/station/album.mp3", SourceCodec::Vorbis),
    ));
    let _ = client.read_json().await;
    assert_eq!(
        transcode.finish(30_000, Some(10), None),
        Err(RecordingBridgeError::InvalidRequest)
    );
    transcode.finish(30_000, None, None).unwrap();
    let finish = client.read_json().await;
    assert_eq!(finish["type"], "recording.finish");
    // Dropping an unfinished handle emits an interrupted discard.
    drop(transcode);
    assert_discard(&mut client, id, "interrupted").await;
}

#[tokio::test]
async fn simultaneous_recording_limit_rejects_extra_starts_without_blocking() {
    let (_server, mut client, hub) = connect_capable(&["passthrough"]).await;
    let mut handles = Vec::new();
    for index in 0..8_u32 {
        let id = Uuid::new_v4();
        let spec = passthrough_start(
            id,
            &format!("recordings/station/limit-{index}.mp3"),
            SourceCodec::Mp3,
            OutputFormat::Mp3,
            128_000,
        );
        handles.push(started(hub.start_recording(OWNER, spec)));
    }
    let ninth = passthrough_start(
        Uuid::new_v4(),
        "recordings/station/limit-9.mp3",
        SourceCodec::Mp3,
        OutputFormat::Mp3,
        128_000,
    );
    assert_eq!(
        hub.start_recording(OWNER, ninth).unwrap_err(),
        RecordingBridgeError::TooManyRecordings
    );
    assert!(hub.is_online(OWNER));
    // Every queued handle can be discarded and frames still flow.
    drop(handles);
    let mut discards = 0;
    while discards < 8 {
        match client.read_frame().await {
            Frame::Text(value) if value["type"] == "recording.discard" => discards += 1,
            Frame::Text(_) => {}
            other => panic!("unexpected frame {other:?}"),
        }
    }
    assert!(hub.push_settings(OWNER, true));
    let frame = client.read_json().await;
    assert_eq!(frame["type"], "recording.settings");
}

// Keeps the capability-missing check explicit for an empty-capability bridge.
#[tokio::test]
async fn capability_missing_is_reported_without_sending_start() {
    let (_server, mut client, hub) = connect_capable(&[]).await;
    let spec = passthrough_start(
        Uuid::new_v4(),
        "recordings/station/no-cap.mp3",
        SourceCodec::Mp3,
        OutputFormat::Mp3,
        128_000,
    );
    assert_eq!(
        hub.start_recording(OWNER, spec).unwrap_err(),
        RecordingBridgeError::CapabilityMissing
    );
    // No recording.start frame was queued: the next frame is a settings push.
    assert!(hub.push_settings(OWNER, true));
    let frame = client.read_json().await;
    assert_eq!(frame["type"], "recording.settings");
}
