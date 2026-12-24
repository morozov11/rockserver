//! Audit guard: relay listening-history logs must not contain titles, cookies,
//! bearer tokens, or upstream URLs.

#[path = "relay_listening_api/common.rs"]
mod common;

use std::{
    io::Write,
    sync::{Arc, Mutex},
    time::Duration,
};

use async_trait::async_trait;
use axum::http::{StatusCode, header};
use rockserver::listening::{
    ListeningError, ListeningEvent, ListeningSongObservation, ListeningStationSummary,
    ListeningStore, RecordOutcome, SessionSweep,
};
use time::OffsetDateTime;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use uuid::Uuid;

use common::*;

const TITLE_MARKER: &str = "unique-icy-title-marker-7731";
const UPSTREAM_MARKER: &str = "unique-upstream-path-marker-7731";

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

struct FailingStore;

#[async_trait]
impl ListeningStore for FailingStore {
    async fn apply(&self, _: ListeningEvent) -> Result<RecordOutcome, ListeningError> {
        Err(ListeningError::Database)
    }

    async fn close_stale_sessions(
        &self,
        _: OffsetDateTime,
    ) -> Result<SessionSweep, ListeningError> {
        Ok(SessionSweep::default())
    }

    async fn list_stations_for_user(
        &self,
        _: Uuid,
        _: usize,
        _: usize,
    ) -> Result<Vec<ListeningStationSummary>, ListeningError> {
        Ok(vec![ListeningStationSummary {
            station_id: "station".into(),
            station_name: Some("Safe Station".into()),
            last_observed_at: OffsetDateTime::UNIX_EPOCH,
        }])
    }

    async fn list_songs_for_user(
        &self,
        _: Uuid,
        _: Option<&str>,
        _: usize,
        _: usize,
    ) -> Result<Vec<ListeningSongObservation>, ListeningError> {
        Ok(vec![ListeningSongObservation {
            id: Uuid::from_u128(1),
            station_id: "station".into(),
            station_name: Some("Safe Station".into()),
            raw_title: TITLE_MARKER.into(),
            artist: Some("Safe Artist".into()),
            title: Some("Safe Title".into()),
            observed_from: OffsetDateTime::UNIX_EPOCH,
            observed_until: None,
        }])
    }
}

async fn upstream() -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut request = [0; 2048];
            let _ = socket.read(&mut request).await;
            socket
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 4\r\nConnection: close\r\n\r\n",
                )
                .await
                .unwrap();
            let body = icy_title_segment(b"ABCD", TITLE_MARKER);
            let _ = socket.write_all(&body).await;
            let _ = socket.write_all(b"EFGH\x00").await;
        }
    });
    (format!("http://{address}/{UPSTREAM_MARKER}"), task)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relay_listening_logs_do_not_leak_titles_cookies_tokens_or_upstream_urls() {
    let captured = install_capturing_subscriber();
    let (url, upstream_task) = upstream().await;
    let router = router_builder_with_listening_store(url, Arc::new(FailingStore)).build();

    // Browser cookie request.
    let mut request = axum::http::Request::get("/api/v1/stations/station/stream")
        .header(
            header::COOKIE,
            format!("rockserver_browser={BROWSER_COOKIE}"),
        )
        .header("x-rockserver-proxy", PROXY_TOKEN)
        .header("Icy-MetaData", "1")
        .body(axum::body::Body::empty())
        .unwrap();
    let response = send(&router, request).await;
    assert_eq!(response.status(), StatusCode::OK);
    let _ = http_body_util::BodyExt::collect(response.into_body())
        .await
        .unwrap()
        .to_bytes();

    // Native bearer request (the exact bearer value is already bounded by the test constant).
    request = axum::http::Request::get("/api/v1/stations/station/stream")
        .header(header::AUTHORIZATION, format!("Bearer {NATIVE_TOKEN}"))
        .header("Icy-MetaData", "1")
        .body(axum::body::Body::empty())
        .unwrap();
    let response = send(&router, request).await;
    assert_eq!(response.status(), StatusCode::OK);
    let _ = http_body_util::BodyExt::collect(response.into_body())
        .await
        .unwrap()
        .to_bytes();

    tokio::time::sleep(Duration::from_millis(100)).await;
    upstream_task.abort();

    // New read-only browser endpoints return the raw title in the JSON payload but must
    // never log the title, cookie, token, or any identifiers.
    for path in [
        "/api/v1/browser/listening/stations?limit=20&offset=0",
        "/api/v1/browser/listening/songs?limit=20&offset=0",
        "/api/v1/browser/listening/songs?station_id=station&limit=20&offset=0",
    ] {
        let response = send(
            &router,
            axum::http::Request::get(path)
                .header(
                    header::COOKIE,
                    format!("rockserver_browser={BROWSER_COOKIE}"),
                )
                .header("x-rockserver-proxy", PROXY_TOKEN)
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK, "path: {path}");
        let _ = http_body_util::BodyExt::collect(response.into_body())
            .await
            .unwrap()
            .to_bytes();
    }

    let logs = String::from_utf8(captured.lock().unwrap().clone()).unwrap();
    assert!(
        logs.contains("listening history event persistence failed"),
        "expected a safe persistence warning in logs, got:\n{logs}"
    );
    assert!(
        logs.contains("browser listening songs served"),
        "expected safe read endpoint log without identifiers, got:\n{logs}"
    );
    for secret in [
        TITLE_MARKER,
        BROWSER_COOKIE,
        NATIVE_TOKEN,
        UPSTREAM_MARKER,
        PROXY_TOKEN,
        "http://",
        "Safe Artist",
        "Safe Title",
    ] {
        assert!(
            !logs.contains(secret),
            "sensitive relay marker `{secret}` leaked into logs:\n{logs}"
        );
    }
}
