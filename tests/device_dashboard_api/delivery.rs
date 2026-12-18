//! Auth, owner isolation, ETag/revision idempotency, and sensitive-data coverage.

use std::sync::Arc;

use axum::http::{StatusCode, header};
use serde_json::Value;
use uuid::Uuid;

use super::common::*;

#[tokio::test]
async fn valid_owner_session_receives_only_its_snapshot_without_native_identifiers() {
    let owner_a = Uuid::new_v4();
    let owner_b = Uuid::new_v4();
    let resolver = Arc::new(FakeResolver::new(&[
        (PRIMARY_TOKEN, owner_a, Uuid::new_v4()),
        (SECONDARY_TOKEN, owner_b, Uuid::new_v4()),
    ]));
    let bridge = Arc::new(FakeBridgeStore::new(vec![
        (owner_a, owner_read("Owner A room", 17.4)),
        (owner_b, owner_read("Owner B room", 61.2)),
    ]));
    let router = build_router(resolver, bridge);

    let (status, headers, body) =
        get(router.clone(), DASHBOARD_PATH, Some(PRIMARY_TOKEN), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CACHE_CONTROL], "private, no-cache");
    assert_eq!(headers["x-dashboard-revision"], "1");
    let etag = headers[header::ETAG].to_str().unwrap().to_owned();
    assert!(etag.starts_with("\"sha256:") && etag.ends_with('"'));
    assert_eq!(body["etag"], etag);
    assert_eq!(body["revision"], 1);
    assert_eq!(body["snapshot"]["version"], 1);
    assert_eq!(body["snapshot"]["pc"]["items"][0]["value"], 17.4);
    assert_eq!(
        body["snapshot"]["home"]["items"][0]["label"],
        "Owner A room"
    );
    assert!(
        body["snapshot"]["home"]["items"][0]
            .get("native_id")
            .is_none(),
        "native provider IDs must never be serialized"
    );
    let serialized = body.to_string();
    for secret in [NATIVE_PC_ID, NATIVE_HOME_ID, NATIVE_WEATHER_ID] {
        assert!(
            !serialized.contains(secret),
            "payload must not expose native identifier {secret}"
        );
    }

    // The second account sees only its own snapshot even when it tries to name the first owner.
    let (status, _, other) = get(
        router.clone(),
        &format!("{DASHBOARD_PATH}?user_id={owner_a}"),
        Some(SECONDARY_TOKEN),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(other["code"], "malformed_request");

    let (status, _, other) = get(router, DASHBOARD_PATH, Some(SECONDARY_TOKEN), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(other["snapshot"]["pc"]["items"][0]["value"], 61.2);
    assert_eq!(
        other["snapshot"]["home"]["items"][0]["label"],
        "Owner B room"
    );
}

#[tokio::test]
async fn missing_revoked_unknown_and_unavailable_device_auth_are_rejected() {
    let resolver = Arc::new(FakeResolver::new(&[(
        PRIMARY_TOKEN,
        Uuid::new_v4(),
        Uuid::new_v4(),
    )]));
    let bridge = Arc::new(FakeBridgeStore::new(Vec::new()));
    let router = build_router(resolver, bridge);

    let (status, headers, body) = get(router.clone(), DASHBOARD_PATH, None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "authentication_required");
    assert_eq!(headers[header::WWW_AUTHENTICATE], "Bearer");

    // A revoked, expired, or unknown session resolves to no active native session.
    let (status, headers, body) = get(
        router.clone(),
        DASHBOARD_PATH,
        Some("revoked-or-expired-token"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["code"], "authentication_required");
    assert_eq!(headers[header::WWW_AUTHENTICATE], "Bearer");

    let unavailable = build_router(
        Arc::new(FakeResolver::unavailable()),
        Arc::new(FakeBridgeStore::new(Vec::new())),
    );
    let (status, headers, body) = get(unavailable, DASHBOARD_PATH, Some(PRIMARY_TOKEN), None).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "control_auth_unavailable");
    assert!(headers.contains_key(header::RETRY_AFTER));
}

#[tokio::test]
async fn identical_snapshots_return_304_and_content_changes_advance_revision() {
    let owner = Uuid::new_v4();
    let resolver = Arc::new(FakeResolver::new(&[(PRIMARY_TOKEN, owner, Uuid::new_v4())]));
    let bridge = Arc::new(FakeBridgeStore::new(vec![(
        owner,
        owner_read("Owner A room", 17.4),
    )]));
    let router = build_router(resolver, bridge.clone());

    let (status, headers, first) =
        get(router.clone(), DASHBOARD_PATH, Some(PRIMARY_TOKEN), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first["revision"], 1);
    let first_etag = headers[header::ETAG].to_str().unwrap().to_owned();
    assert_eq!(first["etag"], first_etag);

    // Identical content revalidates as 304 with the same strong validator and revision.
    let (status, headers, body) = request(
        router.clone(),
        DASHBOARD_PATH,
        Some(PRIMARY_TOKEN),
        Some(&first_etag),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(body.is_empty());
    assert_eq!(headers[header::ETAG], first_etag);
    assert_eq!(headers["x-dashboard-revision"], "1");
    assert_eq!(headers[header::CACHE_CONTROL], "private, no-cache");
    assert!(headers.contains_key("x-request-id"));

    // Weak/list validators and wildcard also skip the body.
    let (status, _, body) = request(
        router.clone(),
        DASHBOARD_PATH,
        Some(PRIMARY_TOKEN),
        Some(&format!("W/{first_etag}")),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(body.is_empty());
    let (status, _, body) = request(
        router.clone(),
        DASHBOARD_PATH,
        Some(PRIMARY_TOKEN),
        Some("*"),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(body.is_empty());

    // Without conditional validation the same content still keeps revision 1.
    let (status, _, repeated) =
        get(router.clone(), DASHBOARD_PATH, Some(PRIMARY_TOKEN), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(repeated["revision"], 1);
    assert_eq!(repeated["etag"], first_etag);

    // Changing an allowed section advances the owner's monotonic revision and ETag.
    bridge.set_owner(owner, owner_read("Owner A room", 42.0));
    let (status, headers, changed) = get(
        router.clone(),
        DASHBOARD_PATH,
        Some(PRIMARY_TOKEN),
        Some(&first_etag),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(changed["revision"], 2);
    assert_eq!(changed["snapshot"]["pc"]["items"][0]["value"], 42.0);
    let second_etag = headers[header::ETAG].to_str().unwrap().to_owned();
    assert_ne!(second_etag, first_etag);
    assert_eq!(changed["etag"], second_etag);
    assert_eq!(headers["x-dashboard-revision"], "2");

    // Unavailable integration data is an explicit contract snapshot, not an error.
    bridge.set_owner(owner, rockserver::ha_bridge::OwnerHaRead::disconnected());
    let (status, _, unavailable) =
        get(router.clone(), DASHBOARD_PATH, Some(PRIMARY_TOKEN), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(unavailable["revision"], 3);
    assert_eq!(unavailable["snapshot"]["weather"]["status"], "unavailable");
    assert!(unavailable["snapshot"]["weather"]["current"].is_null());
    assert_eq!(
        unavailable["snapshot"]["pc"]["items"][0]["value"],
        Value::Null
    );
    assert_eq!(unavailable["snapshot"]["home"]["status"], "unavailable");
}
