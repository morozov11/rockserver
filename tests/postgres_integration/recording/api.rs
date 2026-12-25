//! Disposable PostgreSQL test for the browser recording read/settings/overview HTTP API.

use std::{env, sync::Arc};

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode},
};
use http_body_util::BodyExt;
use rockserver::{
    auth::{NewBrowserSession, SecretHash},
    ha_bridge::{BridgeStore, credential_hash},
    http::{RecordingBridgeHub, RouterBuilder},
    persistence::{PostgresAccountStore, PostgresHaBridgeStore, PostgresRecordingStore},
    recording::RecordingStore,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::common::{base, recording};

async fn browser_request(
    app: &Router,
    method: Method,
    uri: &str,
    body: Option<&str>,
    cookie: &str,
    csrf: Option<&str>,
) -> axum::response::Response {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("x-request-id", "pg-recording-api")
        .header("origin", "https://rockplatform.win")
        .header("x-forwarded-proto", "https")
        .header("x-rockserver-proxy", "test-proxy")
        .header("cookie", format!("rockserver_browser={cookie}"));
    if let Some(csrf) = csrf {
        builder = builder.header("x-csrf-token", csrf);
    }
    if body.is_some() {
        builder = builder.header("content-type", "application/json");
    }
    app.clone()
        .oneshot(
            builder
                .body(body.map_or_else(Body::empty, |text| Body::from(text.to_owned())))
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn response_json(response: axum::response::Response) -> Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing to a disposable PostgreSQL database"]
async fn browser_recording_api_uses_real_postgres_stores_and_csrf_session() {
    let url = env::var("TEST_DATABASE_URL").expect("isolated disposable database URL");
    let accounts = PostgresAccountStore::connect(&url).await.unwrap();
    let pool = PgPool::connect(&url).await.unwrap();
    let bridge_store = PostgresHaBridgeStore::from_pool(pool.clone());
    let recording_store = PostgresRecordingStore::from_pool(pool.clone());

    let owner = Uuid::new_v4();
    accounts
        .create_user_with_display_name(owner, "Recording API owner")
        .await
        .unwrap();
    let cookie = "pg-recording-api-cookie-marker";
    let csrf = "pg-recording-api-csrf-marker";
    let cookie_hash = SecretHash::new(Sha256::digest(cookie.as_bytes()).into());
    let csrf_hash = SecretHash::new(Sha256::digest(csrf.as_bytes()).into());
    assert!(
        accounts
            .create_browser_session(NewBrowserSession {
                session_id: Uuid::new_v4(),
                user_id: owner,
                session_token_hash: &cookie_hash,
                csrf_hash: &csrf_hash,
                passkey_reauthenticated_at_rfc3339: "2035-01-01T00:00:00Z",
                expires_at_rfc3339: "2035-02-01T00:00:00Z",
                absolute_expires_at_rfc3339: "2035-08-01T00:00:00Z",
            })
            .await
            .unwrap()
    );
    assert!(
        bridge_store
            .provision(
                owner,
                &credential_hash("ha1.pg-recording-api-token"),
                &["sensor.room_temperature".to_owned()],
                "weather.home",
            )
            .await
            .unwrap()
    );

    let recording_id = Uuid::new_v4();
    let mut row = recording(recording_id, owner, "pg-station-missing", base());
    row.raw_title = "PG Artist - PG Title".into();
    row.artist = Some("PG Artist".into());
    row.title = Some("PG Title".into());
    row.relative_path = "recordings/pg/track.mp3".into();
    recording_store.insert_recording(row).await.unwrap();

    let app = RouterBuilder::new()
        .with_account_store(accounts.clone())
        .with_browser_session_resolver(Arc::new(accounts.clone()))
        .with_ha_bridge(Arc::new(bridge_store.clone()))
        .with_recording_store(Arc::new(recording_store.clone()))
        .with_recording_bridge(RecordingBridgeHub::default())
        .with_trusted_proxy_token("test-proxy")
        .build();

    let response = browser_request(
        &app,
        Method::GET,
        "/api/v1/browser/recordings?limit=20&offset=0",
        None,
        cookie,
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["cache-control"], "no-store");
    let body = response_json(response).await;
    assert_eq!(body["has_more"], false);
    let items = body["recordings"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], recording_id.to_string());
    assert_eq!(items[0]["station_id"], "pg-station-missing");
    assert_eq!(items[0]["station_name"], Value::Null);
    assert_eq!(items[0]["raw_title"], "PG Artist - PG Title");
    assert_eq!(items[0]["storage_mode"], "passthrough");
    assert_eq!(items[0]["source_codec"], "mp3");
    assert_eq!(items[0]["format"], "mp3");
    assert_eq!(items[0]["mime"], "audio/mpeg");
    assert_eq!(items[0]["bitrate_bps"], 128000);
    assert_eq!(items[0]["duration_ms"], 60000);
    assert_eq!(items[0]["byte_size"], 960000);
    assert_eq!(items[0]["relative_path"], "recordings/pg/track.mp3");

    let response = browser_request(
        &app,
        Method::PUT,
        "/api/v1/browser/home-assistant/recording",
        Some(r#"{"enabled":true}"#),
        cookie,
        Some(csrf),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(response.headers()["cache-control"], "no-store");
    assert!(recording_store.record_tracks_enabled(owner).await.unwrap());

    let response = browser_request(
        &app,
        Method::PUT,
        "/api/v1/browser/home-assistant/recording",
        Some(r#"{"enabled":false}"#),
        cookie,
        Some("wrong-csrf-token"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let body = response_json(response).await;
    assert_eq!(body["code"], "authentication_required");
    assert!(recording_store.record_tracks_enabled(owner).await.unwrap());

    let response = browser_request(
        &app,
        Method::PUT,
        "/api/v1/browser/home-assistant/recording",
        Some(r#"{"enabled":false}"#),
        cookie,
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(response_json(response).await["code"], "csrf_failed");
    assert!(recording_store.record_tracks_enabled(owner).await.unwrap());

    let response = browser_request(
        &app,
        Method::GET,
        "/api/v1/browser/home-assistant",
        None,
        cookie,
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let overview = response_json(response).await;
    assert_eq!(overview["connected"], true);
    assert_eq!(overview["recording"]["enabled"], true);
    assert_eq!(overview["recording"]["bridge_online"], false);
    assert_eq!(overview["recording"]["capabilities"], serde_json::json!([]));
    assert_eq!(overview["recording"]["ready"], false);
    assert_eq!(overview["recording"]["reason"], "bridge_offline");

    bridge_store.revoke(owner).await.unwrap();
    let response = browser_request(
        &app,
        Method::PUT,
        "/api/v1/browser/home-assistant/recording",
        Some(r#"{"enabled":false}"#),
        cookie,
        Some(csrf),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        response_json(response).await["code"],
        "integration_not_found"
    );

    let response = browser_request(
        &app,
        Method::GET,
        "/api/v1/browser/home-assistant",
        None,
        cookie,
        None,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let overview = response_json(response).await;
    assert_eq!(overview["connected"], false);
    assert_eq!(overview["recording"]["enabled"], false);
    assert_eq!(overview["recording"]["reason"], "integration_not_connected");

    sqlx::query("DELETE FROM browser_sessions WHERE user_id = $1")
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    accounts.close().await;
    pool.close().await;
}
