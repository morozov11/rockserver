//! WebSocket streaming protocol tests: cancel, auth, protocol errors, and limits.

use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

use rockserver::{
    http::{DEFAULT_VOICE_COMMAND_TIMEOUT, router_with_services},
    search::SearchService,
};
use tokio::io::AsyncReadExt;

use super::common::*;

#[tokio::test]
async fn cancel_releases_recognition_and_emits_one_terminal_cancelled_error() {
    let harness = Harness::new("play rock", stations(1), DEFAULT_VOICE_COMMAND_TIMEOUT);
    let drops = Arc::clone(&harness.session_drops);
    let (mut stream, server) = harness.connect(Some("native-token")).await;
    assert!(
        read_http_headers(&mut stream)
            .await
            .starts_with("HTTP/1.1 101 Switching Protocols")
    );
    start(&mut stream, true, 16_000).await;
    assert_eq!(read_json_frame(&mut stream).await["type"], "ready");
    write_client_frame(&mut stream, 0x1, br#"{"type":"cancel"}"#).await;
    let error = read_json_frame(&mut stream).await;
    assert_eq!(error["type"], "error");
    assert_eq!(error["code"], "cancelled");
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    let next = tokio::time::timeout(Duration::from_millis(200), stream.read_u8()).await;
    assert!(!matches!(next, Ok(Ok(byte)) if byte & 0x0f == 0x1));
    server.abort();
}

#[tokio::test]
async fn invalid_device_session_is_401_while_anonymous_search_remains_unchanged() {
    let harness = Harness::new("play rock", stations(1), DEFAULT_VOICE_COMMAND_TIMEOUT);
    let (mut invalid, invalid_server) = harness.connect(Some("invalid-token")).await;
    let headers = read_http_headers(&mut invalid).await;
    assert!(headers.starts_with("HTTP/1.1 401 Unauthorized"));
    invalid_server.abort();

    let app = router_with_services(
        SearchService::new(Arc::new(FakeRepository::new(stations(1)))),
        Some(Arc::new(FakeStt::new(Some("rock")))),
        DEFAULT_VOICE_COMMAND_TIMEOUT,
    );
    let (address, server) = server(app).await;
    let mut stream = websocket_request(address, None).await;
    assert!(
        read_http_headers(&mut stream)
            .await
            .starts_with("HTTP/1.1 101 Switching Protocols")
    );
    start(&mut stream, false, 16_000).await;
    let ready = read_json_frame(&mut stream).await;
    assert!(ready.get("source_device_id").is_none());
    write_client_frame(&mut stream, 0x1, br#"{"type":"commit"}"#).await;
    assert_eq!(read_json_frame(&mut stream).await["type"], "transcript");
    let result = read_json_frame(&mut stream).await;
    assert_eq!(result["type"], "result");
    assert!(result["selected_station"].is_object());
    assert!(result.get("status").is_none());
    server.abort();
}

/// Input form 3 (already-structured commands) is accepted only on the
/// authenticated device-control channel; the public voice WebSocket keeps
/// rejecting structured payloads with the frozen protocol error.
#[tokio::test]
async fn public_voice_stream_rejects_structured_commands() {
    let harness = Harness::new("rock", stations(1), DEFAULT_VOICE_COMMAND_TIMEOUT);
    let (mut stream, server) = harness.connect(Some("native-token")).await;
    assert!(
        read_http_headers(&mut stream)
            .await
            .starts_with("HTTP/1.1 101 Switching Protocols")
    );
    start(&mut stream, true, 16_000).await;
    assert_eq!(read_json_frame(&mut stream).await["type"], "ready");
    write_client_frame(
        &mut stream,
        0x1,
        br#"{"intent":"stop","query":null,"volume_delta":null,"volume_level":null}"#,
    )
    .await;
    let error = read_json_frame(&mut stream).await;
    assert_eq!(error["type"], "error");
    assert_eq!(error["code"], "protocol_error");
    server.abort();
}

#[tokio::test]
async fn device_session_without_surface_keeps_legacy_station_search() {
    let harness = Harness::new("play rock", stations(1), DEFAULT_VOICE_COMMAND_TIMEOUT);
    let (mut stream, server) = harness.connect(Some("native-token")).await;
    assert!(
        read_http_headers(&mut stream)
            .await
            .starts_with("HTTP/1.1 101 Switching Protocols")
    );
    start(&mut stream, false, 16_000).await;
    let ready = read_json_frame(&mut stream).await;
    assert!(ready.get("source_device_id").is_none());
    write_client_frame(&mut stream, 0x1, br#"{"type":"commit"}"#).await;
    assert_eq!(read_json_frame(&mut stream).await["type"], "transcript");
    let result = read_json_frame(&mut stream).await;
    assert_eq!(result["type"], "result");
    assert!(result["selected_station"].is_object());
    assert!(result.get("status").is_none());
    // The legacy frame never carries the device intent marker.
    assert!(result.get("intent").is_none());
    server.abort();
}

#[tokio::test]
async fn device_start_with_surface_keeps_runtime_limit_validation() {
    let harness = Harness::new("play rock", stations(1), DEFAULT_VOICE_COMMAND_TIMEOUT);
    let (mut stream, server) = harness.connect(Some("native-token")).await;
    assert!(
        read_http_headers(&mut stream)
            .await
            .starts_with("HTTP/1.1 101 Switching Protocols")
    );
    start(&mut stream, true, 8_000).await;
    assert_eq!(
        read_json_frame(&mut stream).await["code"],
        "validation_failed"
    );
    server.abort();
}
