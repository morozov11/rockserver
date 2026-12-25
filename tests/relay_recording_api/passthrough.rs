//! Passthrough MP3/AAC happy paths, short tracks, stale titles, reconnect and multi-session.

use std::{sync::Arc, time::Duration};

use axum::http::StatusCode;
use rockserver::{
    http::RecordingBridgeHub,
    recording::{Mp3FrameHeader, OutputFormat, SourceCodec, StorageMode, validate_relative_path},
};
use sha2::{Digest, Sha256};

use super::common::*;
use super::driver::{BridgeLog, DriverConfig, connect_bridge};

fn contains_stream_title(bytes: &[u8]) -> bool {
    let marker = b"StreamTitle";
    bytes.windows(marker.len()).any(|window| window == marker)
}

fn sha_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn start_id(log: &BridgeLog, index: usize) -> uuid::Uuid {
    uuid::Uuid::parse_str(log.starts[index]["recording_id"].as_str().unwrap()).unwrap()
}

#[tokio::test]
async fn mp3_title_change_commits_first_full_track_and_discards_last() {
    let clean = mp3_stream(500_000);
    let body = standard_stream(
        &clean,
        8192,
        "Artist One - Song One",
        "Artist Two - Song Two",
    );
    let expected_forwarded = body.clone();
    let (url, upstream) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 8192\r\nConnection: close\r\n\r\n",
        body,
        Duration::ZERO,
    )
    .await;
    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let store = enabled_owner_store(owner(), true).await;
    let hub = RecordingBridgeHub::default();
    let app = base_builder(url, bridge_store, store.clone(), hub.clone()).build();
    let server = spawn_server(app.clone()).await;
    let bridge = connect_bridge(
        server.address,
        OWNER_BRIDGE_TOKEN,
        &["passthrough"],
        DriverConfig::default(),
    )
    .await;

    let (status, forwarded) = stream_body(&app, Auth::Native, true).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(forwarded, expected_forwarded);
    let rows = wait_for(|| {
        let rows = store.recordings();
        (!rows.is_empty()).then_some(rows)
    })
    .await;
    wait_for(|| {
        let log = bridge.log.lock().unwrap();
        (!log.discards.is_empty()).then_some(())
    })
    .await;
    let log = bridge.stop().await;

    assert_eq!(rows.len(), 1, "only the finalized composition is persisted");
    let row = &rows[0];
    assert_eq!(row.user_id, owner());
    assert_eq!(row.station_id, "station");
    assert_eq!(row.raw_title, "Artist One - Song One");
    assert_eq!(row.artist.as_deref(), Some("Artist One"));
    assert_eq!(row.title.as_deref(), Some("Song One"));
    assert_eq!(row.storage_mode, StorageMode::Passthrough);
    assert_eq!(row.source_codec, SourceCodec::Mp3);
    assert_eq!(row.output_format, OutputFormat::Mp3);
    assert!(row.bitrate_bps > 0);
    assert!(row.duration_ms >= 20_000);
    assert!(row.ended_at >= row.started_at);
    assert!(validate_relative_path(&row.relative_path, OutputFormat::Mp3).is_ok());
    assert!(row.relative_path.ends_with(".mp3"));

    assert_eq!(
        log.starts.len(),
        2,
        "first recording and the active last track"
    );
    let first_id = start_id(&log, 0);
    let second_id = start_id(&log, 1);
    assert_ne!(first_id, second_id);
    let first_start = log.starts[0].to_string();
    assert!(!first_start.contains("Artist One - Song One"));
    assert_eq!(log.starts[0]["storage_mode"], "passthrough");
    assert_eq!(log.starts[0]["source_codec"], "mp3");
    assert_eq!(log.starts[0]["output_format"], "mp3");

    let sent = &log.chunks[&first_id];
    assert!(!sent.is_empty());
    assert!(contains_stream_title(b"prefixStreamTitle;suffix"));
    assert!(
        !contains_stream_title(sent),
        "passthrough chunks must contain no ICY metadata"
    );
    let mut offset = 0usize;
    let mut start_offset = None;
    let mut end_offset = None;
    while offset < clean.len() {
        let header = Mp3FrameHeader::parse(&clean[offset..]).expect("synthetic MP3 frame");
        if start_offset.is_none() && offset >= 2 * 8192 {
            start_offset = Some(offset);
        }
        if offset >= 60 * 8192 {
            end_offset = Some(offset);
            break;
        }
        offset += header.frame_len;
    }
    let expected_clean = &clean[start_offset.unwrap()..end_offset.unwrap()];
    assert_eq!(sent.as_slice(), expected_clean);
    assert_eq!(row.byte_size, sent.len() as i64);
    assert_eq!(row.sha256, Sha256::digest(sent).to_vec());
    assert!(row.relative_path.starts_with("recordings/"));
    let finish = log
        .finishes
        .iter()
        .find(|frame| frame["recording_id"] == first_id.to_string())
        .expect("first finish frame");
    assert_eq!(finish["expected_byte_size"], sent.len() as i64);
    assert_eq!(finish["expected_sha256"], sha_hex(sent));
    assert_eq!(finish["source_duration_ms"], i64::from(row.duration_ms));
    assert_eq!(log.commits.len(), 1);
    let discard = log
        .discards
        .iter()
        .find(|frame| frame["recording_id"] == second_id.to_string())
        .expect("last active track discarded");
    assert_eq!(discard["reason"], "session_ended");

    upstream.abort();
}

#[tokio::test]
async fn aac_passthrough_commits_aac_row_with_matching_chunks() {
    let clean = aac_stream(105_000);
    let body = standard_stream(&clean, 4096, "AAC Artist - AAC Song", "Next - Track");
    let (url, upstream) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/aac\r\nicy-metaint: 4096\r\nConnection: close\r\n\r\n",
        body,
        Duration::ZERO,
    )
    .await;
    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let store = enabled_owner_store(owner(), true).await;
    let hub = RecordingBridgeHub::default();
    let app = base_builder(url, bridge_store, store.clone(), hub).build();
    let server = spawn_server(app.clone()).await;
    let bridge = connect_bridge(
        server.address,
        OWNER_BRIDGE_TOKEN,
        &["passthrough"],
        DriverConfig::default(),
    )
    .await;
    let (status, _) = stream_body(&app, Auth::Native, false).await;
    assert_eq!(status, StatusCode::OK);
    let rows = wait_for(|| {
        let rows = store.recordings();
        (!rows.is_empty()).then_some(rows)
    })
    .await;
    let log = bridge.stop().await;

    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.raw_title, "AAC Artist - AAC Song");
    assert_eq!(row.storage_mode, StorageMode::Passthrough);
    assert_eq!(row.source_codec, SourceCodec::Aac);
    assert_eq!(row.output_format, OutputFormat::Aac);
    assert!(row.relative_path.ends_with(".aac"));
    assert!(validate_relative_path(&row.relative_path, OutputFormat::Aac).is_ok());
    let start = log
        .starts
        .iter()
        .find(|frame| frame["relative_path"] == row.relative_path.as_str())
        .expect("aac start frame");
    let id = uuid::Uuid::parse_str(start["recording_id"].as_str().unwrap()).unwrap();
    assert_eq!(start["source_codec"], "aac");
    assert_eq!(start["output_format"], "aac");
    assert_eq!(start["mime"], "audio/aac");
    let sent = &log.chunks[&id];
    assert_eq!(row.byte_size, sent.len() as i64);
    assert_eq!(row.sha256, Sha256::digest(sent).to_vec());
    let finish = log
        .finishes
        .iter()
        .find(|frame| frame["recording_id"] == id.to_string())
        .unwrap();
    assert_eq!(finish["expected_byte_size"], sent.len() as i64);
    assert_eq!(finish["expected_sha256"], sha_hex(sent));
    upstream.abort();
}

#[tokio::test]
async fn short_track_is_discarded_with_too_short_and_never_persisted() {
    let clean = mp3_stream(20_000);
    let body = standard_stream(&clean, 2048, "Short - Track", "Next - Track");
    let (url, upstream) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 2048\r\nConnection: close\r\n\r\n",
        body,
        Duration::ZERO,
    )
    .await;
    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let store = enabled_owner_store(owner(), true).await;
    let hub = RecordingBridgeHub::default();
    let app = base_builder(url, bridge_store, store.clone(), hub).build();
    let server = spawn_server(app.clone()).await;
    let bridge = connect_bridge(
        server.address,
        OWNER_BRIDGE_TOKEN,
        &["passthrough"],
        DriverConfig::default(),
    )
    .await;
    let (status, _) = stream_body(&app, Auth::Native, false).await;
    assert_eq!(status, StatusCode::OK);
    wait_for(|| {
        let log = bridge.log.lock().unwrap();
        log.discards
            .iter()
            .any(|frame| frame["reason"] == "too_short")
            .then_some(())
    })
    .await;
    let log = bridge.stop().await;
    assert!(store.recordings().is_empty());
    assert!(log.commits.is_empty());
    assert!(log.discards.iter().any(|f| f["reason"] == "too_short"));
    upstream.abort();
}

#[tokio::test]
async fn stale_title_discards_active_track_before_session_end() {
    let clean = mp3_stream(40_000);
    let body = standard_stream(&clean, 4096, "Stale - Track", "Next - Track");
    let (url, upstream) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 4096\r\nConnection: close\r\n\r\n",
        body,
        Duration::from_secs(5),
    )
    .await;
    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let store = enabled_owner_store(owner(), true).await;
    let hub = RecordingBridgeHub::default();
    let app = base_builder(url, bridge_store, store.clone(), hub)
        .with_recording_settings_poll_interval(Duration::from_millis(20))
        .with_relay_title_stale(Duration::from_millis(80))
        .with_relay_stream_lifetime(Duration::from_millis(300))
        .build();
    let server = spawn_server(app.clone()).await;
    let bridge = connect_bridge(
        server.address,
        OWNER_BRIDGE_TOKEN,
        &["passthrough"],
        DriverConfig::default(),
    )
    .await;
    let (status, _) = stream_body(&app, Auth::Native, false).await;
    assert_eq!(status, StatusCode::OK);
    wait_for(|| {
        let log = bridge.log.lock().unwrap();
        log.discards
            .iter()
            .any(|frame| frame["reason"] == "title_stale")
            .then_some(())
    })
    .await;
    let log = bridge.stop().await;
    assert!(store.recordings().is_empty());
    assert!(log.commits.is_empty());
    assert!(log.discards.iter().any(|f| f["reason"] == "title_stale"));
    upstream.abort();
}

#[tokio::test]
async fn reconnect_creates_fresh_session_and_second_recording() {
    let clean = mp3_stream(500_000);
    let body = standard_stream(&clean, 8192, "Reconnect - Track", "Reconnect - Next");
    let (url, upstream) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 8192\r\nConnection: close\r\n\r\n",
        body,
        Duration::ZERO,
    )
    .await;
    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let store = enabled_owner_store(owner(), true).await;
    let hub = RecordingBridgeHub::default();
    let app = base_builder(url, bridge_store, store.clone(), hub).build();
    let server = spawn_server(app.clone()).await;
    let bridge = connect_bridge(
        server.address,
        OWNER_BRIDGE_TOKEN,
        &["passthrough"],
        DriverConfig::default(),
    )
    .await;
    for _ in 0..2 {
        let (status, _) = stream_body(&app, Auth::Native, false).await;
        assert_eq!(status, StatusCode::OK);
    }
    let rows = wait_for(|| {
        let rows = store.recordings();
        (rows.len() >= 2).then_some(rows)
    })
    .await;
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row.raw_title == "Reconnect - Track"));
    assert_ne!(rows[0].id, rows[1].id);
    let _log = bridge.stop().await;
    upstream.abort();
}
