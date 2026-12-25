//! Audit guard: recording HTTP logs must not contain raw titles, paths, cookies,
//! CSRF proofs, proxy tokens, owner identifiers or rejected request-body text.

#[path = "recording_api/common.rs"]
mod common;
#[path = "recording_api/fake.rs"]
mod fake;

use std::{
    io::Write,
    sync::{Arc, Mutex},
};

use axum::http::StatusCode;
use rockserver::{http::RecordingBridgeHub, recording::RecordingStore};

use common::*;
use fake::resolver;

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
    let _ = tracing::subscriber::set_global_default(subscriber);
    captured
}

#[tokio::test]
async fn recording_endpoints_never_log_titles_paths_credentials_or_bodies() {
    let captured = install_capturing_subscriber();
    let store = seeded_store().await;
    let store_dyn: Arc<dyn RecordingStore> = store;
    let router = build_router(
        Some(store_dyn),
        None,
        RecordingBridgeHub::default(),
        resolver(),
    );

    let response = send(
        &router,
        browser_get(
            "/api/v1/browser/recordings?limit=20&offset=0",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["recordings"].as_array().unwrap().len(), 3);

    let response = send(
        &router,
        SignedRequest::put(
            "/api/v1/browser/home-assistant/recording",
            r#"{"enabled":true,"raw_title":"unique-raw-body-marker-8841"}"#,
        )
        .build(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    let logs = String::from_utf8_lossy(&captured.lock().unwrap().clone()).into_owned();
    assert!(
        !logs.is_empty(),
        "expected tracing output proving the capturing subscriber was active"
    );
    assert!(
        logs.contains("browser_recordings") || logs.contains("browser track recordings served"),
        "expected the recording endpoint log record: {logs}"
    );
    let owner_a = OWNER_A.to_string();
    let owner_b = OWNER_B.to_string();
    for marker in [
        "Late Artist - Late Song",
        "Middle Raw Title",
        "Early Artist - Early Song",
        "Foreign Artist - Foreign Title",
        "recordings/station-alpha/late.mp3",
        "recordings/station-missing/middle.aac",
        "unique-raw-body-marker-8841",
        COOKIE_A,
        COOKIE_B,
        CSRF_A,
        CSRF_B,
        PROXY_TOKEN,
        owner_a.as_str(),
        owner_b.as_str(),
        HA_TOKEN_A,
        HA_TOKEN_B,
    ] {
        assert!(
            !logs.contains(marker),
            "recording logs leaked `{marker}`: {logs}"
        );
    }
}
