//! Polling `record_tracks_enabled` store errors/timeouts on a live relay recording.

use std::{sync::Arc, time::Duration};

use axum::http::StatusCode;
use rockserver::metrics::{RECORDING_DISCARDED, RECORDING_ERRORS};

use super::common::*;
use super::driver::{DriverConfig, connect_bridge};
use super::stores::{ObservedRecordingStore, StoreMode};

async fn poll_failure_discards_active_recording(mode: StoreMode, expected_reason: &str) {
    let metaint = 4096;
    let clean = mp3_stream(300_000);
    let titles: Vec<String> = (0..clean.len() / metaint)
        .map(|index| {
            if index == 0 {
                "Baseline - Poll".to_owned()
            } else {
                "Active - Poll".to_owned()
            }
        })
        .collect();
    let body = icy_interleave(&clean, metaint, &titles);
    let expected = body.clone();
    let mut first = Vec::new();
    for index in 0..8 {
        first.extend_from_slice(&clean[index * metaint..(index + 1) * metaint]);
        first.extend_from_slice(&icy_block(&titles[index]));
    }
    let split = first.len();
    let head = "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 4096\r\nConnection: close\r\n\r\n";
    let (url, gate, upstream) = gated_upstream(
        head,
        body[..split].to_vec(),
        body[split..].to_vec(),
        Duration::ZERO,
    )
    .await;
    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let inner = enabled_owner_store(owner(), true).await;
    let observed = Arc::new(ObservedRecordingStore::new(Arc::clone(&inner)));
    let hub = hub_with_timeouts(500, 500, 60);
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
    wait_for(|| {
        let log = bridge.log.lock().unwrap();
        (!log.starts.is_empty()).then_some(())
    })
    .await;
    observed.set_mode(mode);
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
    assert!(inner.recordings().is_empty());
    assert!(log.commits.is_empty());
    assert!(!log.starts.is_empty());
    assert!(
        log.discards
            .iter()
            .any(|frame| frame["reason"] == "interrupted")
    );
    assert!(metric_has_labels(
        &RECORDING_ERRORS,
        &[
            ("stage", "settings"),
            ("reason", expected_reason),
            ("remote_code", "none"),
        ],
    ));
    assert!(metric_sum(&RECORDING_DISCARDED, "reason", "interrupted") > 0);
    upstream.abort();
}

#[tokio::test]
async fn poll_settings_store_error_discards_active_recording() {
    poll_failure_discards_active_recording(StoreMode::FailEnabledReads, "store_error").await;
}

#[tokio::test]
async fn poll_settings_timeout_discards_active_recording() {
    poll_failure_discards_active_recording(StoreMode::HangEnabledReads, "timeout").await;
}
