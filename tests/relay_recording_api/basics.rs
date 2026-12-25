//! Disabled, offline, capability, foreign-owner, and no-ICY recording behavior tests.

use std::{sync::Arc, time::Duration};

use axum::http::StatusCode;
use rockserver::{
    http::RecordingBridgeHub,
    metrics::{RECORDING_DISCARDED, RECORDING_ERRORS},
};

use super::common::*;
use super::driver::{DriverConfig, connect_bridge};

#[tokio::test]
async fn disabled_setting_sends_nothing_and_persists_nothing() {
    let clean = mp3_stream(500_000);
    let body = standard_stream(&clean, 8192, "Disabled - Track", "Disabled - Next");
    let expected = body.clone();
    let (url, upstream) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 8192\r\nConnection: close\r\n\r\n",
        body,
        Duration::ZERO,
    )
    .await;
    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let store = enabled_owner_store(owner(), false).await;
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
    let (status, forwarded) = stream_body(&app, Auth::Native, true).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(forwarded, expected);
    tokio::time::sleep(Duration::from_millis(120)).await;
    let log = bridge.stop().await;
    assert!(log.starts.is_empty());
    assert!(log.finishes.is_empty());
    assert!(log.commits.is_empty());
    assert!(log.discards.is_empty());
    assert!(store.recordings().is_empty());
    upstream.abort();
}

#[tokio::test]
async fn offline_bridge_skips_recording_but_audio_continues() {
    let clean = mp3_stream(80_000);
    let body = standard_stream(&clean, 4096, "Offline - Track", "Offline - Next");
    let expected = body.clone();
    let (url, upstream) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 4096\r\nConnection: close\r\n\r\n",
        body,
        Duration::ZERO,
    )
    .await;
    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let store = enabled_owner_store(owner(), true).await;
    let app = base_builder(
        url,
        bridge_store,
        store.clone(),
        RecordingBridgeHub::default(),
    )
    .build();
    let (status, forwarded) = stream_body(&app, Auth::Native, true).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(forwarded, expected);
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert!(store.recordings().is_empty());
    upstream.abort();
}

#[tokio::test]
async fn other_listener_never_writes_to_owner_bridge() {
    let clean = mp3_stream(500_000);
    let body = standard_stream(&clean, 8192, "Owner - Never", "Owner - Next");
    let (url, upstream) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 8192\r\nConnection: close\r\n\r\n",
        body,
        Duration::ZERO,
    )
    .await;
    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let store = enabled_owner_store(owner(), true).await;
    store.create_user(other());
    store.provision_integration(other());
    store
        .set_record_tracks_enabled(other(), true)
        .await
        .unwrap();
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
    let (status, _) = stream_body(&app, Auth::Browser, true).await;
    assert_eq!(status, StatusCode::OK);
    tokio::time::sleep(Duration::from_millis(120)).await;
    let log = bridge.stop().await;
    assert!(log.starts.is_empty());
    assert!(log.finishes.is_empty());
    assert!(log.discards.is_empty());
    assert!(store.recordings().is_empty());
    upstream.abort();
}

#[tokio::test]
async fn stream_without_icy_metadata_never_records() {
    let clean = mp3_stream(120_000);
    let expected = clean.clone();
    let (url, upstream) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nConnection: close\r\n\r\n",
        clean,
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
    tokio::time::sleep(Duration::from_millis(100)).await;
    let log = bridge.stop().await;
    assert!(log.starts.is_empty());
    assert!(log.finishes.is_empty());
    assert!(log.discards.is_empty());
    assert!(store.recordings().is_empty());
    upstream.abort();
}

#[tokio::test]
async fn empty_stream_title_never_starts_recording() {
    let clean = mp3_stream(80_000);
    let metaint = 2048;
    let blocks = clean.len() / metaint;
    let titles = vec![String::new(); blocks];
    let body = icy_interleave(&clean, metaint, &titles);
    let expected = clean.clone();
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
    let (status, forwarded) = stream_body(&app, Auth::Native, false).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(forwarded, expected);
    tokio::time::sleep(Duration::from_millis(80)).await;
    let log = bridge.stop().await;
    assert!(log.starts.is_empty());
    assert!(log.finishes.is_empty());
    assert!(store.recordings().is_empty());
    upstream.abort();
}

#[tokio::test]
async fn missing_passthrough_capability_sends_no_start_frame_or_row() {
    let clean = mp3_stream(40_000);
    let body = standard_stream(&clean, 2048, "Capability - Track", "Capability - Next");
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
        &[],
        DriverConfig::default(),
    )
    .await;
    let (status, _) = stream_body(&app, Auth::Native, false).await;
    assert_eq!(status, StatusCode::OK);
    super::common::wait_for(|| {
        (super::common::metric_sum(&RECORDING_DISCARDED, "reason", "capability_missing") > 0)
            .then_some(())
    })
    .await;
    tokio::time::sleep(Duration::from_millis(80)).await;
    let log = bridge.stop().await;
    assert!(log.starts.is_empty());
    assert!(log.chunks.is_empty());
    assert!(log.commits.is_empty());
    assert!(store.recordings().is_empty());
    assert!(super::common::metric_has_labels(
        &RECORDING_ERRORS,
        &[
            ("stage", "start"),
            ("reason", "capability_missing"),
            ("remote_code", "none"),
        ],
    ));
    upstream.abort();
}

#[tokio::test]
async fn two_concurrent_sessions_commit_independent_rows() {
    let clean = mp3_stream(500_000);
    let body = standard_stream(&clean, 8192, "Concurrent - Track", "Concurrent - Next");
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
    let first = spawn_stream(app.clone(), Auth::Native, false);
    let second = spawn_stream(app.clone(), Auth::Native, false);
    let (first_result, second_result) = tokio::join!(first, second);
    assert_eq!(first_result.unwrap().0, StatusCode::OK);
    assert_eq!(second_result.unwrap().0, StatusCode::OK);
    let rows = wait_for(|| {
        let rows = store.recordings();
        (rows.len() >= 2).then_some(rows)
    })
    .await;
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row.raw_title == "Concurrent - Track"));
    assert_ne!(rows[0].id, rows[1].id);
    let log = bridge.stop().await;
    assert!(log.commits.len() >= 2);
    upstream.abort();
}
