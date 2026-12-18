//! Per-device quota and error-shape coverage for the device dashboard API.

use std::sync::Arc;

use axum::http::{StatusCode, header};
use uuid::Uuid;

use super::common::*;

#[tokio::test]
async fn dashboard_polling_quota_is_per_device_and_errors_keep_the_contract_shape() {
    let first_owner = Uuid::new_v4();
    let second_owner = Uuid::new_v4();
    let first_device = Uuid::new_v4();
    let second_device = Uuid::new_v4();
    let resolver = Arc::new(FakeResolver::new(&[
        (PRIMARY_TOKEN, first_owner, first_device),
        (SECONDARY_TOKEN, second_owner, second_device),
    ]));
    let bridge = Arc::new(FakeBridgeStore::new(vec![
        (first_owner, owner_read("First room", 10.0)),
        (second_owner, owner_read("Second room", 20.0)),
    ]));
    let router = build_router(resolver, bridge);

    for _ in 0..20 {
        let (status, _, body) =
            get(router.clone(), DASHBOARD_PATH, Some(PRIMARY_TOKEN), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["revision"], 1);
    }
    let (status, headers, body) =
        get(router.clone(), DASHBOARD_PATH, Some(PRIMARY_TOKEN), None).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body["code"], "rate_limited");
    assert_eq!(body["message"], "Request rate limit exceeded.");
    assert_eq!(body["details"]["limit_scope"], "device");
    assert!(body["request_id"].as_str().is_some_and(|id| !id.is_empty()));
    assert_eq!(
        headers["x-request-id"],
        body["request_id"].as_str().unwrap()
    );
    assert!(headers.contains_key(header::RETRY_AFTER));

    // The chatty first device must not consume the second device's quota.
    let (status, _, body) = get(router.clone(), DASHBOARD_PATH, Some(SECONDARY_TOKEN), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["snapshot"]["pc"]["items"][0]["value"], 20.0);

    // Unknown query parameters are rejected before any owner lookup with the stable error shape.
    let (status, headers, body) = get(
        router,
        &format!("{DASHBOARD_PATH}?owner_id={first_owner}"),
        Some(SECONDARY_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "malformed_request");
    assert_eq!(body["details"]["field"], "query");
    assert!(body["request_id"].as_str().is_some_and(|id| !id.is_empty()));
    assert!(headers.contains_key("x-request-id"));
}
