//! Per-device quota coverage for the device-session catalog API.

use std::sync::Arc;

use axum::http::{StatusCode, header};
use uuid::Uuid;

use rockserver::auth::ActiveSession;

use super::common::*;

#[tokio::test]
async fn browse_rate_limit_is_per_device() {
    let first_device = Uuid::new_v4();
    let second_device = Uuid::new_v4();
    let mut resolver = FakeResolver::for_device(FIRST_DEVICE_TOKEN, first_device);
    resolver.sessions.push((
        hash_of(SECOND_DEVICE_TOKEN),
        ActiveSession {
            session_id: Uuid::new_v4(),
            user_id: Uuid::new_v4(),
            device_id: second_device,
        },
    ));
    let app = app_with_built_in_catalog(Arc::new(resolver));

    for _ in 0..20 {
        let (status, _, _) = get(app.clone(), BROWSE_PATH, Some(FIRST_DEVICE_TOKEN)).await;
        assert_eq!(status, StatusCode::OK);
    }
    let (status, headers, body) = get(app.clone(), BROWSE_PATH, Some(FIRST_DEVICE_TOKEN)).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body["code"], "rate_limited");
    assert_eq!(body["details"]["limit_scope"], "device");
    assert!(headers.contains_key(header::RETRY_AFTER));

    // The chatty first device must not consume the second device's quota.
    let (status, _, _) = get(app, BROWSE_PATH, Some(SECOND_DEVICE_TOKEN)).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn search_rate_limit_matches_the_public_search_quota() {
    let app = app_with_built_in_catalog(Arc::new(FakeResolver::for_device(
        FIRST_DEVICE_TOKEN,
        Uuid::new_v4(),
    )));

    for _ in 0..60 {
        let (status, _, _) = get(
            app.clone(),
            &format!("{SEARCH_PATH}?q=rock"),
            Some(FIRST_DEVICE_TOKEN),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
    }
    let (status, _, body) = get(
        app,
        &format!("{SEARCH_PATH}?q=rock"),
        Some(FIRST_DEVICE_TOKEN),
    )
    .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body["details"]["limit_scope"], "device");
}
