//! Log privacy guard: bridge frames, paths, payloads and credentials never reach logs.

use std::{
    io::Write,
    sync::{Arc, Mutex},
    time::Duration,
};

use rockserver::{
    http::{RecordingBridgeHub, RecordingStartSpec},
    recording::{OutputFormat, RecordingStart, SourceCodec, StorageMode},
};
use serde_json::json;
use time::OffsetDateTime;
use uuid::Uuid;

use super::{
    common::{
        FakeBridgeStore, OWNER, build_router, hello_v2, recording_store, set_enabled, sha, sha_hex,
    },
    ws::{WsClient, spawn_server},
};

struct CapturedLog(Arc<Mutex<Vec<u8>>>);

impl Write for CapturedLog {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn install_capturing_subscriber() -> Arc<Mutex<Vec<u8>>> {
    let captured = Arc::new(Mutex::new(Vec::new()));
    let writer_captured = Arc::clone(&captured);
    let subscriber = tracing_subscriber::fmt()
        .json()
        .with_max_level(tracing::Level::DEBUG)
        .with_writer(move || CapturedLog(Arc::clone(&writer_captured)))
        .finish();
    tracing::subscriber::set_global_default(subscriber)
        .expect("capturing subscriber must install for the privacy guard");
    captured
}

#[tokio::test]
async fn bridge_logs_do_not_leak_titles_paths_audio_or_credentials() {
    let captured = install_capturing_subscriber();
    let token = "ha1.private-token-marker-7731-0123456789abcdef0123456789abcdef";
    let raw_title_marker = "RAW-TITLE-SECRET-MARKER-7731";
    let path_marker = "recordings/private-path-marker-7731/track.mp3";
    let audio_marker = b"private-audio-payload-marker-7731";
    let error_marker = "private_error_marker_7731";

    let bridge = FakeBridgeStore::new(OWNER, token, &["sensor.room_temperature"], "weather.home");
    let store = recording_store(OWNER);
    set_enabled(&store, OWNER, true).await;
    let hub = RecordingBridgeHub::default();
    let server = spawn_server(build_router(bridge, Some(store), hub.clone())).await;
    let (mut client, _) = WsClient::connect(server.address, token).await;
    hello_v2(&mut client, &["passthrough"]).await;

    let id = Uuid::new_v4();
    let domain_start = RecordingStart {
        recording_id: id,
        raw_title: raw_title_marker.to_owned(),
        storage_mode: StorageMode::Passthrough,
        source_codec: SourceCodec::Mp3,
        output_format: OutputFormat::Mp3,
        bitrate_bps: 128_000,
        relative_path: path_marker.to_owned(),
        started_at: OffsetDateTime::UNIX_EPOCH,
    };
    let spec = RecordingStartSpec::from(&domain_start);
    let mut recording = hub.start_recording(OWNER, spec).unwrap();
    let start = client.read_json().await;
    assert_eq!(start["type"], "recording.start");
    assert!(!start.to_string().contains(raw_title_marker));

    recording.send_chunk(audio_marker).unwrap();
    let frame = client.read_binary().await;
    assert_eq!(frame[21..], audio_marker[..]);

    let expected_sha = sha(0x77);
    recording
        .finish(30_000, Some(audio_marker.len() as i64), Some(expected_sha))
        .unwrap();
    let _ = client.read_json().await;
    client
        .send_json(&json!({
            "type": "recording.error",
            "recording_id": id.to_string(),
            "code": error_marker,
        }))
        .await;
    let error = recording.wait_ready().await.unwrap_err();
    assert_eq!(error.remote_code(), Some(error_marker));

    tokio::time::sleep(Duration::from_millis(50)).await;
    drop(server);
    let logs = String::from_utf8(captured.lock().unwrap().clone()).unwrap();
    assert!(
        !logs.is_empty(),
        "the capturing subscriber must have observed request logs"
    );
    for secret in [
        token,
        raw_title_marker,
        "recordings/",
        path_marker,
        "private-audio-payload-marker-7731",
        error_marker,
        &sha_hex(&expected_sha),
    ] {
        assert!(
            !logs.contains(secret),
            "sensitive bridge marker `{secret}` leaked into logs:\n{logs}"
        );
    }
}
