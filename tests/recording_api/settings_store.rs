//! Recording setting PUT persistence, integration checks and storage failures.

use std::sync::Arc;

use axum::{Router, http::StatusCode};
use rockserver::{
    http::RecordingBridgeHub,
    recording::{InMemoryRecordingStore, RecordingStore},
};

use super::{
    common::*,
    fake::{FailingRecordingStore, resolver},
};

const PATH: &str = "/api/v1/browser/home-assistant/recording";

fn router_with(store: Option<Arc<dyn RecordingStore>>) -> Router {
    build_router(store, None, RecordingBridgeHub::default(), resolver())
}

fn put(cookie: &str, csrf: &str, body: &str) -> axum::http::Request<axum::body::Body> {
    SignedRequest::put(PATH, body)
        .cookie(Some(cookie))
        .csrf(Some(csrf))
        .build()
}

#[tokio::test]
async fn put_persists_only_the_owners_setting_and_returns_204() {
    let store = seeded_store().await;
    let store_dyn: Arc<dyn RecordingStore> = store.clone();
    let router = router_with(Some(store_dyn));

    let response = send(&router, put(COOKIE_A, CSRF_A, r#"{"enabled":true}"#)).await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(response.headers().get("cache-control").unwrap(), "no-store");
    assert_eq!(response.headers().get("x-request-id").unwrap(), REQUEST_ID);
    assert!(body_bytes(response).await.is_empty());
    assert!(store.record_tracks_enabled(OWNER_A).await.unwrap());
    assert!(!store.record_tracks_enabled(OWNER_B).await.unwrap());

    let response = send(&router, put(COOKIE_B, CSRF_B, r#"{"enabled":true}"#)).await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert!(store.record_tracks_enabled(OWNER_B).await.unwrap());
    assert!(store.record_tracks_enabled(OWNER_A).await.unwrap());

    let response = send(&router, put(COOKIE_A, CSRF_A, r#"{"enabled":false}"#)).await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert!(!store.record_tracks_enabled(OWNER_A).await.unwrap());
    assert!(
        store.record_tracks_enabled(OWNER_B).await.unwrap(),
        "disabling owner A must not affect owner B"
    );
}

#[tokio::test]
async fn put_rejects_missing_revoked_or_inactive_integrations_with_404() {
    let missing = Arc::new(InMemoryRecordingStore::new());
    missing.create_user(OWNER_A);
    let missing_store: Arc<dyn RecordingStore> = missing.clone();
    let router = router_with(Some(missing_store));
    let response = send(&router, put(COOKIE_A, CSRF_A, r#"{"enabled":true}"#)).await;
    let body = expect_error(response, StatusCode::NOT_FOUND, "integration_not_found").await;
    assert_eq!(body["message"], "Home Assistant is not connected.");
    assert_eq!(body["details"], serde_json::json!({}));
    assert!(!missing.record_tracks_enabled(OWNER_A).await.unwrap());

    let revoked = Arc::new(InMemoryRecordingStore::new());
    revoked.create_user(OWNER_A);
    revoked.provision_integration(OWNER_A);
    revoked.revoke_integration(OWNER_A);
    let revoked_store: Arc<dyn RecordingStore> = revoked.clone();
    let router = router_with(Some(revoked_store));
    let response = send(&router, put(COOKIE_A, CSRF_A, r#"{"enabled":true}"#)).await;
    expect_error(response, StatusCode::NOT_FOUND, "integration_not_found").await;
    assert!(!revoked.record_tracks_enabled(OWNER_A).await.unwrap());

    let deleted = Arc::new(InMemoryRecordingStore::new());
    deleted.create_user(OWNER_A);
    deleted.provision_integration(OWNER_A);
    deleted.delete_account(OWNER_A);
    let deleted_store: Arc<dyn RecordingStore> = deleted.clone();
    let router = router_with(Some(deleted_store));
    let response = send(&router, put(COOKIE_A, CSRF_A, r#"{"enabled":true}"#)).await;
    expect_error(response, StatusCode::NOT_FOUND, "integration_not_found").await;
    assert!(!deleted.record_tracks_enabled(OWNER_A).await.unwrap());
}

#[tokio::test]
async fn put_reports_missing_or_failing_recording_store_with_503() {
    let no_store = router_with(None);
    let response = send(&no_store, put(COOKIE_A, CSRF_A, r#"{"enabled":true}"#)).await;
    let body = expect_error(
        response,
        StatusCode::SERVICE_UNAVAILABLE,
        "integration_unavailable",
    )
    .await;
    assert_eq!(body["details"], serde_json::json!({}));

    let failing_store: Arc<dyn RecordingStore> = Arc::new(FailingRecordingStore);
    let failing = router_with(Some(failing_store));
    let response = send(&failing, put(COOKIE_A, CSRF_A, r#"{"enabled":true}"#)).await;
    let body = expect_error(
        response,
        StatusCode::SERVICE_UNAVAILABLE,
        "integration_unavailable",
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
}
