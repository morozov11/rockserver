//! Live `ogg_transcode` capability flips while a passthrough MP3 track is active.

use std::{sync::Arc, time::Duration};

use axum::http::StatusCode;
use rockserver::{
    http::RecordingBridgeHub,
    metrics::RECORDING_DISCARDED,
    recording::{OutputFormat, SourceCodec, StorageMode},
};

use super::common::*;
use super::driver::{DriverConfig, connect_bridge};
use super::stores::ObservedRecordingStore;

async fn run_flip_case(enable_ogg: bool) {
    let metaint = 8192;
    let clean = mp3_stream(500_000);
    let titles = standard_titles(
        clean.len() / metaint,
        "Baseline - MP3",
        "Flip - MP3",
        "Flip - Next",
    );
    let body = icy_interleave(&clean, metaint, &titles);
    let expected = body.clone();
    let mut first = Vec::new();
    for index in 0..8 {
        first.extend_from_slice(&clean[index * metaint..(index + 1) * metaint]);
        first.extend_from_slice(&icy_block(&titles[index]));
    }
    assert!(body.starts_with(&first));
    let split = first.len();
    let head = "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 8192\r\nConnection: close\r\n\r\n";
    let (mp3_url, gate, mp3_upstream) = gated_upstream(
        head,
        body[..split].to_vec(),
        body[split..].to_vec(),
        Duration::ZERO,
    )
    .await;
    let ogg_clean = opus_stream(48_000);
    let ogg_body = standard_stream(&ogg_clean, 4096, "Flip - Ogg", "Flip - Ogg Next");
    let (ogg_url, ogg_upstream) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/ogg\r\nicy-metaint: 4096\r\nConnection: close\r\n\r\n",
        ogg_body,
        Duration::ZERO,
    )
    .await;

    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let store = enabled_owner_store(owner(), true).await;
    let observed = Arc::new(ObservedRecordingStore::new(Arc::clone(&store)));
    let hub = RecordingBridgeHub::default();
    let app = base_builder(mp3_url, bridge_store.clone(), observed.clone(), hub.clone())
        .with_recording_settings_poll_interval(Duration::from_millis(20))
        .build();
    let server = spawn_server(app.clone()).await;
    let initial_caps: &[&str] = if enable_ogg {
        &["passthrough"]
    } else {
        &["passthrough", "ogg_transcode"]
    };
    let updated_caps: &[&str] = if enable_ogg {
        &["passthrough", "ogg_transcode"]
    } else {
        &["passthrough"]
    };
    let bridge = connect_bridge(
        server.address,
        OWNER_BRIDGE_TOKEN,
        initial_caps,
        DriverConfig::default(),
    )
    .await;
    let stream_task = spawn_stream(app.clone(), Auth::Native, true);
    wait_for(|| {
        let log = bridge.log.lock().unwrap();
        (!log.starts.is_empty() && !log.chunks.is_empty()).then_some(())
    })
    .await;
    bridge.update_capabilities(updated_caps).await;
    let reads_after_update = observed.enabled_read_count();
    wait_for(|| {
        (observed.enabled_read_count() > reads_after_update
            && hub
                .active_capabilities(owner())
                .is_some_and(|caps| caps.ogg_transcode == enable_ogg))
        .then_some(())
    })
    .await;
    gate.send(true).unwrap();
    let (status, forwarded) = stream_task.await.unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(forwarded, expected);
    let rows = wait_for(|| {
        let rows = store.recordings();
        (!rows.is_empty()).then_some(rows)
    })
    .await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].raw_title, "Flip - MP3");
    assert_eq!(rows[0].storage_mode, StorageMode::Passthrough);
    assert_eq!(rows[0].source_codec, SourceCodec::Mp3);
    assert_eq!(rows[0].output_format, OutputFormat::Mp3);
    assert!(
        bridge
            .log
            .lock()
            .unwrap()
            .discards
            .iter()
            .all(|frame| frame["reason"] != "interrupted"),
        "capability flip must not interrupt the active passthrough track"
    );

    let app2 = base_builder(ogg_url, bridge_store, observed, hub).build();
    if enable_ogg {
        let (status, _) = stream_body(&app2, Auth::Native, false).await;
        assert_eq!(status, StatusCode::OK);
        let rows = wait_for(|| {
            let rows = store.recordings();
            (rows.len() >= 2).then_some(rows)
        })
        .await;
        let ogg_row = rows
            .iter()
            .find(|row| row.raw_title == "Flip - Ogg")
            .expect("subsequent Ogg stream recorded after enabling capability");
        assert_eq!(ogg_row.storage_mode, StorageMode::OggTranscode);
        assert_eq!(ogg_row.source_codec, SourceCodec::Opus);
        assert_eq!(ogg_row.output_format, OutputFormat::Mp3);
        let log = bridge.stop().await;
        assert!(
            log.starts
                .iter()
                .any(|frame| frame["storage_mode"] == "ogg_transcode")
        );
        assert!(log.commits.len() >= 2);
    } else {
        let baseline = metric_sum(&RECORDING_DISCARDED, "reason", "transcoder_unavailable");
        let (status, _) = stream_body(&app2, Auth::Native, false).await;
        assert_eq!(status, StatusCode::OK);
        wait_for(|| {
            (metric_sum(&RECORDING_DISCARDED, "reason", "transcoder_unavailable") > baseline)
                .then_some(())
        })
        .await;
        let log = bridge.stop().await;
        assert_eq!(store.recordings().len(), 1);
        assert!(
            log.starts
                .iter()
                .all(|frame| frame["storage_mode"] != "ogg_transcode")
        );
    }
    mp3_upstream.abort();
    ogg_upstream.abort();
}

#[tokio::test]
async fn active_mp3_survives_capability_flip_and_subsequent_ogg_uses_new_bit() {
    let _serial = OGG_METRIC_SERIAL.lock().await;
    run_flip_case(true).await;
}

#[tokio::test]
async fn active_mp3_survives_capability_disable_and_subsequent_ogg_is_skipped() {
    let _serial = OGG_METRIC_SERIAL.lock().await;
    run_flip_case(false).await;
}

#[tokio::test]
async fn capability_flips_before_first_start_preserve_mp3_baseline() {
    let _serial = OGG_METRIC_SERIAL.lock().await;
    let metaint = 8192;
    let clean = mp3_stream(500_000);
    let titles = standard_titles(
        clean.len() / metaint,
        "Baseline - MP3",
        "Flip - MP3",
        "Flip - Next",
    );
    let body = icy_interleave(&clean, metaint, &titles);
    let expected = body.clone();
    let mut first = Vec::new();
    first.extend_from_slice(&clean[..metaint]);
    first.extend_from_slice(&icy_block(&titles[0]));
    assert!(body.starts_with(&first));
    let split = first.len();
    let head = "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 8192\r\nConnection: close\r\n\r\n";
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
    let builder = base_builder(url, bridge_store, observed.clone(), hub.clone())
        .with_recording_settings_poll_interval(Duration::from_millis(20));
    let (builder, listening) = attach_listening(builder);
    let app = builder.build();
    let server = spawn_server(app.clone()).await;
    let bridge = connect_bridge(
        server.address,
        OWNER_BRIDGE_TOKEN,
        &["passthrough"],
        DriverConfig::default(),
    )
    .await;
    let stream_task = spawn_stream(app.clone(), Auth::Native, true);
    wait_for(|| (!listening.observations().is_empty()).then_some(())).await;

    let reads_before_first = observed.enabled_read_count();
    bridge
        .update_capabilities(&["passthrough", "ogg_transcode"])
        .await;
    wait_for(|| (observed.enabled_read_count() > reads_before_first).then_some(())).await;
    let reads_before_second = observed.enabled_read_count();
    bridge.update_capabilities(&["passthrough"]).await;
    wait_for(|| (observed.enabled_read_count() > reads_before_second).then_some(())).await;
    assert!(
        hub.active_capabilities(owner())
            .is_some_and(|caps| !caps.ogg_transcode)
    );
    gate.send(true).unwrap();
    let (status, forwarded) = stream_task.await.unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(forwarded, expected);
    let rows = wait_for(|| {
        let rows = store.recordings();
        (!rows.is_empty()).then_some(rows)
    })
    .await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].raw_title, "Flip - MP3");
    assert_eq!(rows[0].storage_mode, StorageMode::Passthrough);
    let log = bridge.stop().await;
    assert!(
        log.starts
            .iter()
            .any(|frame| frame["storage_mode"] == "passthrough")
    );
    assert!(
        log.discards
            .iter()
            .all(|frame| frame["reason"] != "interrupted")
    );
    assert!(!log.commits.is_empty());
    upstream.abort();
}
