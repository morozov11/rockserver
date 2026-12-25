//! Minimal raw WebSocket client for PostgreSQL HA bridge ingress tests.

use std::net::SocketAddr;

use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

/// Connected raw WebSocket bridge client.
pub(crate) struct RawWs {
    stream: TcpStream,
}

impl RawWs {
    /// Performs the authenticated upgrade against the HA connect route.
    pub(crate) async fn connect(address: SocketAddr, credential: &str) -> Self {
        let mut stream = TcpStream::connect(address).await.unwrap();
        let request = format!(
            "GET /api/v1/integrations/home-assistant/connect HTTP/1.1\r\nHost: {address}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nAuthorization: Bearer {credential}\r\nX-Request-Id: pg-ha-bridge\r\n\r\n"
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
        let response = String::from_utf8(response).unwrap();
        assert!(response.starts_with("HTTP/1.1 101"), "{response}");
        Self { stream }
    }

    /// Sends one masked JSON text frame.
    pub(crate) async fn send_json(&mut self, value: &Value) {
        let payload = value.to_string();
        let bytes = payload.as_bytes();
        let mut frame = vec![0x81];
        match bytes.len() {
            length @ 0..=125 => frame.push(0x80 | length as u8),
            length => {
                frame.push(0x80 | 126);
                frame.extend_from_slice(&(length as u16).to_be_bytes());
            }
        }
        let mask = [1_u8, 2, 3, 4];
        frame.extend_from_slice(&mask);
        frame.extend(
            bytes
                .iter()
                .enumerate()
                .map(|(index, byte)| byte ^ mask[index % 4]),
        );
        self.stream.write_all(&frame).await.unwrap();
    }

    /// Sends v2 hello with passthrough capability and returns the parsed welcome frame.
    pub(crate) async fn hello_v2(&mut self) -> Value {
        self.send_json(&json!({
            "type": "integration.hello",
            "protocol_version": 2,
            "recording_capabilities": ["passthrough"],
        }))
        .await;
        let frame = self.read_frame().await;
        assert_eq!(frame.0, 0x1, "expected text welcome");
        let welcome: Value = serde_json::from_slice(&frame.1).unwrap();
        assert_eq!(welcome["type"], "integration.welcome");
        assert_eq!(welcome["protocol_version"], 2);
        welcome
    }

    /// Reads the closing frame and returns its bounded close code and reason.
    pub(crate) async fn read_close(&mut self) -> (Option<u16>, String) {
        let (opcode, payload) = self.read_frame().await;
        assert_eq!(opcode, 0x8, "expected close frame");
        let code = (payload.len() >= 2).then(|| u16::from_be_bytes([payload[0], payload[1]]));
        let reason = payload
            .get(2..)
            .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
            .unwrap_or_default();
        (code, reason)
    }

    async fn read_frame(&mut self) -> (u8, Vec<u8>) {
        let first = self.stream.read_u8().await.unwrap();
        let opcode = first & 0x0f;
        let second = self.stream.read_u8().await.unwrap();
        assert_eq!(second & 0x80, 0, "server frames are unmasked");
        let length = match second & 0x7f {
            value @ 0..=125 => usize::from(value),
            126 => usize::from(self.stream.read_u16().await.unwrap()),
            127 => usize::try_from(self.stream.read_u64().await.unwrap()).unwrap(),
            _ => unreachable!("7-bit length"),
        };
        let mut payload = vec![0; length];
        self.stream.read_exact(&mut payload).await.unwrap();
        (opcode, payload)
    }
}
