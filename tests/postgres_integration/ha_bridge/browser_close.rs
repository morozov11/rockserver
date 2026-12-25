//! Gated PostgreSQL test: browser HA mutations close active v2 bridges immediately.

use axum::{
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode},
};
use rockserver::{
    auth::{NewBrowserSession, SecretHash},
    ha_bridge::{BridgeStore, credential_hash},
    http::{RecordingBridgeHub, RouterBuilder},
    persistence::{PostgresAccountStore, PostgresHaBridgeStore},
};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::{env, sync::Arc, time::Duration};
use tokio::net::TcpListener;
use tower::ServiceExt;
use uuid::Uuid;

use super::ws::RawWs;

async fn browser_request(
    app: &axum::Router,
    method: Method,
    uri: &str,
    body: Option<&str>,
    cookie: &str,
    csrf: &str,
) -> axum::response::Response {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("origin", "https://rockplatform.win")
        .header("x-forwarded-proto", "https")
        .header("x-rockserver-proxy", "test-proxy")
        .header("cookie", format!("rockserver_browser={cookie}"))
        .header("x-csrf-token", csrf);
    if body.is_some() {
        builder = builder.header("content-type", "application/json");
    }
    let request = builder
        .body(body.map_or_else(Body::empty, |text| Body::from(text.to_owned())))
        .unwrap();
    app.clone().oneshot(request).await.unwrap()
}

async fn wait_online(hub: &RecordingBridgeHub, owner: Uuid) {
    for _ in 0..100 {
        if hub.is_online(owner) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(hub.is_online(owner), "bridge did not register in time");
}

async fn assert_closed_stale(ws: &mut RawWs) {
    let (code, reason) = ws.read_close().await;
    assert_eq!(code, Some(1008));
    assert_eq!(reason, "stale_session");
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing to a disposable PostgreSQL database"]
async fn browser_ha_mutations_close_active_v2_bridge_immediately() {
    let url = env::var("TEST_DATABASE_URL").expect("isolated disposable database URL");
    let accounts = PostgresAccountStore::connect(&url).await.unwrap();
    let owner = Uuid::new_v4();
    accounts.create_user(owner).await.unwrap();
    let cookie = "ha-browser-close-cookie";
    let csrf = "ha-browser-close-csrf";
    let cookie_hash = SecretHash::new(Sha256::digest(cookie.as_bytes()).into());
    let csrf_hash = SecretHash::new(Sha256::digest(csrf.as_bytes()).into());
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
        .unwrap();
    let pool = PgPool::connect(&url).await.unwrap();
    let bridge = PostgresHaBridgeStore::from_pool(pool);
    let hub = RecordingBridgeHub::default();
    let app = RouterBuilder::new()
        .with_account_store(accounts)
        .with_ha_bridge(Arc::new(bridge.clone()))
        .with_recording_bridge(hub.clone())
        .with_trusted_proxy_token("test-proxy")
        .build();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn({
        let app = app.clone();
        async move {
            axum::serve(listener, app).await.unwrap();
        }
    });

    let provision_body =
        r#"{"sensors":["sensor.room_temperature"],"weather_entity":"weather.home"}"#;
    let response = browser_request(
        &app,
        Method::POST,
        "/api/v1/browser/home-assistant/credential",
        Some(provision_body),
        cookie,
        csrf,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
    let credential_a = payload["credential"].as_str().unwrap().to_owned();

    // update_selection resets the epoch and disconnects the active bridge immediately.
    let mut ws = RawWs::connect(address, &credential_a).await;
    let _ = ws.hello_v2().await;
    wait_online(&hub, owner).await;
    let response = browser_request(
        &app,
        Method::PUT,
        "/api/v1/browser/home-assistant/selection",
        Some(r#"{"sensors":[],"weather_entity":"weather.home"}"#),
        cookie,
        csrf,
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert!(!hub.is_online(owner));
    assert_closed_stale(&mut ws).await;

    // Re-provision rotates the credential and disconnects the current bridge immediately.
    let mut ws = RawWs::connect(address, &credential_a).await;
    let _ = ws.hello_v2().await;
    wait_online(&hub, owner).await;
    let response = browser_request(
        &app,
        Method::POST,
        "/api/v1/browser/home-assistant/credential",
        Some(provision_body),
        cookie,
        csrf,
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
    let credential_b = payload["credential"].as_str().unwrap().to_owned();
    assert!(!hub.is_online(owner));
    assert_closed_stale(&mut ws).await;
    assert!(
        bridge
            .authenticate(&credential_hash(&credential_a))
            .await
            .unwrap()
            .is_none()
    );

    // Revoke disconnects the replacement bridge immediately as well.
    let mut ws = RawWs::connect(address, &credential_b).await;
    let _ = ws.hello_v2().await;
    wait_online(&hub, owner).await;
    let response = browser_request(
        &app,
        Method::DELETE,
        "/api/v1/browser/home-assistant",
        None,
        cookie,
        csrf,
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert!(!hub.is_online(owner));
    assert_closed_stale(&mut ws).await;
    assert!(!bridge.read_overview(owner).await.unwrap().connected);
    server.abort();
}
