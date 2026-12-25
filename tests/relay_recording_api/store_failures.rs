//! Metadata store failure and timeout behavior for completed recording commits.

use std::{sync::Arc, time::Duration};

use axum::http::StatusCode;
use rockserver::{http::RecordingBridgeHub, metrics::RECORDING_ERRORS};

use super::common::*;
use super::driver::{DriverConfig, connect_bridge};
use super::stores::{ObservedRecordingStore, StoreMode};
#[tokio::test]
async fn recording_store_insert_error_is_metric_only_without_panic() {
    let clean = mp3_stream(500_000);
    let body = standard_stream(&clean, 8192, "StoreError - Track", "StoreError - Next");
    let (url, upstream) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 8192\r\nConnection: close\r\n\r\n",
        body,
        Duration::ZERO,
    )
    .await;
    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let inner = enabled_owner_store(owner(), true).await;
    let observed = Arc::new(ObservedRecordingStore::new(Arc::clone(&inner)));
    observed.set_mode(StoreMode::FailInsert);
    let hub = RecordingBridgeHub::default();
    let app = base_builder(url, bridge_store, observed.clone(), hub).build();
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
        metric_has_labels(
            &RECORDING_ERRORS,
            &[
                ("stage", "store"),
                ("reason", "database"),
                ("remote_code", "none"),
            ],
        )
        .then_some(())
    })
    .await;
    let log = bridge.stop().await;
    assert!(inner.recordings().is_empty());
    assert_eq!(
        log.commits.len(),
        1,
        "bridge commit succeeded before the store failed"
    );
    upstream.abort();
}

#[tokio::test]
async fn slow_recording_store_insert_times_out_and_reports_unknown_outcome() {
    let clean = mp3_stream(500_000);
    let body = standard_stream(&clean, 8192, "SlowStore - Track", "SlowStore - Next");
    let (url, upstream) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 8192\r\nConnection: close\r\n\r\n",
        body,
        Duration::ZERO,
    )
    .await;
    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let inner = enabled_owner_store(owner(), true).await;
    let observed = Arc::new(ObservedRecordingStore::new(Arc::clone(&inner)));
    observed.set_mode(StoreMode::SlowInsert(Duration::from_millis(600)));
    let hub = hub_with_timeouts(200, 200, 100);
    let app = base_builder(url, bridge_store, observed.clone(), hub).build();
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
        metric_has_labels(
            &RECORDING_ERRORS,
            &[
                ("stage", "store"),
                ("reason", "timeout"),
                ("remote_code", "none"),
            ],
        )
        .then_some(())
    })
    .await;
    let log = bridge.stop().await;
    assert!(inner.recordings().is_empty());
    assert_eq!(log.commits.len(), 1);
    upstream.abort();
}
