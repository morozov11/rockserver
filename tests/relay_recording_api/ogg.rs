//! OGG/Opus transcode capability and mid-session header-loss tests.

use std::{sync::Arc, time::Duration};

use axum::http::StatusCode;
use rockserver::{
    http::RecordingBridgeHub,
    metrics::RECORDING_DISCARDED,
    recording::{OutputFormat, SourceCodec, StorageMode, validate_relative_path},
};

use super::common::*;
use super::driver::{DriverConfig, ReadyMode, connect_bridge};
use super::stores::ObservedRecordingStore;

#[tokio::test]
async fn opus_transcode_commits_mp3_row_with_ready_values() {
    let clean = opus_stream(48_000);
    let body = standard_stream(&clean, 4096, "OGG Artist - OGG Song", "Next - Track");
    let (url, upstream) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/ogg\r\nicy-metaint: 4096\r\nConnection: close\r\n\r\n",
        body,
        Duration::ZERO,
    )
    .await;
    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let store = enabled_owner_store(owner(), true).await;
    let hub = RecordingBridgeHub::default();
    let app = base_builder(url, bridge_store, store.clone(), hub).build();
    let server = spawn_server(app.clone()).await;
    let ready_sha = [0x5a_u8; 32];
    let config = DriverConfig {
        ready: ReadyMode::Ogg {
            duration_ms: 27_500,
            byte_size: 660_000,
            sha: ready_sha,
        },
        ..DriverConfig::default()
    };
    let bridge = connect_bridge(
        server.address,
        OWNER_BRIDGE_TOKEN,
        &["ogg_transcode"],
        config,
    )
    .await;
    let (status, _) = stream_body(&app, Auth::Native, false).await;
    assert_eq!(status, StatusCode::OK);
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

    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.raw_title, "OGG Artist - OGG Song");
    assert_eq!(row.artist.as_deref(), Some("OGG Artist"));
    assert_eq!(row.title.as_deref(), Some("OGG Song"));
    assert_eq!(row.storage_mode, StorageMode::OggTranscode);
    assert_eq!(row.source_codec, SourceCodec::Opus);
    assert_eq!(row.output_format, OutputFormat::Mp3);
    assert_eq!(row.bitrate_bps, 192_000);
    assert_eq!(row.duration_ms, 27_500);
    assert_eq!(row.byte_size, 660_000);
    assert_eq!(row.sha256, ready_sha.to_vec());
    assert!(row.relative_path.ends_with(".mp3"));
    assert!(validate_relative_path(&row.relative_path, OutputFormat::Mp3).is_ok());

    let start = &log.starts[0];
    assert_eq!(start["storage_mode"], "ogg_transcode");
    assert_eq!(start["source_codec"], "opus");
    assert_eq!(start["output_format"], "mp3");
    assert_eq!(start["mime"], "audio/mpeg");
    assert_eq!(start["bitrate_bps"], 192_000);
    assert_eq!(start["relative_path"], row.relative_path.as_str());
    let id = uuid::Uuid::parse_str(start["recording_id"].as_str().unwrap()).unwrap();
    let finish = log
        .finishes
        .iter()
        .find(|frame| frame["recording_id"] == id.to_string())
        .expect("ogg finish frame");
    assert!(finish["expected_byte_size"].is_null());
    assert!(finish["expected_sha256"].is_null());
    assert!(finish["source_duration_ms"].as_i64().unwrap() >= 20_000);
    let standalone = &log.chunks[&id];
    assert!(standalone.starts_with(b"OggS"));
    assert_eq!(log.commits.len(), 1);
    upstream.abort();
}

#[tokio::test]
async fn missing_ogg_transcode_capability_skips_without_start_or_row() {
    let _serial = OGG_METRIC_SERIAL.lock().await;
    let clean = opus_stream(32_000);
    let expected = clean.clone();
    let body = standard_stream(&clean, 4096, "NoCap - Track", "NoCap - Next");
    let baseline = metric_sum(&RECORDING_DISCARDED, "reason", "transcoder_unavailable");
    let (url, upstream) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/ogg\r\nicy-metaint: 4096\r\nConnection: close\r\n\r\n",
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
    let (status, forwarded) = stream_body(&app, Auth::Native, false).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(forwarded, expected);
    wait_for(|| {
        (metric_sum(&RECORDING_DISCARDED, "reason", "transcoder_unavailable") > baseline)
            .then_some(())
    })
    .await;
    let log = bridge.stop().await;
    assert!(log.starts.is_empty());
    assert!(log.finishes.is_empty());
    assert!(log.commits.is_empty());
    assert!(store.recordings().is_empty());
    upstream.abort();
}

#[tokio::test]
async fn mid_session_enable_without_ogg_headers_skips_with_ogg_headers_missing() {
    let _serial = OGG_METRIC_SERIAL.lock().await;
    let clean = opus_stream(48_000);
    let body = standard_stream(&clean, 4096, "MidOgg - Track", "MidOgg - Next");
    let expected = body.clone();
    let split = body.len() / 2;
    let baseline = metric_sum(&RECORDING_DISCARDED, "reason", "ogg_headers_missing");
    let head = "HTTP/1.1 200 OK\r\nContent-Type: audio/ogg\r\nicy-metaint: 4096\r\nConnection: close\r\n\r\n";
    let (url, gate, upstream) = gated_upstream(
        head,
        body[..split].to_vec(),
        body[split..].to_vec(),
        Duration::ZERO,
    )
    .await;
    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let store = enabled_owner_store(owner(), false).await;
    let observed = Arc::new(ObservedRecordingStore::new(Arc::clone(&store)));
    let hub = RecordingBridgeHub::default();
    let builder = base_builder(url, bridge_store, observed.clone(), hub)
        .with_recording_settings_poll_interval(Duration::from_millis(20));
    let (builder, listening) = attach_listening(builder);
    let app = builder.build();
    let server = spawn_server(app.clone()).await;
    let bridge = connect_bridge(
        server.address,
        OWNER_BRIDGE_TOKEN,
        &["passthrough", "ogg_transcode"],
        DriverConfig::default(),
    )
    .await;
    let stream_task = spawn_stream(app.clone(), Auth::Native, true);
    wait_for(|| (!listening.sessions().is_empty()).then_some(())).await;
    let reads_before = observed.enabled_read_count();
    assert!(
        store
            .set_record_tracks_enabled(owner(), true)
            .await
            .unwrap()
    );
    wait_for(|| (observed.enabled_read_count() > reads_before).then_some(())).await;
    gate.send(true).unwrap();
    let (status, forwarded) = stream_task.await.unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(forwarded, expected);
    wait_for(|| {
        (metric_sum(&RECORDING_DISCARDED, "reason", "ogg_headers_missing") > baseline).then_some(())
    })
    .await;
    let log = bridge.stop().await;
    assert!(log.starts.is_empty());
    assert!(log.finishes.is_empty());
    assert!(log.commits.is_empty());
    assert!(store.recordings().is_empty());
    upstream.abort();
}

#[tokio::test]
async fn live_capability_enable_for_stopped_ogg_rebuilds_recorder_and_skips_missing_headers() {
    let _serial = OGG_METRIC_SERIAL.lock().await;
    let clean = opus_stream(48_000);
    let body = standard_stream(&clean, 4096, "LiveCap - Track", "LiveCap - Next");
    let expected = body.clone();
    let split = body.len() / 3;
    let head = "HTTP/1.1 200 OK\r\nContent-Type: audio/ogg\r\nicy-metaint: 4096\r\nConnection: close\r\n\r\n";
    let (url, gate, upstream) = gated_upstream(
        head,
        body[..split].to_vec(),
        body[split..].to_vec(),
        Duration::ZERO,
    )
    .await;
    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let store = enabled_owner_store(owner(), true).await;
    let observed = Arc::new(ObservedRecordingStore::new(Arc::clone(&store)));
    let hub = RecordingBridgeHub::default();
    let app = base_builder(url, bridge_store, observed.clone(), hub)
        .with_recording_settings_poll_interval(Duration::from_millis(20))
        .build();
    let server = spawn_server(app.clone()).await;
    let bridge = connect_bridge(
        server.address,
        OWNER_BRIDGE_TOKEN,
        &["passthrough"],
        DriverConfig::default(),
    )
    .await;
    let stream_task = spawn_stream(app.clone(), Auth::Native, true);
    let baseline_stop = metric_sum(&RECORDING_DISCARDED, "reason", "transcoder_unavailable");
    wait_for(|| {
        (metric_sum(&RECORDING_DISCARDED, "reason", "transcoder_unavailable") > baseline_stop)
            .then_some(())
    })
    .await;
    bridge
        .update_capabilities(&["passthrough", "ogg_transcode"])
        .await;
    let reads_after_update = observed.enabled_read_count();
    wait_for(|| (observed.enabled_read_count() > reads_after_update).then_some(())).await;
    let baseline_headers = metric_sum(&RECORDING_DISCARDED, "reason", "ogg_headers_missing");
    gate.send(true).unwrap();
    let (status, forwarded) = stream_task.await.unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(forwarded, expected);
    wait_for(|| {
        (metric_sum(&RECORDING_DISCARDED, "reason", "ogg_headers_missing") > baseline_headers)
            .then_some(())
    })
    .await;
    let log = bridge.stop().await;
    assert!(log.starts.is_empty());
    assert!(log.finishes.is_empty());
    assert!(log.commits.is_empty());
    assert!(store.recordings().is_empty());
    upstream.abort();
}

#[tokio::test]
async fn live_capability_disable_discards_active_ogg_and_stops_transcoding() {
    let _serial = OGG_METRIC_SERIAL.lock().await;
    let clean = opus_stream(48_000);
    let titles: Vec<String> = (0..clean.len() / 4096)
        .map(|index| {
            if index == 0 {
                "Baseline - Ogg".to_owned()
            } else {
                "Ogg Artist - Ogg Song".to_owned()
            }
        })
        .collect();
    let body = icy_interleave(&clean, 4096, &titles);
    let expected = body.clone();
    let mut first = Vec::new();
    for index in 0..6 {
        first.extend_from_slice(&clean[index * 4096..(index + 1) * 4096]);
        first.extend_from_slice(&icy_block(&titles[index]));
    }
    assert!(body.starts_with(&first));
    let split = first.len();
    let head = "HTTP/1.1 200 OK\r\nContent-Type: audio/ogg\r\nicy-metaint: 4096\r\nConnection: close\r\n\r\n";
    let (url, gate, upstream) = gated_upstream(
        head,
        body[..split].to_vec(),
        body[split..].to_vec(),
        Duration::ZERO,
    )
    .await;
    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let store = enabled_owner_store(owner(), true).await;
    let observed = Arc::new(ObservedRecordingStore::new(Arc::clone(&store)));
    let hub = RecordingBridgeHub::default();
    let app = base_builder(url, bridge_store, observed.clone(), hub)
        .with_recording_settings_poll_interval(Duration::from_millis(20))
        .build();
    let server = spawn_server(app.clone()).await;
    let bridge = connect_bridge(
        server.address,
        OWNER_BRIDGE_TOKEN,
        &["passthrough", "ogg_transcode"],
        DriverConfig::default(),
    )
    .await;
    let stream_task = spawn_stream(app.clone(), Auth::Native, true);
    wait_for(|| {
        let log = bridge.log.lock().unwrap();
        (!log.starts.is_empty()).then_some(())
    })
    .await;
    bridge.update_capabilities(&["passthrough"]).await;
    let reads_after_update = observed.enabled_read_count();
    wait_for(|| {
        let log = bridge.log.lock().unwrap();
        (observed.enabled_read_count() > reads_after_update
            && log
                .discards
                .iter()
                .any(|frame| frame["reason"] == "interrupted"))
        .then_some(())
    })
    .await;
    let baseline = metric_sum(&RECORDING_DISCARDED, "reason", "transcoder_unavailable");
    gate.send(true).unwrap();
    let (status, forwarded) = stream_task.await.unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(forwarded, expected);
    wait_for(|| {
        (metric_sum(&RECORDING_DISCARDED, "reason", "transcoder_unavailable") > baseline)
            .then_some(())
    })
    .await;
    let log = bridge.stop().await;
    assert_eq!(
        log.starts.len(),
        1,
        "new Ogg stream is skipped without starting"
    );
    assert!(
        log.discards
            .iter()
            .any(|frame| frame["reason"] == "interrupted")
    );
    assert!(log.commits.is_empty());
    assert!(store.recordings().is_empty());
    upstream.abort();
}
