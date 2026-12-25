//! Mid-session enable/disable behavior for the relay recording tap.

use std::{sync::Arc, time::Duration};

use axum::http::StatusCode;
use rockserver::http::RecordingBridgeHub;

use super::common::*;
use super::driver::{DriverConfig, connect_bridge};
use super::stores::ObservedRecordingStore;

#[tokio::test]
async fn mid_session_enable_mp3_starts_from_next_full_composition() {
    let metaint = 8192;
    let clean = mp3_stream(500_000);
    let blocks = clean.len() / metaint;
    assert!(blocks >= 61);
    let mut titles = vec!["Enabled - Track".to_owned(); blocks];
    titles[0] = "Warmup - One".to_owned();
    titles[1] = "Warmup - Two".to_owned();
    titles[2] = "Warmup - Three".to_owned();
    titles[3] = "Current - Baseline".to_owned();
    titles[4] = "Enabled - Track".to_owned();
    let next_block = blocks - 6;
    for title in &mut titles[5..next_block] {
        *title = "Enabled - Track".to_owned();
    }
    for title in &mut titles[next_block..] {
        *title = "Enabled - Next".to_owned();
    }
    let body = icy_interleave(&clean, metaint, &titles);
    let expected = body.clone();
    let mut first = Vec::new();
    for index in 0..3 {
        first.extend_from_slice(&clean[index * metaint..(index + 1) * metaint]);
        first.extend_from_slice(&icy_block(&titles[index]));
    }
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
        &["passthrough"],
        DriverConfig::default(),
    )
    .await;
    let stream_task = spawn_stream(app.clone(), Auth::Native, true);
    wait_for(|| (listening.observations().len() >= 3).then_some(())).await;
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
    let rows = wait_for(|| {
        let rows = store.recordings();
        (!rows.is_empty()).then_some(rows)
    })
    .await;
    let log = bridge.stop().await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].raw_title, "Enabled - Track");
    assert_eq!(rows[0].user_id, owner());
    assert!(!log.starts.is_empty());
    assert!(log.starts.iter().all(|start| {
        let path = start["relative_path"].as_str().unwrap_or_default();
        !path.contains("warmup") && !path.contains("current")
    }));
    assert_eq!(log.commits.len(), 1);
    upstream.abort();
}

#[tokio::test]
async fn mid_session_disable_discards_active_track_and_stops_new_recording() {
    let metaint = 8192;
    let clean = mp3_stream(600_000);
    let blocks = clean.len() / metaint;
    let titles: Vec<String> = (0..blocks)
        .map(|index| {
            if index == 0 {
                "Baseline - Disable".to_owned()
            } else {
                "Disable - Track".to_owned()
            }
        })
        .collect();
    let body = icy_interleave(&clean, metaint, &titles);
    let expected = body.clone();
    let mut first = Vec::new();
    for index in 0..6 {
        first.extend_from_slice(&clean[index * metaint..(index + 1) * metaint]);
        first.extend_from_slice(&icy_block(&titles[index]));
    }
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
    let hub = RecordingBridgeHub::default();
    let app = base_builder(url, bridge_store, store.clone(), hub)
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
    wait_for(|| {
        let log = bridge.log.lock().unwrap();
        (!log.chunks.is_empty()).then_some(())
    })
    .await;
    assert!(
        store
            .set_record_tracks_enabled(owner(), false)
            .await
            .unwrap()
    );
    wait_for(|| {
        let log = bridge.log.lock().unwrap();
        log.discards
            .iter()
            .any(|frame| frame["reason"] == "interrupted")
            .then_some(())
    })
    .await;
    gate.send(true).unwrap();
    let (status, forwarded) = stream_task.await.unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(forwarded, expected);
    let log = bridge.stop().await;
    assert!(store.recordings().is_empty());
    assert!(log.commits.is_empty());
    assert_eq!(log.starts.len(), 1);
    assert!(
        log.discards
            .iter()
            .any(|frame| frame["reason"] == "interrupted")
    );
    upstream.abort();
}
