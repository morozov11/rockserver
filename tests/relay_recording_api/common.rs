//! Shared deterministic HTTP, auth, catalog, upstream, and metric fixtures for relay
//! recording integration tests.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use rockserver::{
    auth::{
        ActiveSession, BrowserSessionResolver, NativeSessionLookupError, NativeSessionResolver,
        SecretHash,
    },
    ha_bridge::BridgeStore,
    http::{RecordingBridgeHub, RecordingBridgeTimeouts, RouterBuilder},
    listening::InMemoryListeningStore,
    metrics::{MetricDef, Registry, SnapshotValue},
    recording::InMemoryRecordingStore,
    search::{
        Embedding, RankedStation, RepositoryError, SearchConstraints, SearchQuery, Station,
        StationHealth, StationRepository,
    },
};
use sha2::{Digest, Sha256};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::watch,
    task::JoinHandle,
};
use tower::ServiceExt;
use uuid::Uuid;

pub use super::fake::FakeBridgeStore;
pub use super::fixtures::*;
pub use super::ws::spawn_server;
pub use rockserver::recording::RecordingStore;

/// Native relay account (matches the owner's active Home Assistant bridge in tests).
pub fn owner() -> Uuid {
    Uuid::from_u128(0xA000_0000_0000_0000_0000_0000_0000_0002)
}
/// Browser relay account with no bridge (used for owner-scoping checks).
pub fn other() -> Uuid {
    Uuid::from_u128(0xB000_0000_0000_0000_0000_0000_0000_0001)
}
/// Native device identifier derived from the native bearer.
pub fn owner_device() -> Uuid {
    Uuid::from_u128(0xD000_0000_0000_0000_0000_0000_0000_0003)
}
pub const NATIVE_TOKEN: &str = "relay-native-bearer-marker";
pub const BROWSER_COOKIE: &str = "relay-browser-cookie-marker";
pub const PROXY_TOKEN: &str = "relay-proxy-token";
pub const OWNER_BRIDGE_TOKEN: &str =
    "ha1.0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

pub fn hash(value: &str) -> SecretHash {
    SecretHash::new(Sha256::digest(value.as_bytes()).into())
}

pub struct FakeNativeResolver;

#[async_trait]
impl NativeSessionResolver for FakeNativeResolver {
    async fn resolve_active_native_session(
        &self,
        access_hash: &SecretHash,
    ) -> Result<Option<ActiveSession>, NativeSessionLookupError> {
        if access_hash == &hash(NATIVE_TOKEN) {
            Ok(Some(ActiveSession {
                session_id: Uuid::from_u128(0x5000_0000_0000_0000_0000_0000_0000_0004),
                user_id: owner(),
                device_id: owner_device(),
            }))
        } else {
            Ok(None)
        }
    }
}

pub struct FakeBrowserResolver;

#[async_trait]
impl BrowserSessionResolver for FakeBrowserResolver {
    async fn resolve_browser_session_user(
        &self,
        session_token_hash: &SecretHash,
    ) -> Result<Option<Uuid>, ()> {
        Ok((session_token_hash == &hash(BROWSER_COOKIE)).then(other))
    }
}

struct Catalog(String);

#[async_trait]
impl StationRepository for Catalog {
    async fn search(
        &self,
        _: &SearchQuery,
        _: &SearchConstraints,
        _: Option<&Embedding>,
    ) -> Result<Vec<RankedStation>, RepositoryError> {
        Ok(vec![])
    }

    async fn check_readiness(&self) -> Result<(), RepositoryError> {
        Ok(())
    }

    async fn get_public(&self, id: &str) -> Result<Option<Station>, RepositoryError> {
        Ok((id == "station").then(|| Station {
            id: id.into(),
            name: "Test".into(),
            stream_url: self.0.clone(),
            homepage_url: None,
            favicon_url: None,
            tags: vec![],
            language: None,
            country_code: None,
            codec: None,
            bitrate_kbps: None,
            health: StationHealth::Healthy,
        }))
    }
}

/// Creates an in-memory recording store with one active provisioned owner integration.
pub async fn enabled_owner_store(owner_id: Uuid, enabled: bool) -> Arc<InMemoryRecordingStore> {
    let store = Arc::new(InMemoryRecordingStore::new());
    store.create_user(owner_id);
    store.provision_integration(owner_id);
    if enabled {
        assert!(
            store
                .set_record_tracks_enabled(owner_id, true)
                .await
                .expect("enable recording setting")
        );
    }
    store
}

/// Builds a relay router with deterministic auth, bridge store, recording store, and hub.
pub fn base_builder(
    upstream_url: String,
    bridge_store: Arc<FakeBridgeStore>,
    recording_store: Arc<dyn RecordingStore>,
    hub: RecordingBridgeHub,
) -> RouterBuilder {
    RouterBuilder::new()
        .with_repository(Arc::new(Catalog(upstream_url)))
        .with_control_session_resolver(Arc::new(FakeNativeResolver))
        .with_browser_session_resolver(Arc::new(FakeBrowserResolver))
        .with_trusted_proxy_token(PROXY_TOKEN)
        .with_ha_bridge(bridge_store as Arc<dyn BridgeStore>)
        .with_recording_store(recording_store)
        .with_recording_bridge(hub)
        .with_relay_loopback(true)
}

/// Adds a deterministic in-memory listening store and returns it for readiness waiting.
pub fn attach_listening(builder: RouterBuilder) -> (RouterBuilder, Arc<InMemoryListeningStore>) {
    let store = Arc::new(InMemoryListeningStore::new());
    (builder.with_listening_store(store.clone()), store)
}

/// Authenticates one stream request as browser or native owner.
#[derive(Clone, Copy)]
pub enum Auth {
    Browser,
    Native,
}

/// Builds an authenticated relay GET request with optional ICY header.
pub fn stream_request(auth: Auth, icy: bool) -> Request<Body> {
    let mut builder = Request::get("/api/v1/stations/station/stream");
    builder = match auth {
        Auth::Browser => builder
            .header(
                header::COOKIE,
                format!("rockserver_browser={BROWSER_COOKIE}"),
            )
            .header("x-rockserver-proxy", PROXY_TOKEN),
        Auth::Native => builder.header(header::AUTHORIZATION, format!("Bearer {NATIVE_TOKEN}")),
    };
    if icy {
        builder = builder.header("Icy-MetaData", "1");
    }
    builder.body(Body::empty()).unwrap()
}

/// Executes one request against a cloned router.
pub async fn send(router: &Router, request: Request<Body>) -> axum::response::Response {
    router.clone().oneshot(request).await.unwrap()
}

/// Sends a stream request and reads its complete body.
pub async fn stream_body(router: &Router, auth: Auth, icy: bool) -> (StatusCode, Vec<u8>) {
    let response = send(router, stream_request(auth, icy)).await;
    let status = response.status();
    let body = http_body_util::BodyExt::collect(response.into_body())
        .await
        .unwrap()
        .to_bytes()
        .to_vec();
    (status, body)
}

/// Spawns one relay stream request so a test can drive the fake bridge concurrently.
pub fn spawn_stream(router: Router, auth: Auth, icy: bool) -> JoinHandle<(StatusCode, Vec<u8>)> {
    tokio::spawn(async move { stream_body(&router, auth, icy).await })
}

/// Starts a local fake upstream that writes the scripted body and then holds or closes.
pub async fn scripted_upstream(
    head: &str,
    body: Vec<u8>,
    hold_after_body: Duration,
) -> (String, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let head = head.to_owned();
    let body = Arc::new(body);
    let task = tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut request = [0; 2048];
            let _ = socket.read(&mut request).await;
            if socket.write_all(head.as_bytes()).await.is_err() {
                continue;
            }
            for chunk in body.chunks(4096) {
                if socket.write_all(chunk).await.is_err() {
                    break;
                }
            }
            if !hold_after_body.is_zero() {
                tokio::time::sleep(hold_after_body).await;
            }
        }
    });
    (format!("http://{address}/radio"), task)
}

/// Starts a local upstream that sends `first`, waits for the gate, then sends `second`.
pub async fn gated_upstream(
    head: &str,
    first: Vec<u8>,
    second: Vec<u8>,
    hold_after: Duration,
) -> (String, watch::Sender<bool>, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let head = head.to_owned();
    let (gate_tx, gate_rx) = watch::channel(false);
    let task = tokio::spawn(async move {
        let Ok((mut socket, _)) = listener.accept().await else {
            return;
        };
        let mut request = [0; 2048];
        let _ = socket.read(&mut request).await;
        if socket.write_all(head.as_bytes()).await.is_err() {
            return;
        }
        if socket.write_all(&first).await.is_err() {
            return;
        }
        let mut gate_rx = gate_rx;
        loop {
            if *gate_rx.borrow() {
                break;
            }
            if gate_rx.changed().await.is_err() {
                return;
            }
        }
        if socket.write_all(&second).await.is_err() {
            return;
        }
        if !hold_after.is_zero() {
            tokio::time::sleep(hold_after).await;
        }
    });
    (format!("http://{address}/radio"), gate_tx, task)
}

/// Builds a hub with millisecond-level timeouts for bounded failure tests.
pub fn hub_with_timeouts(ready_ms: u64, commit_ms: u64, settings_ms: u64) -> RecordingBridgeHub {
    RecordingBridgeHub::with_timeouts(RecordingBridgeTimeouts {
        ready: Duration::from_millis(ready_ms),
        commit: Duration::from_millis(commit_ms),
        settings_read: Duration::from_millis(settings_ms),
        outbound_send: Duration::from_millis(500),
    })
}

/// Serializes tests that assert global `ogg_transcode` discard metric deltas.
pub static OGG_METRIC_SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Polls an in-memory predicate until it produces a value.
pub async fn wait_for<T>(mut check: impl FnMut() -> Option<T>) -> T {
    for _ in 0..500 {
        if let Some(value) = check() {
            return value;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("condition was not observed before timeout");
}

/// Returns the summed counter value of one metric matching one label value.
pub fn metric_sum(metric: &MetricDef, label_key: &str, label_value: &str) -> u64 {
    Registry::global()
        .snapshot()
        .into_iter()
        .filter(|row| row.metric == metric)
        .filter(|row| {
            row.labels
                .iter()
                .any(|(key, value)| *key == label_key && value == label_value)
        })
        .map(|row| match row.value {
            SnapshotValue::Counter(value) => value,
            _ => 0,
        })
        .sum()
}

/// Returns whether any metric series carries all supplied label pairs.
pub fn metric_has_labels(metric: &MetricDef, labels: &[(&str, &str)]) -> bool {
    Registry::global().snapshot().into_iter().any(|row| {
        row.metric == metric
            && labels.iter().all(|(key, value)| {
                row.labels
                    .iter()
                    .any(|(row_key, row_value)| row_key == key && row_value == value)
            })
    })
}
