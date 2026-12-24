#![allow(dead_code)]
//! Shared deterministic fixtures for relay listening-history HTTP tests.

use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use async_trait::async_trait;
use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Request, StatusCode, header},
};
use rockserver::{
    auth::{
        ActiveSession, BrowserSessionResolver, NativeSessionLookupError, NativeSessionResolver,
        SecretHash,
    },
    http::RouterBuilder,
    listening::{InMemoryListeningStore, ListeningSession, ListeningStore, TrackObservation},
    search::{
        Embedding, RankedStation, RepositoryError, SearchConstraints, SearchQuery, Station,
        StationHealth, StationRepository,
    },
};
use sha2::{Digest, Sha256};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    task::JoinHandle,
};
use tower::ServiceExt;
use uuid::Uuid;

/// Valid opaque native bearer token used by the deterministic resolver.
pub const NATIVE_TOKEN: &str = "relay-native-bearer-marker";
/// Valid opaque browser cookie value used by the deterministic resolver.
pub const BROWSER_COOKIE: &str = "relay-browser-cookie-marker";
/// Trusted proxy header token required for browser requests.
pub const PROXY_TOKEN: &str = "relay-proxy-token";

/// Browser account derived from [`BROWSER_COOKIE`].
pub fn browser_user() -> Uuid {
    Uuid::from_u128(0xB000_0000_0000_0000_0000_0000_0000_0001)
}

/// Native account derived from [`NATIVE_TOKEN`].
pub fn native_user() -> Uuid {
    Uuid::from_u128(0xA000_0000_0000_0000_0000_0000_0000_0002)
}

/// Native device derived from [`NATIVE_TOKEN`].
pub fn native_device() -> Uuid {
    Uuid::from_u128(0xD000_0000_0000_0000_0000_0000_0000_0003)
}

/// Computes the same SHA-256 token hash used by the HTTP transport.
pub fn hash(value: &str) -> SecretHash {
    SecretHash::new(Sha256::digest(value.as_bytes()).into())
}

/// Deterministic native-session resolver accepting only [`NATIVE_TOKEN`].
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
                user_id: native_user(),
                device_id: native_device(),
            }))
        } else {
            Ok(None)
        }
    }
}

/// Deterministic browser-session resolver accepting only [`BROWSER_COOKIE`].
pub struct FakeBrowserResolver;

#[async_trait]
impl BrowserSessionResolver for FakeBrowserResolver {
    async fn resolve_browser_session_user(
        &self,
        session_token_hash: &SecretHash,
    ) -> Result<Option<Uuid>, ()> {
        Ok((session_token_hash == &hash(BROWSER_COOKIE)).then(browser_user))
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

/// Builds a test router accepting an arbitrary listening store implementation.
pub fn router_builder_with_listening_store(
    url: String,
    store: Arc<dyn ListeningStore>,
) -> RouterBuilder {
    RouterBuilder::new()
        .with_repository(Arc::new(Catalog(url)))
        .with_control_session_resolver(Arc::new(FakeNativeResolver))
        .with_browser_session_resolver(Arc::new(FakeBrowserResolver))
        .with_trusted_proxy_token(PROXY_TOKEN)
        .with_listening_store(store)
        .with_relay_loopback(true)
}

/// Builds a test router with deterministic auth, loopback upstream, and an injected store.
pub fn router_builder(url: String, store: &InMemoryListeningStore) -> RouterBuilder {
    router_builder_with_listening_store(url, Arc::new(store.clone()))
}

/// Builds a standard test router.
pub fn router_for(url: String, store: &InMemoryListeningStore) -> Router {
    router_builder(url, store).build()
}

/// Authenticates one stream request as browser, native, or anonymous.
#[derive(Clone, Copy)]
pub enum Auth {
    Browser,
    Native,
    Anonymous,
}

/// Builds an authenticated or anonymous relay GET request with optional ICY header.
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
        Auth::Anonymous => builder,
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

/// Builds an ICY block segment: `metaint` audio bytes, length byte, padded title block.
pub fn icy_title_segment(audio: &[u8], title: &str) -> Vec<u8> {
    let mut block = format!("StreamTitle='{title}';").into_bytes();
    let blocks = block.len().div_ceil(16);
    block.resize(blocks * 16, 0);
    let mut bytes = audio.to_vec();
    bytes.push(blocks as u8);
    bytes.extend_from_slice(&block);
    bytes
}

/// Starts a local fake HTTP/ICY upstream that serves the same script on every connection.
pub async fn scripted_upstream(
    head: &'static str,
    body: Vec<u8>,
    hold_after_body: Duration,
) -> (String, Arc<AtomicUsize>, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let connections = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&connections);
    let body = Arc::new(body);
    let task = tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            seen.fetch_add(1, Ordering::SeqCst);
            let mut request = [0; 2048];
            let _ = socket.read(&mut request).await;
            if socket.write_all(head.as_bytes()).await.is_err() {
                continue;
            }
            for chunk in body.chunks(3) {
                if socket.write_all(chunk).await.is_err() {
                    break;
                }
                tokio::task::yield_now().await;
            }
            if !hold_after_body.is_zero() {
                tokio::time::sleep(hold_after_body).await;
            }
        }
    });
    (format!("http://{address}/radio"), connections, task)
}

/// Polls an in-memory store until the predicate observes a value.
pub async fn wait_for<T>(mut check: impl FnMut() -> Option<T>) -> T {
    for _ in 0..500 {
        if let Some(value) = check() {
            return value;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("condition was not observed before timeout");
}

/// Waits until exactly or at least `expected` sessions exist.
pub async fn wait_sessions(
    store: &InMemoryListeningStore,
    expected: usize,
) -> Vec<ListeningSession> {
    wait_for(|| {
        let sessions = store.sessions();
        (sessions.len() >= expected).then_some(sessions)
    })
    .await
}

/// Waits until every observed session is closed.
pub async fn wait_closed_sessions(
    store: &InMemoryListeningStore,
    expected: usize,
) -> Vec<ListeningSession> {
    wait_for(|| {
        let sessions = store.sessions();
        (sessions.len() >= expected && sessions.iter().all(|row| row.ended_at.is_some()))
            .then_some(sessions)
    })
    .await
}

/// Waits until observations satisfy a predicate and returns them.
pub async fn wait_observations(
    store: &InMemoryListeningStore,
    expected: usize,
) -> Vec<TrackObservation> {
    wait_for(|| {
        let observations = store.observations();
        (observations.len() >= expected).then_some(observations)
    })
    .await
}

/// Calls a JSON metadata endpoint with authentication.
pub async fn metadata_request(router: &Router, path: &str, auth: Auth) -> StatusCode {
    let mut builder = Request::get(path);
    builder = match auth {
        Auth::Browser => builder
            .header(
                header::COOKIE,
                format!("rockserver_browser={BROWSER_COOKIE}"),
            )
            .header("x-rockserver-proxy", PROXY_TOKEN),
        Auth::Native => builder.header(header::AUTHORIZATION, format!("Bearer {NATIVE_TOKEN}")),
        Auth::Anonymous => builder,
    };
    send(router, builder.body(Body::empty()).unwrap())
        .await
        .status()
}

/// Explicitly marks headers unused if a platform needs it; keeps imports stable.
pub fn _headers_type_hint(_: &HeaderMap) {}
