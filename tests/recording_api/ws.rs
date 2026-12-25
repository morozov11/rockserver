//! Minimal raw WebSocket client for the recording HTTP integration tests.

#![allow(dead_code)]

use std::net::SocketAddr;

use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

/// One server-to-client WebSocket frame parsed by the test client.
#[derive(Debug)]
pub enum Frame {
    Text(Value),
    Binary(Vec<u8>),
    Close { code: Option<u16>, reason: String },
    Ping,
    Pong,
}

/// Spawns `app` on an ephemeral loopback listener and aborts it on drop.
pub struct TestServer {
    pub address: SocketAddr,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub async fn spawn_server(app: axum::Router) -> TestServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    TestServer { address, task }
}

pub struct WsClient {
    stream: TcpStream,
}

impl WsClient {
    /// Opens the HA bridge WebSocket with a `ha1.` bearer credential.
    pub async fn connect(address: SocketAddr, token: &str) -> (Self, String) {
        let mut stream = TcpStream::connect(address).await.unwrap();
        let request = format!(
            "GET /api/v1/integrations/home-assistant/connect HTTP/1.1\r\nHost: {address}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nAuthorization: Bearer {token}\r\nX-Request-Id: recording-api-ws\r\n\r\n"
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut response = Vec::new();
        loop {
            let byte = stream.read_u8().await.unwrap();
            response.push(byte);
            if response.ends_with(b"\r\n\r\n") {
                break;
            }
        }
        (
            Self { stream },
            String::from_utf8(response).expect("HTTP response headers are UTF-8"),
        )
    }

    pub async fn send_text(&mut self, payload: &str) {
        write_client_frame(&mut self.stream, 0x1, payload.as_bytes()).await;
    }

    pub async fn send_json(&mut self, value: &Value) {
        self.send_text(&value.to_string()).await;
    }

    /// Sends an empty masked close frame.
    pub async fn close(&mut self) {
        write_client_frame(&mut self.stream, 0x8, &[]).await;
    }

    pub async fn read_frame(&mut self) -> Frame {
        let first = self.stream.read_u8().await.expect("frame first byte");
        let opcode = first & 0x0f;
        let second = self.stream.read_u8().await.expect("frame length byte");
        assert_eq!(second & 0x80, 0, "server frames must be unmasked");
        let length = match second & 0x7f {
            value @ 0..=125 => usize::from(value),
            126 => usize::from(self.stream.read_u16().await.unwrap()),
            127 => usize::try_from(self.stream.read_u64().await.unwrap()).unwrap(),
            _ => unreachable!("7-bit length"),
        };
        let mut payload = vec![0; length];
        self.stream
            .read_exact(&mut payload)
            .await
            .expect("frame payload");
        match opcode {
            0x1 => Frame::Text(serde_json::from_slice(&payload).expect("server text is JSON")),
            0x2 => Frame::Binary(payload),
            0x8 => {
                let code =
                    (payload.len() >= 2).then(|| u16::from_be_bytes([payload[0], payload[1]]));
                let reason = payload
                    .get(2..)
                    .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
                    .unwrap_or_default();
                Frame::Close { code, reason }
            }
            0x9 => Frame::Ping,
            0xa => Frame::Pong,
            other => panic!("unexpected server opcode {other}"),
        }
    }

    pub async fn read_json(&mut self) -> Value {
        match self.read_frame().await {
            Frame::Text(value) => value,
            other => panic!("expected JSON text frame, got {other:?}"),
        }
    }

    pub async fn read_close(&mut self) -> (Option<u16>, String) {
        match self.read_frame().await {
            Frame::Close { code, reason } => (code, reason),
            other => panic!("expected close frame, got {other:?}"),
        }
    }
}

async fn write_client_frame(stream: &mut TcpStream, opcode: u8, payload: &[u8]) {
    let mut frame = vec![0x80 | opcode];
    match payload.len() {
        length @ 0..=125 => frame.push(0x80 | length as u8),
        length if length <= usize::from(u16::MAX) => {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(length as u16).to_be_bytes());
        }
        length => {
            frame.push(0x80 | 127);
            frame.extend_from_slice(&(length as u64).to_be_bytes());
        }
    }
    let mask = [0x12_u8, 0x34, 0x56, 0x78];
    frame.extend_from_slice(&mask);
    frame.extend(
        payload
            .iter()
            .enumerate()
            .map(|(index, byte)| byte ^ mask[index % 4]),
    );
    stream.write_all(&frame).await.unwrap();
}

/// Sends a v2 hello with the supplied capabilities and returns the welcome frame.
pub async fn hello_v2(client: &mut WsClient, capabilities: &[&str]) -> Value {
    client
        .send_json(&json!({
            "type": "integration.hello",
            "protocol_version": 2,
            "recording_capabilities": capabilities,
        }))
        .await;
    let welcome = client.read_json().await;
    assert_eq!(welcome["type"], "integration.welcome");
    assert_eq!(welcome["protocol_version"], 2);
    assert_eq!(welcome["capabilities"], json!(["recordings"]));
    assert!(welcome["recording_enabled"].is_boolean());
    welcome
}

/// Sends the initial v2 sensor snapshot and asserts its acknowledgement.
pub async fn snapshot_and_ack(client: &mut WsClient) {
    client
        .send_json(&json!({
            "type": "integration.snapshot",
            "revision": 1,
            "sensors": [],
        }))
        .await;
    assert_eq!(
        client.read_json().await,
        json!({"type": "integration.ack", "revision": 1})
    );
}

/// Sends a heartbeat barrier and asserts the next frame is the heartbeat reply.
pub async fn heartbeat_barrier(client: &mut WsClient) -> Value {
    client
        .send_json(&json!({"type": "integration.heartbeat"}))
        .await;
    let reply = client.read_json().await;
    assert_eq!(reply["type"], "integration.heartbeat");
    reply
}
