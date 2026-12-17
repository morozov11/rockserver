//! Audit 14 guard: no request, transcript, or derived-term text may appear in
//! the server logs of any public search or voice route.
//!
//! A unique marker string travels through every input surface (text search,
//! the transcript endpoint, and the voice WebSocket with a fake STT service
//! that recognizes the marker), and a capturing tracing subscriber asserts
//! the marker never reached the emitted JSON log records.

use std::{
    io::Write,
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use http_body_util::BodyExt;
use rockserver::{
    grpc::stt::v1::{ServerEvent, Transcript, client_event, server_event},
    http::{TEST_API_BEARER_TOKEN, router_with_services_and_bearer_token},
    providers::stt::{ClientStream, ServerStream, SttClientError, SttService},
    search::SearchService,
};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::mpsc,
};
use tokio_stream::{StreamExt, wrappers::ReceiverStream};
use tower::ServiceExt;

/// The marker travels in queries, transcripts, and audio; it must never appear
/// in any captured log record. Uniqueness avoids false positives.
const MARKER: &str = "unique-e10-log-audit-9931";

struct CapturedLog(Arc<Mutex<Vec<u8>>>);

impl Write for CapturedLog {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Fake STT service recognizing every session as the marker text.
struct MarkerStt;

#[async_trait]
impl SttService for MarkerStt {
    async fn recognize(&self, requests: ClientStream) -> Result<ServerStream, SttClientError> {
        let (tx, rx) = mpsc::channel::<Result<ServerEvent, tonic::Status>>(16);
        tokio::spawn(async move {
            let mut requests = requests;
            // Contract shape: answer Start with Ready, then answer Commit with
            // the marker as the single final transcript.
            while let Some(next) = requests.next().await {
                match next.event {
                    Some(client_event::Event::Start(_)) => {
                        let ready = Ok(ServerEvent {
                            event: Some(server_event::Event::Ready(
                                rockserver::grpc::stt::v1::Ready {},
                            )),
                        });
                        if tx.send(ready).await.is_err() {
                            return;
                        }
                    }
                    Some(client_event::Event::Commit(_)) => {
                        let event = Ok(ServerEvent {
                            event: Some(server_event::Event::Transcript(Transcript {
                                text: MARKER.to_owned(),
                                is_final: true,
                                source: None,
                            })),
                        });
                        let _ = tx.send(event).await;
                        return;
                    }
                    _ => {}
                }
            }
        });
        Ok(ServerStream::new(ReceiverStream::new(rx)))
    }

    async fn languages(&self) -> Result<Vec<String>, SttClientError> {
        Ok(vec!["en".to_owned()])
    }
}

/// Installs a capturing JSON subscriber; the previous global default (if any)
/// stays replaced for the remainder of the process — acceptable inside the
/// dedicated test binaries of the workspace.
fn install_capturing_subscriber() -> Arc<Mutex<Vec<u8>>> {
    let captured: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
    let writer_captured = Arc::clone(&captured);
    let subscriber = tracing_subscriber::fmt()
        .json()
        .with_max_level(tracing::Level::DEBUG)
        .with_writer(move || CapturedLog(Arc::clone(&writer_captured)))
        .finish();
    // Another test of this binary may have installed a global subscriber first.
    let _ = tracing::subscriber::set_global_default(subscriber);
    captured
}

async fn response_body(response: axum::response::Response) -> Value {
    let body = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&body).unwrap()
}

/// Drives one anonymous voice session that ends in a commit and reads the
/// terminal frame.
async fn drive_voice_session(address: &std::net::SocketAddr) {
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream
        .write_all(
            format!(
                "GET /api/v1/voice/stream HTTP/1.1\r\nHost: {address}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nAuthorization: Bearer {TEST_API_BEARER_TOKEN}\r\n\r\n"
            )
            .as_bytes(),
        )
        .await
        .unwrap();
    let mut response = Vec::new();
    loop {
        let byte = stream.read_u8().await.unwrap();
        response.push(byte);
        if response.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    assert!(
        String::from_utf8(response)
            .unwrap()
            .starts_with("HTTP/1.1 101"),
        "upgrade failed"
    );
    let start = r#"{"type":"start","sample_rate_hz":16000,"locale":"en-US"}"#;
    write_frame(&mut stream, 0x1, start.as_bytes()).await;
    // Wait for the session to be admitted: the terminal frame of a rejected
    // session (for example an unavailable STT) also ends the drive loop.
    let mut admitted = false;
    for _ in 0..20 {
        let frame = read_frame(&mut stream).await;
        match frame["type"].as_str().unwrap_or_default() {
            "ready" => {
                admitted = true;
                break;
            }
            "error" => panic!("voice session rejected: {frame}"),
            _ => continue,
        }
    }
    assert!(admitted, "no ready frame arrived");
    write_frame(&mut stream, 0x2, &[0u8; 512]).await;
    write_frame(&mut stream, 0x1, br#"{"type":"commit"}"#).await;
    // Drain until the terminal result or error frame arrives.
    for _ in 0..10 {
        let frame = read_frame(&mut stream).await;
        let frame_type = frame["type"].as_str().unwrap_or_default();
        if frame_type == "result" || frame_type == "error" {
            return;
        }
    }
    panic!("no terminal voice frame arrived");
}

async fn write_frame(stream: &mut TcpStream, opcode: u8, payload: &[u8]) {
    let mut frame = vec![0x80 | opcode];
    match payload.len() {
        length @ 0..=125 => frame.push(0x80 | length as u8),
        length => {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(length as u16).to_be_bytes());
        }
    }
    let mask = [7_u8, 8, 9, 10];
    frame.extend_from_slice(&mask);
    frame.extend(
        payload
            .iter()
            .enumerate()
            .map(|(index, byte)| byte ^ mask[index % 4]),
    );
    stream.write_all(&frame).await.unwrap();
}

async fn read_frame(stream: &mut TcpStream) -> Value {
    let _opcode = stream.read_u8().await.unwrap();
    let second = stream.read_u8().await.unwrap();
    let length = match second & 0x7f {
        value @ 0..=125 => usize::from(value),
        126 => usize::from(stream.read_u16().await.unwrap()),
        127 => usize::try_from(stream.read_u64().await.unwrap()).unwrap(),
        _ => unreachable!(),
    };
    let mut payload = vec![0; length];
    stream.read_exact(&mut payload).await.unwrap();
    serde_json::from_slice(&payload).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn public_routes_log_neither_request_text_nor_transcripts() {
    let captured = install_capturing_subscriber();
    let app = router_with_services_and_bearer_token(
        SearchService::new(Arc::new(
            rockserver::search::InMemoryStationRepository::with_builtin_catalog().unwrap(),
        )),
        Some(Arc::new(MarkerStt) as Arc<dyn SttService>),
        std::time::Duration::from_secs(5),
        TEST_API_BEARER_TOKEN,
    );

    // Text search through the anonymous route.
    let response = app
        .clone()
        .oneshot(
            Request::post("/api/v1/search")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({"query": format!("rock {MARKER}"), "locale": "en-US"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let _ = response_body(response).await;

    // The transcript endpoint with the marker as client-claimed text.
    let response = app
        .clone()
        .oneshot(
            Request::post("/api/v1/voice/command")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({"transcript": format!("jazz {MARKER}"), "locale": "en-US"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let _ = response_body(response).await;

    // The authenticated voice WebSocket with a recognizing fake STT service.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let served_app = app.clone();
    tokio::spawn(async move {
        let _ = axum::serve(listener, served_app).await;
    });
    drive_voice_session(&address).await;

    let logs = String::from_utf8(captured.lock().unwrap().clone()).unwrap();
    assert!(
        !logs.contains(MARKER),
        "the request text leaked into the logs:\n{logs}"
    );
}
