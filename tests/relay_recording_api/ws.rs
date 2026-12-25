//! Minimal fallible WebSocket client and local server helpers for relay recording tests.

use std::net::SocketAddr;

use axum::Router;
use serde_json::Value;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

/// One server-to-client WebSocket frame parsed by the test client.
#[derive(Debug)]
pub enum Frame {
    Text(Value),
    Binary(Vec<u8>),
    Close,
    Ping,
    Pong,
}

/// Spawns an app on an ephemeral loopback listener and aborts it on drop.
pub struct TestServer {
    pub address: SocketAddr,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Spawns an ephemeral HTTP/WebSocket server for one test.
pub async fn spawn_server(app: Router) -> TestServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    TestServer { address, task }
}

/// Raw WebSocket client connected to a RockServer test listener with fallible reads.
pub struct WsClient {
    stream: TcpStream,
}

impl WsClient {
    /// Opens the Home Assistant bridge WebSocket endpoint with a bearer token.
    pub async fn connect(address: SocketAddr, token: &str) -> Option<Self> {
        let mut stream = TcpStream::connect(address).await.ok()?;
        let request = format!(
            "GET /api/v1/integrations/home-assistant/connect HTTP/1.1\r\nHost: {address}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nAuthorization: Bearer {token}\r\nX-Request-Id: relay-recording-test\r\n\r\n"
        );
        stream.write_all(request.as_bytes()).await.ok()?;
        let mut response = Vec::new();
        loop {
            let byte = stream.read_u8().await.ok()?;
            response.push(byte);
            if response.ends_with(b"\r\n\r\n") {
                break;
            }
        }
        let head = String::from_utf8(response).ok()?;
        if !head.starts_with("HTTP/1.1 101") {
            return None;
        }
        Some(Self { stream })
    }

    /// Sends one masked JSON text frame, returning `false` when the socket is closed.
    pub async fn send_json(&mut self, value: &Value) -> bool {
        write_client_frame(&mut self.stream, 0x1, value.to_string().as_bytes())
            .await
            .is_ok()
    }

    /// Reads one server frame, returning `None` on EOF or malformed transport data.
    pub async fn read_frame(&mut self) -> Option<Frame> {
        let first = self.stream.read_u8().await.ok()?;
        let opcode = first & 0x0f;
        let second = self.stream.read_u8().await.ok()?;
        if second & 0x80 != 0 {
            return None;
        }
        let length = match second & 0x7f {
            value @ 0..=125 => usize::from(value),
            126 => usize::from(self.stream.read_u16().await.ok()?),
            127 => usize::try_from(self.stream.read_u64().await.ok()?).ok()?,
            _ => return None,
        };
        let mut payload = vec![0; length];
        self.stream.read_exact(&mut payload).await.ok()?;
        match opcode {
            0x1 => Some(Frame::Text(serde_json::from_slice(&payload).ok()?)),
            0x2 => Some(Frame::Binary(payload)),
            0x8 => Some(Frame::Close),
            0x9 => Some(Frame::Ping),
            0xa => Some(Frame::Pong),
            _ => None,
        }
    }

    /// Reads one JSON text frame, ignoring non-text control frames.
    pub async fn read_json(&mut self) -> Option<Value> {
        loop {
            match self.read_frame().await? {
                Frame::Text(value) => return Some(value),
                Frame::Ping | Frame::Pong => continue,
                Frame::Binary(_) | Frame::Close => return None,
            }
        }
    }
}

async fn write_client_frame(
    stream: &mut TcpStream,
    opcode: u8,
    payload: &[u8],
) -> std::io::Result<()> {
    let mut frame = vec![0x80 | opcode];
    let mask = [0x12_u8, 0x34, 0x56, 0x78];
    if payload.len() < 126 {
        frame.push(0x80 | payload.len() as u8);
    } else if payload.len() <= u16::MAX as usize {
        frame.push(0x80 | 126);
        frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    } else {
        frame.push(0x80 | 127);
        frame.extend_from_slice(&(payload.len() as u64).to_be_bytes());
    }
    frame.extend_from_slice(&mask);
    for (index, byte) in payload.iter().enumerate() {
        frame.push(byte ^ mask[index % 4]);
    }
    stream.write_all(&frame).await
}
