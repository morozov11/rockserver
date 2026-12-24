//! Browser/native identity attribution and metadata isolation tests.

use std::time::Duration;

use axum::http::StatusCode;
use rockserver::listening::InMemoryListeningStore;

use super::common::*;

#[tokio::test]
async fn browser_and_native_sessions_record_verified_identities() {
    let upstream_body = b"audio".to_vec();
    let (url, _connections, task) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nConnection: close\r\n\r\n",
        upstream_body.clone(),
        Duration::ZERO,
    )
    .await;
    let store = InMemoryListeningStore::new();
    let router = router_for(url, &store);

    let (status, body) = stream_body(&router, Auth::Browser, false).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, upstream_body);
    let sessions = wait_sessions(&store, 1).await;
    let browser = &sessions[0];
    assert_eq!(browser.user_id, browser_user());
    assert_eq!(browser.device_id, None);
    assert_eq!(browser.station_id, "station");

    let (status, body) = stream_body(&router, Auth::Native, false).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, upstream_body);
    let sessions = wait_sessions(&store, 2).await;
    let native = sessions
        .iter()
        .find(|session| session.device_id.is_some())
        .expect("native session must record its verified device");
    assert_eq!(native.user_id, native_user());
    assert_eq!(native.device_id, Some(native_device()));
    task.abort();
}

#[tokio::test]
async fn metadata_endpoints_authenticate_without_recording_listening() {
    let (url, connections, task) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nConnection: close\r\n\r\n",
        b"audio".to_vec(),
        Duration::ZERO,
    )
    .await;
    let store = InMemoryListeningStore::new();
    let router = router_for(url, &store);

    for auth in [Auth::Browser, Auth::Native] {
        assert_eq!(
            metadata_request(&router, "/api/v1/stations/station/now-playing", auth).await,
            StatusCode::OK
        );
        let events = send(
            &router,
            http_request("/api/v1/stations/station/events", auth),
        )
        .await;
        assert_eq!(events.status(), StatusCode::OK);
    }
    assert_eq!(
        metadata_request(
            &router,
            "/api/v1/stations/station/now-playing",
            Auth::Anonymous
        )
        .await,
        StatusCode::UNAUTHORIZED
    );
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(store.sessions().is_empty());
    assert_eq!(connections.load(std::sync::atomic::Ordering::SeqCst), 0);
    task.abort();
}

fn http_request(path: &str, auth: Auth) -> axum::http::Request<axum::body::Body> {
    let mut builder = axum::http::Request::get(path);
    builder = match auth {
        Auth::Browser => builder
            .header(
                axum::http::header::COOKIE,
                format!("rockserver_browser={BROWSER_COOKIE}"),
            )
            .header("x-rockserver-proxy", PROXY_TOKEN),
        Auth::Native => builder.header(
            axum::http::header::AUTHORIZATION,
            format!("Bearer {NATIVE_TOKEN}"),
        ),
        Auth::Anonymous => builder,
    };
    builder.body(axum::body::Body::empty()).unwrap()
}
