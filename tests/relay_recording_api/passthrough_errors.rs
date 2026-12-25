//! Passthrough bridge-reported error and bad-ready handling tests.

use std::{sync::Arc, time::Duration};

use axum::http::StatusCode;
use rockserver::{http::RecordingBridgeHub, metrics::RECORDING_ERRORS};

use super::common::*;
use super::driver::{DriverConfig, ReadyMode, connect_bridge};
#[tokio::test]
async fn remote_error_and_bad_ready_do_not_persist_rows() {
    for (mode, expected_reason) in [
        (
            ReadyMode::RemoteError("bridge_denied".into()),
            "remote_error",
        ),
        (ReadyMode::BadReady, "bad_ready"),
    ] {
        let clean = mp3_stream(500_000);
        let body = standard_stream(&clean, 8192, "Error - Track", "Error - Next");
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
        let config = DriverConfig {
            ready: mode,
            ..DriverConfig::default()
        };
        let bridge =
            connect_bridge(server.address, OWNER_BRIDGE_TOKEN, &["passthrough"], config).await;
        let (status, _) = stream_body(&app, Auth::Native, false).await;
        assert_eq!(status, StatusCode::OK);
        wait_for(|| {
            let log = bridge.log.lock().unwrap();
            (!log.finishes.is_empty()).then_some(())
        })
        .await;
        if expected_reason == "bad_ready" {
            wait_for(|| {
                let log = bridge.log.lock().unwrap();
                log.discards
                    .iter()
                    .any(|frame| frame["reason"] == "bad_ready")
                    .then_some(())
            })
            .await;
        } else {
            wait_for(|| {
                metric_has_labels(
                    &RECORDING_ERRORS,
                    &[
                        ("stage", "ready"),
                        ("reason", "remote_error"),
                        ("remote_code", "bridge_denied"),
                    ],
                )
                .then_some(())
            })
            .await;
        }
        let log = bridge.stop().await;
        assert!(store.recordings().is_empty());
        assert!(log.commits.is_empty());
        if expected_reason == "bad_ready" {
            assert!(log.discards.iter().any(|f| f["reason"] == "bad_ready"));
        } else {
            assert!(log.discards.iter().all(|f| f["reason"] != "remote_error"));
            assert!(metric_has_labels(
                &RECORDING_ERRORS,
                &[
                    ("stage", "ready"),
                    ("reason", "remote_error"),
                    ("remote_code", "bridge_denied"),
                ],
            ));
        }
        upstream.abort();
    }
}
