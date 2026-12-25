//! Listening-history read API auth, query-validation, and error tests.

use std::sync::Arc;

use async_trait::async_trait;
use axum::http::StatusCode;
use rockserver::{
    http::RouterBuilder,
    listening::{
        ListeningError, ListeningEvent, ListeningSongObservation, ListeningStationSummary,
        ListeningStore, RecordOutcome, SessionSweep,
    },
};
use time::OffsetDateTime;
use uuid::Uuid;

use super::common::*;

struct ExtremeTimestampListeningStore;

#[async_trait]
impl ListeningStore for ExtremeTimestampListeningStore {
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
            station_id: "station-alpha".into(),
            station_name: Some("Alpha Radio".into()),
            last_observed_at: time::Date::MIN.midnight().assume_utc(),
        }])
    }

    async fn list_songs_for_user(
        &self,
        _: Uuid,
        _: Option<&str>,
        _: usize,
        _: usize,
    ) -> Result<Vec<ListeningSongObservation>, ListeningError> {
        let extreme = time::Date::MIN.midnight().assume_utc();
        Ok(vec![ListeningSongObservation {
            id: Uuid::from_u128(1),
            station_id: "station-alpha".into(),
            station_name: Some("Alpha Radio".into()),
            raw_title: "Extreme Timestamp".into(),
            artist: None,
            title: None,
            observed_from: extreme,
            observed_until: Some(extreme),
        }])
    }
}

#[tokio::test]
async fn endpoints_require_trusted_proxy_browser_cookie_and_auth_store() {
    let store = seeded_store().await;
    let router = default_router(&store);

    for path in [
        "/api/v1/browser/listening/stations",
        "/api/v1/browser/listening/songs",
    ] {
        let response = send(&router, browser_request(path, Some(COOKIE_A), None)).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        let body = json_body(response).await;
        assert_eq!(body["code"], "untrusted_request");
        assert_eq!(body["details"], serde_json::json!({}));
        assert!(body["request_id"].as_str().is_some());

        let response = send(
            &router,
            browser_request(path, Some(COOKIE_A), Some("wrong-proxy")),
        )
        .await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);

        let response = send(&router, browser_request(path, None, Some(PROXY_TOKEN))).await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(json_body(response).await["code"], "authentication_required");

        let response = send(
            &router,
            browser_request(path, Some("unknown-cookie"), Some(PROXY_TOKEN)),
        )
        .await;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(json_body(response).await["code"], "authentication_required");
    }

    // No resolver and no account store configured.
    let no_auth_store = RouterBuilder::new()
        .with_trusted_proxy_token(PROXY_TOKEN)
        .with_listening_store(Arc::new(store.clone()))
        .build();
    let response = send(
        &no_auth_store,
        browser_request(
            "/api/v1/browser/listening/songs",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(json_body(response).await["code"], "auth_unavailable");
}

#[tokio::test]
async fn missing_or_failing_listening_store_returns_503_without_details() {
    let no_store = RouterBuilder::new()
        .with_browser_session_resolver(Arc::new(FakeBrowserResolver))
        .with_trusted_proxy_token(PROXY_TOKEN)
        .build();
    let response = send(
        &no_store,
        browser_request(
            "/api/v1/browser/listening/songs",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    let body = json_body(response).await;
    assert_eq!(body["code"], "service_unavailable");
    assert_eq!(body["details"], serde_json::json!({}));

    let failing = router_with_store(Arc::new(FailingListeningStore));
    for path in [
        "/api/v1/browser/listening/stations",
        "/api/v1/browser/listening/songs",
    ] {
        let response = send(
            &failing,
            browser_request(path, Some(COOKIE_A), Some(PROXY_TOKEN)),
        )
        .await;
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        let body = json_body(response).await;
        assert_eq!(body["code"], "service_unavailable");
        let serialized = body.to_string();
        for secret in ["SQL", "sqlx", "postgres", "listening_track_observations"] {
            assert!(!serialized.contains(secret), "error leaked {secret}");
        }
    }

    let extreme = router_with_store(Arc::new(ExtremeTimestampListeningStore));
    for path in [
        "/api/v1/browser/listening/stations",
        "/api/v1/browser/listening/songs",
    ] {
        let response = send(
            &extreme,
            browser_request(path, Some(COOKIE_A), Some(PROXY_TOKEN)),
        )
        .await;
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        let body = json_body(response).await;
        assert_eq!(body["code"], "service_unavailable");
        assert_eq!(body["details"], serde_json::json!({}));
    }
}

#[tokio::test]
async fn malformed_query_parameters_are_rejected_with_400_contract() {
    let store = seeded_store().await;
    let router = default_router(&store);
    let invalid_paths = [
        "/api/v1/browser/listening/songs?limit=0",
        "/api/v1/browser/listening/songs?limit=51",
        "/api/v1/browser/listening/songs?limit=abc",
        "/api/v1/browser/listening/songs?limit=-1",
        "/api/v1/browser/listening/songs?limit=1&limit=2",
        "/api/v1/browser/listening/songs?offset=10001",
        "/api/v1/browser/listening/songs?offset=x",
        "/api/v1/browser/listening/songs?unknown=1",
        "/api/v1/browser/listening/songs?station_id=",
        "/api/v1/browser/listening/songs?station_id=bad%0Avalue",
        "/api/v1/browser/listening/songs?station_id=bad%0Dvalue",
        "/api/v1/browser/listening/songs?station_id=%FF%FE",
        "/api/v1/browser/listening/songs?station_id=%ZZ",
        "/api/v1/browser/listening/songs?station_id=bad%",
        "/api/v1/browser/listening/songs?station_id=bad%2",
        "/api/v1/browser/listening/songs?station_id=%C3%28",
        "/api/v1/browser/listening/songs?limit=%FF",
        "/api/v1/browser/listening/stations?station_id=station-alpha",
        "/api/v1/browser/listening/stations?limit=1&station_id=station-alpha",
        "/api/v1/browser/listening/stations?limit=0",
        "/api/v1/browser/listening/stations?offset=10001",
    ];
    for path in invalid_paths {
        let response = send(
            &router,
            browser_request(path, Some(COOKIE_A), Some(PROXY_TOKEN)),
        )
        .await;
        assert_eq!(
            response.status(),
            StatusCode::BAD_REQUEST,
            "path should be rejected: {path}"
        );
        let body = json_body(response).await;
        assert_eq!(body["code"], "malformed_request", "path: {path}");
        assert!(
            body["message"]
                .as_str()
                .is_some_and(|text| !text.is_empty())
        );
        assert!(
            body["request_id"]
                .as_str()
                .is_some_and(|text| !text.is_empty())
        );
        assert!(body["details"].is_object());
    }

    let long_station = format!(
        "/api/v1/browser/listening/songs?station_id={}",
        "s".repeat(257)
    );
    let response = send(
        &router,
        browser_request(&long_station, Some(COOKIE_A), Some(PROXY_TOKEN)),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(json_body(response).await["code"], "malformed_request");

    // Boundary values and valid station identifiers are accepted.
    for path in [
        "/api/v1/browser/listening/songs?limit=1&offset=0",
        "/api/v1/browser/listening/songs?limit=50&offset=10000",
        "/api/v1/browser/listening/songs?station_id=%D1%81%D1%82%D0%B0%D0%BD%D1%86%D0%B8%D1%8F",
        "/api/v1/browser/listening/stations?limit=50&offset=10000",
    ] {
        let response = send(
            &router,
            browser_request(path, Some(COOKIE_A), Some(PROXY_TOKEN)),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK, "path: {path}");
    }

    let response = send(
        &router,
        browser_request(
            "/api/v1/browser/listening/songs?station_id=unknown-station",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(json_body(response).await["items"], serde_json::json!([]));
}
