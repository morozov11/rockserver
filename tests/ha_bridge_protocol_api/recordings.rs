//! Happy-path passthrough, Ogg transcode and interleaved parallel recording tests.

use std::{collections::HashMap, time::Duration};

use rockserver::recording::{OutputFormat, SourceCodec};
use serde_json::{Value, json};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

use super::common::{
    OWNER, commit_and_ack, connect_capable, decode_chunk_frame, passthrough_start, sha, sha_hex,
    started, transcode_start,
};

#[tokio::test]
async fn passthrough_mp3_streams_bounded_binary_chunks_and_commits() {
    let (_server, mut client, hub) = connect_capable(&["passthrough"]).await;
    let id = Uuid::new_v4();
    let path = "recordings/station-a/20231114-track.mp3";
    let spec = passthrough_start(id, path, SourceCodec::Mp3, OutputFormat::Mp3, 128_000);
    let mut recording = started(hub.start_recording(OWNER, spec));

    let start = client.read_json().await;
    assert_eq!(start["type"], "recording.start");
    assert_eq!(start["recording_id"], id.to_string());
    assert_eq!(start["relative_path"], path);
    assert_eq!(start["storage_mode"], "passthrough");
    assert_eq!(start["source_codec"], "mp3");
    assert_eq!(start["output_format"], "mp3");
    assert_eq!(start["mime"], "audio/mpeg");
    assert_eq!(start["bitrate_bps"], 128_000);
    let started_at = OffsetDateTime::parse(start["started_at"].as_str().unwrap(), &Rfc3339)
        .expect("started_at is RFC 3339");

    let chunk_one = vec![0x11_u8; 16 * 1024];
    let chunk_two = vec![0x22_u8; 137];
    recording.send_chunk(&chunk_one).unwrap();
    let first = decode_chunk_frame(&client.read_binary().await);
    assert_eq!(first.version, 1);
    assert_eq!(first.recording_id, id);
    assert_eq!(first.seq, 0);
    assert_eq!(first.payload, chunk_one);
    recording.send_chunk(&chunk_two).unwrap();
    let second = decode_chunk_frame(&client.read_binary().await);
    assert_eq!(second.version, 1);
    assert_eq!(second.recording_id, id);
    assert_eq!(second.seq, 1);
    assert_eq!(second.payload, chunk_two);

    assert_eq!(
        recording.send_chunk(&[]),
        Err(rockserver::http::RecordingBridgeError::InvalidChunk)
    );
    assert_eq!(
        recording.send_chunk(&vec![0_u8; 16 * 1024 + 1]),
        Err(rockserver::http::RecordingBridgeError::InvalidChunk)
    );

    let expected_size = (chunk_one.len() + chunk_two.len()) as i64;
    let expected_sha = sha(0x0a);
    recording
        .finish(60_000, Some(expected_size), Some(expected_sha))
        .unwrap();
    let finish = client.read_json().await;
    assert_eq!(finish["type"], "recording.finish");
    assert_eq!(finish["recording_id"], id.to_string());
    assert_eq!(finish["source_duration_ms"], 60_000);
    assert_eq!(finish["expected_byte_size"], expected_size);
    assert_eq!(finish["expected_sha256"], sha_hex(&expected_sha));

    assert_eq!(
        recording.finish(60_000, Some(expected_size), Some(expected_sha)),
        Err(rockserver::http::RecordingBridgeError::InvalidState)
    );
    assert_eq!(
        recording.send_chunk(&chunk_two),
        Err(rockserver::http::RecordingBridgeError::InvalidState)
    );

    client
        .send_json(&json!({
            "type": "recording.ready",
            "recording_id": id.to_string(),
            "byte_size": expected_size,
            "sha256": sha_hex(&expected_sha),
            "duration_ms": 60_000,
        }))
        .await;
    let ready = recording.wait_ready().await.unwrap();
    assert_eq!(ready.byte_size, expected_size);
    assert_eq!(ready.sha256, expected_sha);
    assert_eq!(ready.duration_ms, 60_000);
    assert!(started_at.year() >= 2023);

    commit_and_ack(&mut client, &mut recording).await.unwrap();
    assert_eq!(
        recording.commit().await,
        Err(rockserver::http::RecordingBridgeError::InvalidState)
    );
    assert!(hub.is_online(OWNER));
}

#[tokio::test]
async fn passthrough_aac_reports_aac_container_and_commits() {
    let (_server, mut client, hub) = connect_capable(&["passthrough"]).await;
    let id = Uuid::new_v4();
    let path = "recordings/station-b/20231114-track.aac";
    let spec = passthrough_start(id, path, SourceCodec::Aac, OutputFormat::Aac, 64_000);
    let mut recording = started(hub.start_recording(OWNER, spec));

    let start = client.read_json().await;
    assert_eq!(start["storage_mode"], "passthrough");
    assert_eq!(start["source_codec"], "aac");
    assert_eq!(start["output_format"], "aac");
    assert_eq!(start["mime"], "audio/aac");
    assert_eq!(start["bitrate_bps"], 64_000);

    let chunk = vec![0x33_u8; 512];
    recording.send_chunk(&chunk).unwrap();
    let frame = decode_chunk_frame(&client.read_binary().await);
    assert_eq!((frame.recording_id, frame.seq), (id, 0));
    assert_eq!(frame.payload, chunk);

    let expected_sha = sha(0x0b);
    recording
        .finish(45_000, Some(512), Some(expected_sha))
        .unwrap();
    let finish = client.read_json().await;
    assert_eq!(finish["type"], "recording.finish");
    assert_eq!(finish["expected_byte_size"], 512);
    assert_eq!(finish["expected_sha256"], sha_hex(&expected_sha));

    client
        .send_json(&json!({
            "type": "recording.ready",
            "recording_id": id.to_string(),
            "byte_size": 512,
            "sha256": sha_hex(&expected_sha),
            "duration_ms": 45_000,
        }))
        .await;
    let ready = recording.wait_ready().await.unwrap();
    assert_eq!(ready.duration_ms, 45_000);
    commit_and_ack(&mut client, &mut recording).await.unwrap();
}

#[tokio::test]
async fn ogg_transcode_sends_null_expectations_and_accepts_validated_duration() {
    let (_server, mut client, hub) = connect_capable(&["ogg_transcode"]).await;
    let id = Uuid::new_v4();
    let spec = transcode_start(
        id,
        "recordings/station-c/20231114-track.mp3",
        SourceCodec::Vorbis,
    );
    let mut recording = started(hub.start_recording(OWNER, spec));

    let start = client.read_json().await;
    assert_eq!(start["storage_mode"], "ogg_transcode");
    assert_eq!(start["source_codec"], "vorbis");
    assert_eq!(start["output_format"], "mp3");
    assert_eq!(start["mime"], "audio/mpeg");
    assert_eq!(start["bitrate_bps"], 192_000);

    let chunk = vec![0x44_u8; 2048];
    recording.send_chunk(&chunk).unwrap();
    let frame = decode_chunk_frame(&client.read_binary().await);
    assert_eq!(frame.recording_id, id);
    assert_eq!(frame.payload, chunk);

    recording.finish(30_000, None, None).unwrap();
    let finish = client.read_json().await;
    assert_eq!(finish["type"], "recording.finish");
    assert_eq!(finish["source_duration_ms"], 30_000);
    assert!(finish["expected_byte_size"].is_null());
    assert!(finish["expected_sha256"].is_null());

    let final_sha = sha(0x0c);
    client
        .send_json(&json!({
            "type": "recording.ready",
            "recording_id": id.to_string(),
            "byte_size": 480_512,
            "sha256": sha_hex(&final_sha),
            "duration_ms": 30_030,
        }))
        .await;
    let ready = recording.wait_ready().await.unwrap();
    assert_eq!(ready.byte_size, 480_512);
    assert_eq!(ready.sha256, final_sha);
    assert_eq!(ready.duration_ms, 30_030);
    commit_and_ack(&mut client, &mut recording).await.unwrap();
}

#[tokio::test]
async fn parallel_recordings_interleave_chunks_ready_and_committed_by_id() {
    let (_server, mut client, hub) = connect_capable(&["passthrough", "ogg_transcode"]).await;
    let id_a = Uuid::new_v4();
    let id_b = Uuid::new_v4();
    let mut recording_a = started(hub.start_recording(
        OWNER,
        passthrough_start(
            id_a,
            "recordings/station-a/parallel-a.mp3",
            SourceCodec::Mp3,
            OutputFormat::Mp3,
            128_000,
        ),
    ));
    let mut recording_b = started(hub.start_recording(
        OWNER,
        transcode_start(
            id_b,
            "recordings/station-b/parallel-b.mp3",
            SourceCodec::Opus,
        ),
    ));

    let mut starts: HashMap<String, Value> = HashMap::new();
    for _ in 0..2 {
        let frame = client.read_json().await;
        assert_eq!(frame["type"], "recording.start");
        starts.insert(frame["recording_id"].as_str().unwrap().to_owned(), frame);
    }
    assert_eq!(starts[&id_a.to_string()]["storage_mode"], "passthrough");
    assert_eq!(starts[&id_b.to_string()]["storage_mode"], "ogg_transcode");

    recording_a.send_chunk(b"aaaa-0").unwrap();
    recording_b.send_chunk(b"bbbb-0").unwrap();
    recording_a.send_chunk(b"aaaa-1").unwrap();
    let mut binary = Vec::new();
    for _ in 0..3 {
        binary.push(decode_chunk_frame(&client.read_binary().await));
    }
    assert_eq!(
        binary
            .iter()
            .filter(|frame| frame.recording_id == id_a)
            .map(|frame| frame.seq)
            .collect::<Vec<_>>(),
        vec![0, 1]
    );
    let b_frame = binary
        .iter()
        .find(|frame| frame.recording_id == id_b)
        .unwrap();
    assert_eq!(b_frame.seq, 0);
    assert_eq!(b_frame.payload, b"bbbb-0");

    let expected_size_a = 2 * 6_i64;
    let expected_sha_a = sha(0x0d);
    recording_a
        .finish(40_000, Some(expected_size_a), Some(expected_sha_a))
        .unwrap();
    recording_b.finish(40_000, None, None).unwrap();
    let mut finishes: HashMap<String, Value> = HashMap::new();
    for _ in 0..2 {
        let frame = client.read_json().await;
        assert_eq!(frame["type"], "recording.finish");
        finishes.insert(frame["recording_id"].as_str().unwrap().to_owned(), frame);
    }
    assert_eq!(
        finishes[&id_a.to_string()]["expected_byte_size"],
        expected_size_a
    );
    assert!(finishes[&id_b.to_string()]["expected_byte_size"].is_null());

    // Respond out of order to verify per-id multiplexing.
    client
        .send_json(&json!({
            "type": "recording.ready",
            "recording_id": id_b.to_string(),
            "byte_size": 120_000,
            "sha256": sha_hex(&sha(0x0e)),
            "duration_ms": 40_020,
        }))
        .await;
    client
        .send_json(&json!({
            "type": "recording.ready",
            "recording_id": id_a.to_string(),
            "byte_size": expected_size_a,
            "sha256": sha_hex(&expected_sha_a),
            "duration_ms": 40_000,
        }))
        .await;
    let (ready_a, ready_b) = tokio::join!(recording_a.wait_ready(), recording_b.wait_ready());
    assert_eq!(ready_a.unwrap().duration_ms, 40_000);
    assert_eq!(ready_b.unwrap().duration_ms, 40_020);

    let commit_a = recording_a.commit();
    let commit_b = recording_b.commit();
    let bridge = async {
        for _ in 0..2 {
            let frame = client.read_json().await;
            assert_eq!(frame["type"], "recording.commit");
            let id = frame["recording_id"].as_str().unwrap().to_owned();
            client
                .send_json(&json!({"type": "recording.committed", "recording_id": id}))
                .await;
        }
    };
    let (result_a, result_b, ()) = tokio::join!(commit_a, commit_b, bridge);
    result_a.unwrap();
    result_b.unwrap();
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert!(hub.is_online(OWNER));
    assert_eq!(recording_a.discard("ignored"), Ok(()));
}
