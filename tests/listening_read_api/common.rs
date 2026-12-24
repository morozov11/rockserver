//! Shared deterministic fixtures for owner-scoped listening-history HTTP tests.

#![allow(dead_code)]

use std::sync::Arc;

use async_trait::async_trait;
use axum::{
    Router,
    body::Body,
    http::{Request, header},
};
use rockserver::{
    auth::{BrowserSessionResolver, SecretHash},
    http::RouterBuilder,
    listening::{InMemoryListeningStore, parse_artist_title},
    listening::{ListeningEvent, ListeningStore},
};
use sha2::{Digest, Sha256};
use time::{Duration, OffsetDateTime};
use tower::ServiceExt;
use uuid::Uuid;

pub const COOKIE_A: &str = "listening-cookie-owner-a-marker";
pub const COOKIE_B: &str = "listening-cookie-owner-b-marker";
pub const PROXY_TOKEN: &str = "listening-proxy-token";

pub fn owner_a() -> Uuid {
    Uuid::from_u128(0xA111_0000_0000_0000_0000_0000_0000_0001)
}

pub fn owner_b() -> Uuid {
    Uuid::from_u128(0xB222_0000_0000_0000_0000_0000_0000_0002)
}

pub fn observation_id(value: u128) -> Uuid {
    Uuid::from_u128(value)
}

pub fn hash(value: &str) -> SecretHash {
    SecretHash::new(Sha256::digest(value.as_bytes()).into())
}

pub struct FakeBrowserResolver;

#[async_trait]
impl BrowserSessionResolver for FakeBrowserResolver {
    async fn resolve_browser_session_user(
        &self,
        session_token_hash: &SecretHash,
    ) -> Result<Option<Uuid>, ()> {
        if session_token_hash == &hash(COOKIE_A) {
            Ok(Some(owner_a()))
        } else if session_token_hash == &hash(COOKIE_B) {
            Ok(Some(owner_b()))
        } else {
            Ok(None)
        }
    }
}

pub struct FailingListeningStore;

#[async_trait]
impl ListeningStore for FailingListeningStore {
    async fn apply(
        &self,
        _: ListeningEvent,
    ) -> Result<rockserver::listening::RecordOutcome, rockserver::listening::ListeningError> {
        Err(rockserver::listening::ListeningError::Database)
    }

    async fn close_stale_sessions(
        &self,
        _: OffsetDateTime,
    ) -> Result<rockserver::listening::SessionSweep, rockserver::listening::ListeningError> {
        Ok(rockserver::listening::SessionSweep::default())
    }

    async fn list_stations_for_user(
        &self,
        _: Uuid,
        _: usize,
        _: usize,
    ) -> Result<
        Vec<rockserver::listening::ListeningStationSummary>,
        rockserver::listening::ListeningError,
    > {
        Err(rockserver::listening::ListeningError::Database)
    }

    async fn list_songs_for_user(
        &self,
        _: Uuid,
        _: Option<&str>,
        _: usize,
        _: usize,
    ) -> Result<
        Vec<rockserver::listening::ListeningSongObservation>,
        rockserver::listening::ListeningError,
    > {
        Err(rockserver::listening::ListeningError::Database)
    }
}

fn stamp(base: OffsetDateTime, seconds: i64) -> OffsetDateTime {
    base + Duration::seconds(seconds)
}

fn title_event(id: Uuid, session: Uuid, at: OffsetDateTime, raw_title: &str) -> ListeningEvent {
    let (artist, title) = parse_artist_title(raw_title);
    ListeningEvent::TitleObserved {
        observation_id: id,
        session_id: session,
        observed_from: at,
        raw_title: raw_title.into(),
        artist,
        title,
    }
}

/// Seeds deterministic owner A and owner B observations with known ordering.
pub async fn seeded_store() -> InMemoryListeningStore {
    let store = InMemoryListeningStore::new();
    let base = OffsetDateTime::UNIX_EPOCH + Duration::days(20_000);
    let session_a1 = Uuid::from_u128(0x101);
    let session_a2 = Uuid::from_u128(0x102);
    let session_a3 = Uuid::from_u128(0x103);
    let session_b = Uuid::from_u128(0x201);

    store
        .apply(ListeningEvent::SessionStarted {
            session_id: session_a1,
            user_id: owner_a(),
            device_id: None,
            station_id: "station-alpha".into(),
            started_at: stamp(base, 0),
        })
        .await
        .unwrap();
    store
        .apply(title_event(
            observation_id(0x1001),
            session_a1,
            stamp(base, 10),
            "Artist Alpha - First Song",
        ))
        .await
        .unwrap();
    store
        .apply(ListeningEvent::SessionStarted {
            session_id: session_a2,
            user_id: owner_a(),
            device_id: None,
            station_id: "station-beta".into(),
            started_at: stamp(base, 100),
        })
        .await
        .unwrap();
    store
        .apply(title_event(
            observation_id(0x1002),
            session_a2,
            stamp(base, 120),
            "Raw Beta Title",
        ))
        .await
        .unwrap();
    store
        .apply(ListeningEvent::SessionStarted {
            session_id: session_a3,
            user_id: owner_a(),
            device_id: None,
            station_id: "station-alpha".into(),
            started_at: stamp(base, 200),
        })
        .await
        .unwrap();
    store
        .apply(title_event(
            observation_id(0x1003),
            session_a3,
            stamp(base, 240),
            "Artist Alpha - Second Song",
        ))
        .await
        .unwrap();
    store
        .apply(ListeningEvent::SessionStarted {
            session_id: session_b,
            user_id: owner_b(),
            device_id: None,
            station_id: "station-secret".into(),
            started_at: stamp(base, 300),
        })
        .await
        .unwrap();
    store
        .apply(title_event(
            observation_id(0x2001),
            session_b,
            stamp(base, 360),
            "Foreign Artist - Secret Title",
        ))
        .await
        .unwrap();

    store.set_station_name("station-alpha", "Alpha Radio");
    store.set_station_name("station-beta", "Beta Radio");
    store
}

/// Builds a router with deterministic resolver, trusted proxy, and injected store.
pub fn router_with_store(store: Arc<dyn ListeningStore>) -> Router {
    RouterBuilder::new()
        .with_browser_session_resolver(Arc::new(FakeBrowserResolver))
        .with_trusted_proxy_token(PROXY_TOKEN)
        .with_listening_store(store)
        .build()
}

pub fn default_router(store: &InMemoryListeningStore) -> Router {
    router_with_store(Arc::new(store.clone()))
}

pub fn browser_request(path: &str, cookie: Option<&str>, proxy: Option<&str>) -> Request<Body> {
    let mut builder = Request::get(path);
    if let Some(cookie) = cookie {
        builder = builder.header(header::COOKIE, format!("rockserver_browser={cookie}"));
    }
    if let Some(proxy) = proxy {
        builder = builder.header("x-rockserver-proxy", proxy);
    }
    builder.body(Body::empty()).unwrap()
}

pub async fn send(router: &Router, request: Request<Body>) -> axum::response::Response {
    router.clone().oneshot(request).await.unwrap()
}

pub async fn json_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = http_body_util::BodyExt::collect(response.into_body())
        .await
        .unwrap()
        .to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}
