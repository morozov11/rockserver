//! Search-route coverage for the device-session catalog API.

use std::sync::Arc;
use std::time::Duration;

use axum::http::{StatusCode, header};
use uuid::Uuid;

use rockserver::http::router_with_search_service_and_native_session_resolver;
use rockserver::search::SearchService;

use super::common::*;

#[tokio::test]
async fn search_returns_one_ranked_stream_free_page() {
    let app = app_with_built_in_catalog(Arc::new(FakeResolver::for_device(
        FIRST_DEVICE_TOKEN,
        Uuid::new_v4(),
    )));

    let (status, headers, page) = get(
        app,
        &format!("{SEARCH_PATH}?q=rock"),
        Some(FIRST_DEVICE_TOKEN),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert!(
        page.get("next_cursor").is_none(),
        "ranked search is not cursorable"
    );
    let stations = page["stations"].as_array().unwrap();
    assert!(!stations.is_empty());
    assert!(stations.len() <= 20);
    for station in stations {
        for forbidden in ["stream_url", "score", "reason", "provider_id"] {
            assert!(
                station.get(forbidden).is_none(),
                "search must never expose {forbidden}"
            );
        }
    }
}

#[tokio::test]
async fn search_rejects_unknown_oversized_and_whitespace_queries() {
    let app = app_with_built_in_catalog(Arc::new(FakeResolver::for_device(
        FIRST_DEVICE_TOKEN,
        Uuid::new_v4(),
    )));

    for uri in [
        SEARCH_PATH.to_owned(),
        format!("{SEARCH_PATH}?q=%20%20%20"),
        format!("{SEARCH_PATH}?q={}", "r".repeat(129)),
        format!("{SEARCH_PATH}?q=rock&limit=0"),
        format!("{SEARCH_PATH}?q=rock&limit=21"),
        format!("{SEARCH_PATH}?q=rock&locale=not%20a%20locale"),
        format!("{SEARCH_PATH}?q=rock&unknown=1"),
    ] {
        let (status, _, body) = get(app.clone(), &uri, Some(FIRST_DEVICE_TOKEN)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "invalid uri: {uri}");
        assert_eq!(body["code"], "malformed_request");
        assert!(body["request_id"].as_str().is_some_and(|id| !id.is_empty()));
    }

    let (status, _, page) = get(
        app,
        &format!("{SEARCH_PATH}?q={}&limit=20", "r".repeat(128)),
        Some(FIRST_DEVICE_TOKEN),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "a 128-character query stays accepted"
    );
    assert!(page["stations"].as_array().unwrap().len() <= 20);
}

#[tokio::test]
async fn search_requires_an_active_device_session() {
    let app = app_with_built_in_catalog(Arc::new(FakeResolver::rejecting()));

    let (status, _, body) = get(app.clone(), &format!("{SEARCH_PATH}?q=rock"), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "authentication_required");

    let (status, _, _) = get(app, &format!("{SEARCH_PATH}?q=rock"), Some("unknown-token")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn search_maps_repository_timeouts_to_a_retryable_unavailable_response() {
    let resolver = Arc::new(FakeResolver::for_device(FIRST_DEVICE_TOKEN, Uuid::new_v4()));
    let app = router_with_search_service_and_native_session_resolver(
        SearchService::new(Arc::new(FixedStreamRepository {
            stations: vec![station(
                "station-slow-001",
                "Slow Rock",
                "https://ok.example/s",
                &["rock"],
            )],
            search_delay: Some(Duration::from_millis(200)),
        })),
        Duration::from_millis(10),
        resolver,
    );

    let (status, _, body) = get(
        app,
        &format!("{SEARCH_PATH}?q=rock"),
        Some(FIRST_DEVICE_TOKEN),
    )
    .await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "service_unavailable");
    assert_eq!(body["details"]["timeout_ms"], 10);
}
