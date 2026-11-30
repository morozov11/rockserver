//! Minimal hand-rolled WebSocket client helpers for the ingest socket tests.

use std::{net::SocketAddr, time::Duration};

use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
use uuid::Uuid;

pub(super) async fn write_frame(stream: &mut TcpStream, opcode: u8, payload: &[u8]) {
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
    let mask = [1_u8, 2, 3, 4];
    frame.extend_from_slice(&mask);
    frame.extend(
        payload
            .iter()
            .enumerate()
            .map(|(index, byte)| byte ^ mask[index % 4]),
    );
    stream.write_all(&frame).await.unwrap();
}

/// Reads one server text frame as parsed JSON (bounded by a test timeout).
pub(super) async fn read_json(stream: &mut TcpStream) -> Value {
    let (opcode, payload) = tokio::time::timeout(Duration::from_secs(5), async {
        let opcode = stream.read_u8().await.unwrap() & 0x0f;
        let second = stream.read_u8().await.unwrap();
        assert_eq!(second & 0x80, 0);
        let length = match second & 0x7f {
            value @ 0..=125 => usize::from(value),
            126 => usize::from(stream.read_u16().await.unwrap()),
            127 => usize::try_from(stream.read_u64().await.unwrap()).unwrap(),
            _ => unreachable!(),
        };
        let mut payload = vec![0; length];
        stream.read_exact(&mut payload).await.unwrap();
        (opcode, payload)
    })
    .await
    .expect("a control frame must arrive");
    assert_eq!(opcode, 1);
    serde_json::from_slice(&payload).unwrap()
}

/// Reads frames until one of `kind` arrives; unrelated frames are skipped.
pub(super) async fn read_until(stream: &mut TcpStream, kind: &str) -> Value {
    for _ in 0..50 {
        let message = read_json(stream).await;
        if message["type"] == kind {
            return message;
        }
    }
    panic!("frame of kind {kind} never arrived");
}

pub(super) fn envelope(kind: &str, payload: Value) -> String {
    json!({"protocol_version":1,"message_id":Uuid::new_v4(),"type":kind,"sent_at":"2026-09-02T12:00:00Z","payload":payload}).to_string()
}

/// Voice-capable manifest: voice endpoint role, `voice.main` surface, PCM input.
pub(super) fn voice_manifest() -> Value {
    json!({
        "manifest_revision": 1,
        "roles": ["player", "voice_endpoint"],
        "capabilities": {"revision": 1, "items": [
            {"name": "media.playback", "version": 1, "actions": ["play", "stop", "next", "previous"]},
            {"name": "media.volume", "version": 1, "minimum": 0, "maximum": 100, "step": 1, "mute": true},
            {"name": "voice.input", "version": 1, "formats": ["pcm16_mono_16000"]}
        ]},
        "entities": [],
        "surfaces": [{"surface_id": "voice.main", "kind": "voice", "display_name": "Voice", "views": []}]
    })
}

/// Plain player manifest without any voice surface.
pub(super) fn plain_manifest() -> Value {
    json!({
        "manifest_revision": 1,
        "roles": ["player"],
        "capabilities": {"revision": 1, "items": [
            {"name": "media.playback", "version": 1, "actions": ["play", "stop"]}
        ]},
        "entities": [],
        "surfaces": []
    })
}

/// Upgrades, negotiates, and registers a device with the given manifest.
pub(super) async fn register(address: SocketAddr, manifest: Value) -> TcpStream {
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream
        .write_all(
            format!(
                "GET /api/v1/devices/connect HTTP/1.1\r\nHost: {address}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nAuthorization: Bearer native-token\r\n\r\n"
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
            .starts_with("HTTP/1.1 101")
    );
    write_frame(
        &mut stream,
        1,
        envelope("protocol.hello", json!({"supported_protocol_versions":[1]})).as_bytes(),
    )
    .await;
    let _ = read_json(&mut stream).await;
    write_frame(
        &mut stream,
        1,
        envelope(
            "device.register",
            json!({"device_type":"rockcast","app_version":"test","manifest":manifest}),
        )
        .as_bytes(),
    )
    .await;
    let registered = read_until(&mut stream, "device.registered").await;
    assert_eq!(registered["type"], "device.registered");
    // Player-role devices must publish a full state before heartbeats resume.
    write_frame(
        &mut stream,
        1,
        envelope("device.state_full", json!({"snapshot":{"state_revision":1,"observed_at":"2026-09-02T12:00:00Z","state":{"playback":{"status":"idle","station_id":null}}}})).as_bytes(),
    )
    .await;
    stream
}

/// Sends one `voice.command` envelope and returns its message id for correlation.
pub(super) async fn send_voice_command(stream: &mut TcpStream, command: Value) -> Uuid {
    let message_id = Uuid::new_v4();
    let envelope = json!({
        "protocol_version": 1,
        "message_id": message_id,
        "type": "voice.command",
        "sent_at": "2026-09-02T12:00:00Z",
        "payload": command
    });
    write_frame(stream, 1, envelope.to_string().as_bytes()).await;
    message_id
}
