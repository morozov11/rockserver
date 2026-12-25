//! Log privacy and bounded metric label tests for relay track recording.

use std::{
    io::Write,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::http::StatusCode;
use rockserver::metrics::{
    RECORDING_BYTES, RECORDING_DISCARDED, RECORDING_ERRORS, RECORDING_FINALIZED, RECORDING_STARTED,
    Registry,
};
use sha2::{Digest, Sha256};

use super::common::*;
use super::driver::{DriverConfig, connect_bridge};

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
        .expect("capturing subscriber must install for the relay privacy guard");
    captured
}

#[tokio::test]
async fn relay_recording_logs_and_metrics_never_leak_private_markers() {
    let captured = install_capturing_subscriber();
    let raw_title = "PRIVACY-TITLE-MARKER-7731 - Privacy Song";
    let audio_marker = b"AUDIO-PRIVACY-MARKER-7731";
    let mut clean = mp3_stream(500_000);
    clean[100..100 + audio_marker.len()].copy_from_slice(audio_marker);
    let body = standard_stream(
        &clean,
        8192,
        raw_title,
        "PRIVACY-NEXT-TITLE-MARKER-7731 - Next",
    );
    let (url, upstream) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 8192\r\nConnection: close\r\n\r\n",
        body,
        Duration::ZERO,
    )
    .await;
    let bridge_store = Arc::new(FakeBridgeStore::new(owner(), OWNER_BRIDGE_TOKEN));
    let store = enabled_owner_store(owner(), true).await;
    let hub = rockserver::http::RecordingBridgeHub::default();
    let app = base_builder(url, bridge_store, store.clone(), hub).build();
    let server = spawn_server(app.clone()).await;
    let bridge = connect_bridge(
        server.address,
        OWNER_BRIDGE_TOKEN,
        &["passthrough"],
        DriverConfig::default(),
    )
    .await;
    let (status, _) = stream_body(&app, Auth::Native, true).await;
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
    let sha_hex: String = Sha256::digest(&log.chunks[&rows[0].id])
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();

    let logs = wait_for(|| {
        let bytes = captured.lock().unwrap().clone();
        (!bytes.is_empty()).then(|| String::from_utf8(bytes).unwrap())
    })
    .await;
    assert!(!logs.is_empty(), "request logs must be observable");
    for secret in [
        raw_title,
        "PRIVACY-NEXT-TITLE-MARKER-7731",
        "Privacy Song",
        "privacy-title-marker-7731",
        "recordings/",
        std::str::from_utf8(audio_marker).unwrap(),
        OWNER_BRIDGE_TOKEN,
        NATIVE_TOKEN,
        &sha_hex,
        "relative_path",
    ] {
        assert!(
            !logs.contains(secret),
            "sensitive relay recording marker `{secret}` leaked into logs:\n{logs}"
        );
    }

    assert!(
        metric_sum(&RECORDING_STARTED, "storage_mode", "passthrough") > 0,
        "started metric must be recorded"
    );
    assert!(
        metric_sum(&RECORDING_FINALIZED, "storage_mode", "passthrough") > 0,
        "finalized metric must be recorded"
    );
    assert!(
        metric_sum(&RECORDING_BYTES, "storage_mode", "passthrough") > 0,
        "bytes metric must be recorded"
    );
    let rows = Registry::global().snapshot();
    let recording_rows: Vec<_> = rows
        .iter()
        .filter(|row| {
            [
                RECORDING_STARTED,
                RECORDING_FINALIZED,
                RECORDING_DISCARDED,
                RECORDING_BYTES,
                RECORDING_ERRORS,
            ]
            .iter()
            .any(|metric| row.metric.name == metric.name)
        })
        .collect();
    assert!(!recording_rows.is_empty());
    for row in recording_rows {
        for (key, value) in &row.labels {
            assert!(
                matches!(
                    *key,
                    "storage_mode" | "reason" | "stage" | "remote_code" | "series"
                ),
                "unexpected recording metric label key `{key}`"
            );
            for forbidden in [
                "PRIVACY-TITLE",
                "privacy-title",
                "recordings/",
                "AUDIO-PRIVACY",
                OWNER_BRIDGE_TOKEN,
                NATIVE_TOKEN,
            ] {
                assert!(
                    !value.contains(forbidden),
                    "private marker `{forbidden}` leaked into metric label value `{value}`"
                );
            }
        }
    }
    upstream.abort();
}
