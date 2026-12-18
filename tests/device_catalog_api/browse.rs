//! Browse-route coverage for the device-session catalog API.

use std::sync::Arc;

use axum::http::{StatusCode, header};
use serde_json::json;
use uuid::Uuid;

use super::common::*;

#[tokio::test]
async fn browse_returns_one_bounded_stream_free_page() {
    let app = app_with_built_in_catalog(Arc::new(FakeResolver::for_device(
        FIRST_DEVICE_TOKEN,
        Uuid::new_v4(),
    )));

    let (status, headers, page) = get(app, BROWSE_PATH, Some(FIRST_DEVICE_TOKEN)).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert!(headers.contains_key("x-request-id"));
    assert!(page["request_id"].as_str().is_some_and(|id| !id.is_empty()));
    let stations = page["stations"].as_array().unwrap();
    assert_eq!(
        stations.len(),
        20,
        "the default page must be exactly 20 of 41 stations"
    );
    for station in stations {
        for forbidden in ["stream_url", "score", "reason", "provider_id"] {
            assert!(
                station.get(forbidden).is_none(),
                "device pages must never expose {forbidden}"
            );
        }
        assert!(station["id"].as_str().is_some_and(|id| !id.is_empty()));
        assert!(
            station["name"]
                .as_str()
                .is_some_and(|name| !name.is_empty())
        );
        assert!(station["health"].as_str().is_some());
    }
    let next_cursor = page["next_cursor"]
        .as_str()
        .expect("a full page must offer a cursor");
    assert!(
        next_cursor.len() <= 512
            && next_cursor
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    );
    assert_eq!(
        next_cursor,
        stations.last().unwrap()["id"].as_str().unwrap()
    );
}

#[tokio::test]
async fn browse_paginates_strictly_after_the_stable_cursor() {
    let app = app_with_built_in_catalog(Arc::new(FakeResolver::for_device(
        FIRST_DEVICE_TOKEN,
        Uuid::new_v4(),
    )));

    let mut seen: Vec<String> = Vec::new();
    let mut cursor: Option<String> = None;
    let mut terminated = false;
    for _ in 0..30 {
        let uri = match &cursor {
            Some(cursor) => format!("{BROWSE_PATH}?limit=5&cursor={cursor}"),
            None => format!("{BROWSE_PATH}?limit=5"),
        };
        let (status, _, page) = get(app.clone(), &uri, Some(FIRST_DEVICE_TOKEN)).await;
        assert_eq!(status, StatusCode::OK);
        for id in station_ids(&page) {
            assert!(
                !seen.iter().any(|seen_id| seen_id == id),
                "no station may repeat"
            );
            if let Some(last) = cursor.as_ref() {
                assert!(
                    id > last.as_str(),
                    "pages must start strictly after the cursor"
                );
            }
            seen.push(id.to_owned());
        }
        match page["next_cursor"].as_str() {
            Some(next) => cursor = Some(next.to_owned()),
            None => {
                terminated = true;
                break;
            }
        }
    }
    assert_eq!(
        seen.len(),
        41,
        "walking the cursor must cover the whole catalog"
    );
    assert!(terminated, "the walk must terminate with a null cursor");
}

#[tokio::test]
async fn browse_rejects_unknown_and_oversized_parameters() {
    let app = app_with_built_in_catalog(Arc::new(FakeResolver::for_device(
        FIRST_DEVICE_TOKEN,
        Uuid::new_v4(),
    )));

    for uri in [
        format!("{BROWSE_PATH}?limit=0"),
        format!("{BROWSE_PATH}?limit=21"),
        format!("{BROWSE_PATH}?limit=-1"),
        format!("{BROWSE_PATH}?limit=abc"),
        format!("{BROWSE_PATH}?cursor="),
        format!("{BROWSE_PATH}?cursor=has%20space"),
        format!("{BROWSE_PATH}?cursor=bad%24symbol"),
        format!("{BROWSE_PATH}?cursor={}", "a".repeat(513)),
        format!("{BROWSE_PATH}?unknown=1"),
    ] {
        let (status, _, body) = get(app.clone(), &uri, Some(FIRST_DEVICE_TOKEN)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "invalid uri: {uri}");
        assert_eq!(body["code"], "malformed_request");
        assert!(body["request_id"].as_str().is_some_and(|id| !id.is_empty()));
    }

    // A maximum-length well-formed cursor stays accepted even when it matches no station.
    let (status, _, page) = get(
        app,
        &format!("{BROWSE_PATH}?cursor={}", "z".repeat(512)),
        Some(FIRST_DEVICE_TOKEN),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["stations"], json!([]));
    assert!(page["next_cursor"].is_null());
}

#[tokio::test]
async fn browse_requires_an_active_device_session() {
    let app = app_with_built_in_catalog(Arc::new(FakeResolver::rejecting()));

    let (status, headers, body) = get(app.clone(), BROWSE_PATH, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(headers[header::WWW_AUTHENTICATE], "Bearer");
    assert_eq!(body["code"], "authentication_required");

    // An expired or revoked session resolves to no session and must fail identically.
    let (status, _, body) = get(app, BROWSE_PATH, Some("expired-or-revoked-token")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "authentication_required");
}

#[tokio::test]
async fn browse_reports_unavailable_authentication_as_retryable() {
    let app = app_with_built_in_catalog(Arc::new(FakeResolver::unavailable()));

    let (status, headers, body) = get(app, BROWSE_PATH, Some(FIRST_DEVICE_TOKEN)).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "control_auth_unavailable");
    assert!(headers.contains_key(header::RETRY_AFTER));
}

#[tokio::test]
async fn browse_serves_metadata_even_when_stream_urls_are_unusable() {
    let app = app_with_fixed_streams(
        Arc::new(FakeResolver::for_device(FIRST_DEVICE_TOKEN, Uuid::new_v4())),
        std::time::Duration::from_secs(5),
    );

    let (status, _, page) = get(app, BROWSE_PATH, Some(FIRST_DEVICE_TOKEN)).await;

    assert_eq!(status, StatusCode::OK);
    let ids = station_ids(&page);
    assert_eq!(ids, vec!["station-broken-001", "station-legacy-002"]);
    for station in page["stations"].as_array().unwrap() {
        assert!(station.get("stream_url").is_none());
        assert_eq!(station["health"], "healthy");
    }
    assert!(page["next_cursor"].is_null(), "a short page ends the walk");
}
