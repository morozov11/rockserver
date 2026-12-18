//! Shared fixture and WebSocket client helpers for control transport tests.

use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::Router;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use uuid::Uuid;

use super::*;
use crate::{
    auth::{ActiveSession, NativeSessionLookupError, NativeSessionResolver, SecretHash},
    http::endpoints::{RouterBuilder, state::ControlTiming},
    search::{InMemoryStationRepository, SearchService},
};

/// Holds the process-wide transport gate for one socket-level test.
///
/// The control shutdown signal is process-wide, so control transport tests run
/// one at a time; a concurrent shutdown test would otherwise close this socket.
pub(super) async fn transport_gate() -> tokio::sync::MutexGuard<'static, ()> {
    TRANSPORT_TEST_GATE
        .get_or_init(|| tokio::sync::Mutex::new(()))
        .lock()
        .await
}

/// Session resolver serving seeded sessions and able to simulate an auth outage.
#[derive(Default)]
pub(super) struct FakeResolver {
    sessions: Mutex<HashMap<Vec<u8>, ActiveSession>>,
    unavailable: bool,
}

#[async_trait::async_trait]
impl NativeSessionResolver for FakeResolver {
    async fn resolve_active_native_session(
        &self,
        hash: &SecretHash,
    ) -> Result<Option<ActiveSession>, NativeSessionLookupError> {
        if self.unavailable {
            return Err(NativeSessionLookupError);
        }
        Ok(self
            .sessions
            .lock()
            .expect("test resolver mutex")
            .get(hash.as_bytes())
            .copied())
    }
}

/// Builds a resolver with one active session registered for `token`.
pub(super) fn resolver(token: &str, session: ActiveSession) -> Arc<FakeResolver> {
    let resolver = Arc::new(FakeResolver::default());
    resolver
        .sessions
        .lock()
        .expect("test resolver mutex")
        .insert(Sha256::digest(token.as_bytes()).to_vec(), session);
    resolver
}

/// Builds a resolver that always reports native session lookup as unavailable.
pub(super) fn unavailable_resolver() -> Arc<FakeResolver> {
    Arc::new(FakeResolver {
        sessions: Mutex::new(HashMap::new()),
        unavailable: true,
    })
}

/// Builds the control-enabled router over the supplied session resolver and registry.
pub(super) fn app(
    resolver: Arc<dyn NativeSessionResolver>,
    registry: ConnectionRegistry,
    ttl: Duration,
    hub: StateHub,
) -> Router {
    let search_service = SearchService::new(Arc::new(
        InMemoryStationRepository::with_builtin_catalog().unwrap(),
    ));
    RouterBuilder::default()
        .with_search_service(search_service)
        .with_api_bearer_token("unrelated")
        .with_control_registry(registry)
        .with_control_state_hub(hub)
        .with_control_session_resolver(resolver)
        .with_control_timing(ControlTiming {
            registration_deadline: Duration::from_millis(100),
            offline_ttl: ttl,
            ..ControlTiming::default()
        })
        .build()
}

/// Spawns `app` on an ephemeral loopback listener and returns its address and task.
pub(super) async fn server(app: Router) -> (SocketAddr, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (address, task)
}

/// Creates a fresh random active native session for a transport test.
pub(super) fn test_principal() -> ActiveSession {
    ActiveSession {
        session_id: Uuid::new_v4(),
        user_id: Uuid::new_v4(),
        device_id: Uuid::new_v4(),
    }
}

/// Starts a control server with a fresh native session and returns its fixture handles.
pub(super) async fn start_control_server(
    ttl: Duration,
    hub: StateHub,
) -> (
    ActiveSession,
    ConnectionRegistry,
    SocketAddr,
    tokio::task::JoinHandle<()>,
) {
    let principal = test_principal();
    let registry = ConnectionRegistry::default();
    let (address, task) = server(app(
        resolver("native", principal),
        registry.clone(),
        ttl,
        hub,
    ))
    .await;
    (principal, registry, address, task)
}

/// Opens the control WebSocket upgrade and returns the stream and HTTP response.
pub(super) async fn upgrade(address: SocketAddr, token: &str) -> (TcpStream, String) {
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream
        .write_all(
            format!(
                "GET /api/v1/devices/connect HTTP/1.1\r\nHost: {address}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nAuthorization: Bearer {token}\r\n\r\n"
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
    (stream, String::from_utf8(response).unwrap())
}

/// Writes one masked client WebSocket frame carrying `payload`.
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

/// Reads one unmasked server WebSocket frame and returns its opcode and payload.
pub(super) async fn read_frame(stream: &mut TcpStream) -> (u8, Vec<u8>) {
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
}

/// Encodes one protocol envelope of `kind` with `payload` as JSON text.
pub(super) fn envelope(kind: &str, payload: Value) -> String {
    json!({"protocol_version":1,"message_id":Uuid::new_v4(),"type":kind,"sent_at":"2026-09-02T12:00:00Z","payload":payload}).to_string()
}

/// Connects, authenticates, and registers a player at snapshot revision 1.
pub(super) async fn registered(address: SocketAddr, token: &str) -> (TcpStream, Value) {
    registered_player(address, token, 1).await
}

/// Registers a fact-publishing player and submits a full snapshot at `revision`.
///
/// The snapshot is sent before any heartbeat so the reconnect handshake exercises
/// the full-state admission gate rather than the controller-only exemption.
pub(super) async fn registered_player(
    address: SocketAddr,
    token: &str,
    revision: u64,
) -> (TcpStream, Value) {
    let (mut stream, response) = upgrade(address, token).await;
    assert!(response.starts_with("HTTP/1.1 101"));
    write_frame(
        &mut stream,
        1,
        envelope("protocol.hello", json!({"supported_protocol_versions":[1]})).as_bytes(),
    )
    .await;
    let (opcode, welcome) = read_frame(&mut stream).await;
    assert_eq!(opcode, 1);
    let welcome: Value = serde_json::from_slice(&welcome).unwrap();
    assert_eq!(welcome["type"], "protocol.welcome");
    assert_eq!(welcome["payload"]["capabilities"], json!(["dashboard"]));
    write_frame(
        &mut stream,
        1,
        envelope(
            "device.register",
            json!({"device_type":"rockcast","app_version":"test","manifest":{"manifest_revision":1,"roles":["player"],"capabilities":{"revision":1,"items":[]},"entities":[],"surfaces":[]}}),
        )
        .as_bytes(),
    )
    .await;
    let (_, registered) = read_frame(&mut stream).await;
    let registered: Value = serde_json::from_slice(&registered).unwrap();
    write_frame(
        &mut stream,
        1,
        envelope("device.state_full", json!({"snapshot":{"state_revision":revision,"observed_at":"2026-09-02T12:00:00Z","state":{"playback":{"status":"idle","station_id":null}}}})).as_bytes(),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert_eq!(registered["type"], "device.registered");
    (stream, registered)
}

/// Polls `predicate` for up to half a second before asserting it holds.
pub(super) async fn wait_until(mut predicate: impl FnMut() -> bool) {
    for _ in 0..50 {
        if predicate() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(predicate(), "condition was not met");
}
