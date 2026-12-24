//! Relay lifecycle, title transition, reconnect, and end-reason integration tests.

use std::time::Duration;

use axum::http::StatusCode;
use http_body_util::BodyExt;
use rockserver::listening::{EndReason, InMemoryListeningStore};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::oneshot,
};

use super::common::*;

#[tokio::test]
async fn unauthorized_and_upstream_failures_create_no_session() {
    let (url, connections, task) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nConnection: close\r\n\r\n",
        b"audio".to_vec(),
        Duration::ZERO,
    )
    .await;
    let store = InMemoryListeningStore::new();
    let router = router_for(url, &store);
    let (status, _) = stream_body(&router, Auth::Anonymous, false).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(connections.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert!(store.sessions().is_empty());
    task.abort();

    let (url, _connections, task) = scripted_upstream(
        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        vec![],
        Duration::ZERO,
    )
    .await;
    let router = router_for(url, &store);
    let (status, _) = stream_body(&router, Auth::Native, false).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert!(store.sessions().is_empty());
    task.abort();

    // Upstream success followed by immediate EOF before the first audio byte.
    let (url, _connections, task) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nConnection: close\r\n\r\n",
        vec![],
        Duration::ZERO,
    )
    .await;
    let router = router_for(url, &store);
    let (status, body) = stream_body(&router, Auth::Native, false).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.is_empty());
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(store.sessions().is_empty());
    task.abort();
}

#[tokio::test]
async fn no_session_is_recorded_before_the_first_audio_byte() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (release_tx, release_rx) = oneshot::channel::<()>();
    let upstream_task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut request = [0; 2048];
        let _ = socket.read(&mut request).await;
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        let _ = release_rx.await;
        let _ = socket.write_all(b"audio").await;
    });
    let store = InMemoryListeningStore::new();
    let router = router_for(format!("http://{address}/radio"), &store);
    let response = send(&router, stream_request(Auth::Native, false)).await;
    assert_eq!(response.status(), StatusCode::OK);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(
        store.sessions().is_empty(),
        "session must not exist before the first confirmed audio byte"
    );
    release_tx.send(()).unwrap();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(body.as_ref(), b"audio");
    let sessions = wait_closed_sessions(&store, 1).await;
    assert_eq!(sessions[0].end_reason, Some(EndReason::UpstreamError));
    upstream_task.await.unwrap();
}

#[tokio::test]
async fn stream_without_icy_creates_session_without_observations() {
    let (url, _connections, task) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/aac\r\nConnection: close\r\n\r\n",
        b"audio".to_vec(),
        Duration::ZERO,
    )
    .await;
    let store = InMemoryListeningStore::new();
    let router = router_for(url, &store);
    let (status, body) = stream_body(&router, Auth::Native, false).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, b"audio");
    let sessions = wait_closed_sessions(&store, 1).await;
    assert_eq!(sessions[0].end_reason, Some(EndReason::UpstreamError));
    assert!(store.observations().is_empty());
    task.abort();
}

#[tokio::test]
async fn title_changes_close_and_open_intervals_with_deterministic_split() {
    let mut body = Vec::new();
    body.extend(icy_title_segment(b"ABCD", "Artist - First"));
    body.extend(icy_title_segment(b"EFGH", "Artist - First"));
    body.extend(icy_title_segment(b"IJKL", "Second"));
    body.extend_from_slice(b"MNOP\x00");
    let expected_forwarded = body.clone();
    let (url, _connections, task) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 4\r\nConnection: close\r\n\r\n",
        body,
        Duration::ZERO,
    )
    .await;
    let store = InMemoryListeningStore::new();
    let router = router_for(url, &store);
    let (status, forwarded) = stream_body(&router, Auth::Native, true).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(forwarded, expected_forwarded);

    let sessions = wait_closed_sessions(&store, 1).await;
    let session = &sessions[0];
    assert_eq!(session.end_reason, Some(EndReason::UpstreamError));
    let observations = wait_observations(&store, 2).await;
    assert_eq!(
        observations.len(),
        2,
        "duplicate title must not create a row"
    );
    let first = observations
        .iter()
        .find(|row| row.raw_title == "Artist - First")
        .unwrap();
    let second = observations
        .iter()
        .find(|row| row.raw_title == "Second")
        .unwrap();
    assert_eq!(first.artist.as_deref(), Some("Artist"));
    assert_eq!(first.title.as_deref(), Some("First"));
    assert_eq!(second.artist, None);
    assert_eq!(second.title, None);
    assert!(first.observed_until.is_some());
    assert_eq!(first.observed_until, Some(second.observed_from));
    let closed_at = second.observed_until.expect("closed at session end");
    assert!(second.observed_from <= second.observed_until.unwrap());
    assert!(closed_at <= session.ended_at.unwrap());
    task.abort();
}

#[tokio::test]
async fn reconnect_creates_a_separate_session() {
    let (url, _connections, task) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nConnection: close\r\n\r\n",
        b"audio".to_vec(),
        Duration::ZERO,
    )
    .await;
    let store = InMemoryListeningStore::new();
    let router = router_for(url, &store);
    for _ in 0..2 {
        let (status, body) = stream_body(&router, Auth::Native, false).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, b"audio");
    }
    let sessions = wait_closed_sessions(&store, 2).await;
    assert_eq!(sessions.len(), 2);
    assert_ne!(sessions[0].id, sessions[1].id);
    assert!(
        sessions
            .iter()
            .all(|session| session.user_id == native_user())
    );
    task.abort();
}

#[tokio::test]
async fn client_disconnect_records_disconnected_reason() {
    let (url, _connections, task) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nConnection: close\r\n\r\n",
        b"audio".to_vec(),
        Duration::from_secs(5),
    )
    .await;
    let store = InMemoryListeningStore::new();
    let router = router_for(url, &store);
    let response = send(&router, stream_request(Auth::Native, false)).await;
    assert_eq!(response.status(), StatusCode::OK);
    let mut body = response.into_body();
    let mut received = Vec::new();
    while received.len() < b"audio".len() {
        let frame = tokio::time::timeout(Duration::from_secs(2), body.frame())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        received.extend_from_slice(&frame.into_data().unwrap());
    }
    assert_eq!(received.as_slice(), b"audio");
    let _ = wait_sessions(&store, 1).await;
    drop(body);
    let sessions = wait_closed_sessions(&store, 1).await;
    assert_eq!(sessions[0].end_reason, Some(EndReason::Disconnected));
    task.abort();
}

#[tokio::test]
async fn lifetime_limit_records_lifetime_reason() {
    let (url, _connections, task) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nConnection: close\r\n\r\n",
        b"audio".to_vec(),
        Duration::from_secs(5),
    )
    .await;
    let store = InMemoryListeningStore::new();
    let router = router_builder(url, &store)
        .with_relay_stream_lifetime(Duration::from_millis(100))
        .build();
    let (status, body) = stream_body(&router, Auth::Native, false).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, b"audio");
    let sessions = wait_closed_sessions(&store, 1).await;
    assert_eq!(sessions[0].end_reason, Some(EndReason::LifetimeLimit));
    task.abort();
}
