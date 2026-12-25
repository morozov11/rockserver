//! Recording list API auth, query-validation and storage-failure tests.

use std::sync::Arc;

use axum::{Router, http::StatusCode};
use rockserver::{
    http::{RecordingBridgeHub, RouterBuilder},
    recording::{
        InMemoryRecordingStore, NewTrackRecording, OutputFormat, RecordingError, RecordingOutcome,
        RecordingStore, SourceCodec, StorageMode, TrackRecordingListItem,
    },
};
use uuid::Uuid;

use super::{
    common::*,
    fake::{FailingRecordingStore, FakeBrowserResolver, resolver},
};

fn router_with_store(store: &Arc<InMemoryRecordingStore>) -> Router {
    let store: Arc<dyn RecordingStore> = store.clone();
    build_router(Some(store), None, RecordingBridgeHub::default(), resolver())
}

struct ExtremeTimestampStore;

#[async_trait::async_trait]
impl RecordingStore for ExtremeTimestampStore {
    async fn record_tracks_enabled(&self, _: Uuid) -> Result<bool, RecordingError> {
        Ok(false)
    }

    async fn set_record_tracks_enabled(&self, _: Uuid, _: bool) -> Result<bool, RecordingError> {
        Ok(false)
    }

    async fn insert_recording(
        &self,
        _: NewTrackRecording,
    ) -> Result<RecordingOutcome, RecordingError> {
        Err(RecordingError::Database)
    }

    async fn list_recordings_for_user(
        &self,
        _: Uuid,
        _: Option<&str>,
        _: usize,
        _: usize,
    ) -> Result<Vec<TrackRecordingListItem>, RecordingError> {
        Ok(vec![TrackRecordingListItem {
            id: Uuid::from_u128(1),
            station_id: "station-alpha".to_owned(),
            station_name: None,
            raw_title: "Extreme Timestamp".to_owned(),
            artist: None,
            title: None,
            storage_mode: StorageMode::Passthrough,
            source_codec: SourceCodec::Mp3,
            output_format: OutputFormat::Mp3,
            bitrate_bps: 128_000,
            started_at: time::Date::MIN.midnight().assume_utc(),
            duration_ms: 60_000,
            byte_size: 960_000,
            relative_path: "recordings/station-alpha/extreme.mp3".to_owned(),
        }])
    }
}

#[tokio::test]
async fn list_requires_trusted_proxy_cookie_and_available_auth_store() {
    let store = seeded_store().await;
    let router = router_with_store(&store);
    let path = "/api/v1/browser/recordings";

    let response = send(&router, browser_get(path, Some(COOKIE_A), None)).await;
    let body = expect_error(response, StatusCode::FORBIDDEN, "untrusted_request").await;
    assert_eq!(body["details"], serde_json::json!({}));

    let response = send(
        &router,
        browser_get(path, Some(COOKIE_A), Some("wrong-proxy-token")),
    )
    .await;
    expect_error(response, StatusCode::FORBIDDEN, "untrusted_request").await;

    let response = send(&router, browser_get(path, None, Some(PROXY_TOKEN))).await;
    expect_error(
        response,
        StatusCode::UNAUTHORIZED,
        "authentication_required",
    )
    .await;

    let response = send(
        &router,
        browser_get(path, Some("unknown-browser-cookie"), Some(PROXY_TOKEN)),
    )
    .await;
    expect_error(
        response,
        StatusCode::UNAUTHORIZED,
        "authentication_required",
    )
    .await;

    let failing_resolver = Arc::new(FakeBrowserResolver {
        fail_reads: true,
        fail_mutations: false,
    });
    let failing_resolver: Arc<dyn rockserver::auth::BrowserSessionResolver> = failing_resolver;
    let store_trait: Arc<dyn RecordingStore> = store.clone();
    let failing_auth = build_router(
        Some(store_trait.clone()),
        None,
        RecordingBridgeHub::default(),
        failing_resolver,
    );
    let response = send(
        &failing_auth,
        browser_get(path, Some(COOKIE_A), Some(PROXY_TOKEN)),
    )
    .await;
    let body = expect_error(
        response,
        StatusCode::SERVICE_UNAVAILABLE,
        "auth_unavailable",
    )
    .await;
    assert_eq!(body["details"], serde_json::json!({}));

    let unconfigured = RouterBuilder::new()
        .with_trusted_proxy_token(PROXY_TOKEN)
        .with_recording_store(store_trait)
        .build();
    let response = send(
        &unconfigured,
        browser_get(path, Some(COOKIE_A), Some(PROXY_TOKEN)),
    )
    .await;
    let body = expect_error(
        response,
        StatusCode::SERVICE_UNAVAILABLE,
        "auth_unavailable",
    )
    .await;
    assert_eq!(body["details"], serde_json::json!({}));
}

#[tokio::test]
async fn list_rejects_unknown_duplicate_malformed_and_out_of_range_query() {
    let store = seeded_store().await;
    let router = router_with_store(&store);
    let invalid_paths = [
        "/api/v1/browser/recordings?limit=0",
        "/api/v1/browser/recordings?limit=51",
        "/api/v1/browser/recordings?limit=abc",
        "/api/v1/browser/recordings?limit=-1",
        "/api/v1/browser/recordings?limit=",
        "/api/v1/browser/recordings?limit=1&limit=2",
        "/api/v1/browser/recordings?limit=+1",
        "/api/v1/browser/recordings?limit=1.0",
        "/api/v1/browser/recordings?limit=999999999999999999999999",
        "/api/v1/browser/recordings?offset=10001",
        "/api/v1/browser/recordings?offset=-1",
        "/api/v1/browser/recordings?offset=",
        "/api/v1/browser/recordings?offset=1&offset=2",
        "/api/v1/browser/recordings?unknown=1",
        "/api/v1/browser/recordings?user_id=00000000-0000-0000-0000-000000000001",
        "/api/v1/browser/recordings?device_id=1",
        "/api/v1/browser/recordings?station_id=",
        "/api/v1/browser/recordings?station_id=bad%0Avalue",
        "/api/v1/browser/recordings?station_id=bad%0Dvalue",
        "/api/v1/browser/recordings?station_id=bad%00value",
        "/api/v1/browser/recordings?station_id=one&station_id=two",
        "/api/v1/browser/recordings?limit=20&station_id=station-alpha&extra=true",
        "/api/v1/browser/recordings?station_id=%FF%FE",
        "/api/v1/browser/recordings?station_id=%ZZ",
        "/api/v1/browser/recordings?station_id=bad%",
        "/api/v1/browser/recordings?station_id=bad%2",
        "/api/v1/browser/recordings?station_id=%C3%28",
        "/api/v1/browser/recordings?limit=%FF",
        "/api/v1/browser/recordings?%FF=1",
    ];
    for path in invalid_paths {
        let response = send(
            &router,
            browser_get(path, Some(COOKIE_A), Some(PROXY_TOKEN)),
        )
        .await;
        let body = expect_error(response, StatusCode::BAD_REQUEST, "malformed_request").await;
        assert_eq!(body["details"], serde_json::json!({}), "path: {path}");
    }

    let long_station = format!("/api/v1/browser/recordings?station_id={}", "s".repeat(257));
    let response = send(
        &router,
        browser_get(&long_station, Some(COOKIE_A), Some(PROXY_TOKEN)),
    )
    .await;
    expect_error(response, StatusCode::BAD_REQUEST, "malformed_request").await;

    let max_station = format!("/api/v1/browser/recordings?station_id={}", "s".repeat(256));
    for path in [
        "/api/v1/browser/recordings?limit=1&offset=0",
        "/api/v1/browser/recordings?limit=50&offset=10000",
        max_station.as_str(),
        "/api/v1/browser/recordings?station_id=%D1%81%D1%82%D0%B0%D0%BD%D1%86%D0%B8%D1%8F",
    ] {
        let response = send(
            &router,
            browser_get(path, Some(COOKIE_A), Some(PROXY_TOKEN)),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK, "path: {path}");
    }
}

#[tokio::test]
async fn missing_or_failing_recording_store_returns_503_without_storage_details() {
    let no_store = build_router(None, None, RecordingBridgeHub::default(), resolver());
    let response = send(
        &no_store,
        browser_get(
            "/api/v1/browser/recordings",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    let body = expect_error(
        response,
        StatusCode::SERVICE_UNAVAILABLE,
        "service_unavailable",
    )
    .await;
    assert_eq!(body["details"], serde_json::json!({}));

    let failing_store: Arc<dyn RecordingStore> = Arc::new(FailingRecordingStore);
    let failing = build_router(
        Some(failing_store),
        None,
        RecordingBridgeHub::default(),
        resolver(),
    );
    let response = send(
        &failing,
        browser_get(
            "/api/v1/browser/recordings?limit=20&offset=0",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    let body = expect_error(
        response,
        StatusCode::SERVICE_UNAVAILABLE,
        "service_unavailable",
    )
    .await;
    let serialized = body.to_string();
    for forbidden in [
        "SQL",
        "sqlx",
        "postgres",
        "track_recordings",
        "Database",
        "RecordingError",
    ] {
        assert!(
            !serialized.contains(forbidden),
            "storage error leaked `{forbidden}`: {serialized}"
        );
    }

    // An unexpected unformattable store timestamp must not panic the HTTP path.
    let extreme_store: Arc<dyn RecordingStore> = Arc::new(ExtremeTimestampStore);
    let extreme = build_router(
        Some(extreme_store),
        None,
        RecordingBridgeHub::default(),
        resolver(),
    );
    let response = send(
        &extreme,
        browser_get(
            "/api/v1/browser/recordings?limit=20&offset=0",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    let body = expect_error(
        response,
        StatusCode::SERVICE_UNAVAILABLE,
        "service_unavailable",
    )
    .await;
    assert_eq!(body["details"], serde_json::json!({}));
}
