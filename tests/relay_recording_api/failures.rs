//! Transport stop paths, timeouts, bridge disconnects, and storage error resilience.

use std::{sync::Arc, time::Duration};

use axum::http::StatusCode;
use http_body_util::BodyExt;
use rockserver::{
    http::RecordingBridgeHub,
    metrics::{RECORDING_DISCARDED, RECORDING_ERRORS},
};

use super::common::*;
use super::driver::{CommitMode, DriverConfig, ReadyMode, connect_bridge};

fn active_titles(blocks: usize) -> Vec<String> {
    (0..blocks)
        .map(|index| {
            if index == 0 {
                "Baseline - Title".to_owned()
            } else {
                "Active Artist - Active Track".to_owned()
            }
        })
        .collect()
}

#[tokio::test]
async fn upstream_eof_mid_track_discards_without_row() {
    let clean = mp3_stream(120_000);
    let metaint = 4096;
    let blocks = clean.len() / metaint;
    let body = icy_interleave(&clean, metaint, &active_titles(blocks));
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
        (!log.starts.is_empty()
            && log
                .discards
                .iter()
                .any(|frame| frame["reason"] == "session_ended"))
        .then_some(())
    })
    .await;
    let log = bridge.stop().await;
    assert!(store.recordings().is_empty());
    assert!(log.commits.is_empty());
    assert!(log.finishes.is_empty());
    assert!(
        log.discards
            .iter()
            .any(|frame| frame["reason"] == "session_ended")
    );
    upstream.abort();
}

#[tokio::test]
async fn lifetime_limit_mid_track_discards_without_row() {
    let clean = mp3_stream(120_000);
    let metaint = 4096;
    let blocks = clean.len() / metaint;
    let body = icy_interleave(&clean, metaint, &active_titles(blocks));
    let (url, upstream) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 4096\r\nConnection: close\r\n\r\n",
        body,
        Duration::from_secs(3),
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
    .with_relay_stream_lifetime(Duration::from_millis(150))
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
        (!log.starts.is_empty()
            && log
                .discards
                .iter()
                .any(|frame| frame["reason"] == "session_ended"))
        .then_some(())
    })
    .await;
    let log = bridge.stop().await;
    assert!(store.recordings().is_empty());
    assert!(log.commits.is_empty());
    assert!(log.finishes.is_empty());
    upstream.abort();
}

#[tokio::test]
async fn client_disconnect_discards_active_track() {
    let clean = mp3_stream(80_000);
    let metaint = 4096;
    let blocks = clean.len() / metaint;
    let body = icy_interleave(&clean, metaint, &active_titles(blocks));
    let (url, upstream) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 4096\r\nConnection: close\r\n\r\n",
        body,
        Duration::from_secs(3),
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
    let server = spawn_server(app.clone()).await;
    let bridge = connect_bridge(
        server.address,
        OWNER_BRIDGE_TOKEN,
        &["passthrough"],
        DriverConfig::default(),
    )
    .await;
    let response = send(&app, stream_request(Auth::Native, false)).await;
    assert_eq!(response.status(), StatusCode::OK);
    let mut response_body = response.into_body();
    loop {
        if !bridge.log.lock().unwrap().chunks.is_empty() {
            break;
        }
        let frame = tokio::time::timeout(Duration::from_secs(2), response_body.frame())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(!frame.into_data().unwrap().is_empty());
    }
    drop(response_body);
    wait_for(|| {
        let log = bridge.log.lock().unwrap();
        (!log.starts.is_empty()
            && log
                .discards
                .iter()
                .any(|frame| frame["reason"] == "session_ended"))
        .then_some(())
    })
    .await;
    let log = bridge.stop().await;
    assert!(store.recordings().is_empty());
    assert!(log.commits.is_empty());
    upstream.abort();
}

#[tokio::test]
async fn ready_timeout_discards_and_listener_still_receives_full_stream() {
    let clean = mp3_stream(500_000);
    let body = standard_stream(&clean, 8192, "Timeout - Track", "Timeout - Next");
    let expected = body.clone();
    let (url, upstream) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 8192\r\nConnection: close\r\n\r\n",
        body,
        Duration::ZERO,
    )
    .await;
    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let store = enabled_owner_store(owner(), true).await;
    let hub = hub_with_timeouts(120, 120, 200);
    let app = base_builder(url, bridge_store, store.clone(), hub).build();
    let server = spawn_server(app.clone()).await;
    let config = DriverConfig {
        ready: ReadyMode::NoReady,
        ..DriverConfig::default()
    };
    let bridge = connect_bridge(server.address, OWNER_BRIDGE_TOKEN, &["passthrough"], config).await;
    let started = std::time::Instant::now();
    let (status, forwarded) = stream_body(&app, Auth::Native, true).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(forwarded, expected);
    assert!(started.elapsed() < Duration::from_secs(5));
    wait_for(|| {
        let log = bridge.log.lock().unwrap();
        log.discards
            .iter()
            .any(|frame| frame["reason"] == "timeout")
            .then_some(())
    })
    .await;
    let log = bridge.stop().await;
    assert!(store.recordings().is_empty());
    assert!(log.commits.is_empty());
    assert!(metric_has_labels(
        &RECORDING_ERRORS,
        &[
            ("stage", "ready"),
            ("reason", "timeout"),
            ("remote_code", "none"),
        ],
    ));
    upstream.abort();
}

#[tokio::test]
async fn commit_timeout_discards_without_row() {
    let clean = mp3_stream(500_000);
    let body = standard_stream(&clean, 8192, "Commit - Track", "Commit - Next");
    let (url, upstream) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 8192\r\nConnection: close\r\n\r\n",
        body,
        Duration::ZERO,
    )
    .await;
    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let store = enabled_owner_store(owner(), true).await;
    let hub = hub_with_timeouts(200, 120, 200);
    let app = base_builder(url, bridge_store, store.clone(), hub).build();
    let server = spawn_server(app.clone()).await;
    let config = DriverConfig {
        commit: CommitMode::NoAck,
        ..DriverConfig::default()
    };
    let bridge = connect_bridge(server.address, OWNER_BRIDGE_TOKEN, &["passthrough"], config).await;
    let (status, _) = stream_body(&app, Auth::Native, false).await;
    assert_eq!(status, StatusCode::OK);
    wait_for(|| {
        let log = bridge.log.lock().unwrap();
        (!log.commits.is_empty()
            && log
                .discards
                .iter()
                .any(|frame| frame["reason"] == "timeout"))
        .then_some(())
    })
    .await;
    let log = bridge.stop().await;
    assert!(store.recordings().is_empty());
    assert!(!log.commits.is_empty());
    assert!(metric_has_labels(
        &RECORDING_ERRORS,
        &[
            ("stage", "commit"),
            ("reason", "timeout"),
            ("remote_code", "none"),
        ],
    ));
    upstream.abort();
}

#[tokio::test]
async fn bridge_disconnect_mid_track_discards_and_audio_continues() {
    let clean = mp3_stream(500_000);
    let metaint = 8192;
    let titles: Vec<String> = (0..clean.len() / metaint)
        .map(|index| {
            if index == 0 {
                "Baseline - Disconnect".to_owned()
            } else {
                "Active - Disconnect".to_owned()
            }
        })
        .collect();
    let body = icy_interleave(&clean, metaint, &titles);
    let expected = body.clone();
    let split = {
        let mut first = Vec::new();
        for index in 0..4 {
            first.extend_from_slice(&clean[index * metaint..(index + 1) * metaint]);
            first.extend_from_slice(&icy_block(&titles[index]));
        }
        first.len()
    };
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
    let app = base_builder(url, bridge_store, store.clone(), hub.clone()).build();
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
        (!log.starts.is_empty()).then_some(())
    })
    .await;
    assert!(hub.disconnect_owner(owner()));
    gate.send(true).unwrap();
    let (status, forwarded) = stream_task.await.unwrap();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(forwarded, expected);
    wait_for(|| (metric_sum(&RECORDING_DISCARDED, "reason", "disconnected") > 0).then_some(()))
        .await;
    let log = bridge.stop().await;
    assert!(store.recordings().is_empty());
    assert!(log.commits.is_empty());
    assert!(metric_has_labels(
        &RECORDING_ERRORS,
        &[
            ("stage", "chunk"),
            ("reason", "disconnected"),
            ("remote_code", "none"),
        ],
    ));
    upstream.abort();
}
