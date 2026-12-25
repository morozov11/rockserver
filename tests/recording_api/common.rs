//! Shared deterministic fixtures for owner-scoped browser recording HTTP tests.

#![allow(dead_code)]

use std::sync::Arc;

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
    response::Response,
};
use rockserver::{
    auth::{BrowserSessionResolver, SecretHash},
    ha_bridge::BridgeStore,
    http::{RecordingBridgeHub, RecordingCapabilities, RouterBuilder},
    recording::{
        InMemoryRecordingStore, NewTrackRecording, OutputFormat, RecordingStore, SourceCodec,
        StorageMode,
    },
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use tower::ServiceExt;
use uuid::Uuid;

pub const OWNER_A: Uuid = Uuid::from_u128(0xA111_0000_0000_0000_0000_0000_0000_0001);
pub const OWNER_B: Uuid = Uuid::from_u128(0xB222_0000_0000_0000_0000_0000_0000_0002);
pub const REC_LATE: Uuid = Uuid::from_u128(0x1001);
pub const REC_MIDDLE: Uuid = Uuid::from_u128(0x1002);
pub const REC_EARLY: Uuid = Uuid::from_u128(0x1003);
pub const REC_FOREIGN: Uuid = Uuid::from_u128(0x2001);

pub const COOKIE_A: &str = "recording-cookie-owner-a-marker";
pub const COOKIE_B: &str = "recording-cookie-owner-b-marker";
pub const CSRF_A: &str = "recording-csrf-owner-a-marker";
pub const CSRF_B: &str = "recording-csrf-owner-b-marker";
pub const PROXY_TOKEN: &str = "recording-proxy-token-marker";
pub const ORIGIN: &str = "https://rockplatform.win";
pub const REQUEST_ID: &str = "recording-api-request-id";
pub const HA_TOKEN_A: &str = "ha1.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub const HA_TOKEN_B: &str = "ha1.bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

pub fn hash(value: &str) -> SecretHash {
    SecretHash::new(Sha256::digest(value.as_bytes()).into())
}

pub fn base() -> OffsetDateTime {
    OffsetDateTime::UNIX_EPOCH + Duration::days(20_000)
}

pub fn at(seconds: i64) -> OffsetDateTime {
    base() + Duration::seconds(seconds)
}

pub fn rfc3339(instant: OffsetDateTime) -> String {
    instant.format(&Rfc3339).unwrap()
}

fn sample_recording(
    id: Uuid,
    user_id: Uuid,
    station_id: &str,
    started_at: OffsetDateTime,
) -> NewTrackRecording {
    NewTrackRecording {
        id,
        user_id,
        station_id: station_id.to_owned(),
        raw_title: "Default Artist - Default Title".to_owned(),
        artist: Some("Default Artist".to_owned()),
        title: Some("Default Title".to_owned()),
        storage_mode: StorageMode::Passthrough,
        source_codec: SourceCodec::Mp3,
        output_format: OutputFormat::Mp3,
        bitrate_bps: 128_000,
        started_at,
        ended_at: started_at + Duration::seconds(60),
        duration_ms: 60_000,
        byte_size: 960_000,
        sha256: vec![0x5a; 32],
        relative_path: "recordings/default/default.mp3".to_owned(),
    }
}

/// Seeds two active owners with deterministic recordings and partial catalog names.
pub async fn seeded_store() -> Arc<InMemoryRecordingStore> {
    let store = Arc::new(InMemoryRecordingStore::new());
    store.create_user(OWNER_A);
    store.provision_integration(OWNER_A);
    store.create_user(OWNER_B);
    store.provision_integration(OWNER_B);
    store.set_station_name("station-alpha", "Alpha Radio");
    store.set_station_name("station-secret", "Secret Radio");

    let mut late = sample_recording(REC_LATE, OWNER_A, "station-alpha", at(300));
    late.raw_title = "Late Artist - Late Song".to_owned();
    late.artist = Some("Late Artist".to_owned());
    late.title = Some("Late Song".to_owned());
    late.duration_ms = 61_000;
    late.byte_size = 976_000;
    late.relative_path = "recordings/station-alpha/late.mp3".to_owned();

    let mut middle = sample_recording(REC_MIDDLE, OWNER_A, "station-missing", at(200));
    middle.raw_title = "Middle Raw Title".to_owned();
    middle.artist = None;
    middle.title = None;
    middle.source_codec = SourceCodec::Aac;
    middle.output_format = OutputFormat::Aac;
    middle.bitrate_bps = 96_000;
    middle.duration_ms = 32_000;
    middle.byte_size = 512_000;
    middle.ended_at = middle.started_at + Duration::seconds(32);
    middle.relative_path = "recordings/station-missing/middle.aac".to_owned();

    let mut early = sample_recording(REC_EARLY, OWNER_A, "station-alpha", at(100));
    early.raw_title = "Early Artist - Early Song".to_owned();
    early.artist = Some("Early Artist".to_owned());
    early.title = Some("Early Song".to_owned());
    early.storage_mode = StorageMode::OggTranscode;
    early.source_codec = SourceCodec::Opus;
    early.output_format = OutputFormat::Mp3;
    early.bitrate_bps = 192_000;
    early.relative_path = "recordings/station-alpha/early.mp3".to_owned();

    let mut foreign = sample_recording(REC_FOREIGN, OWNER_B, "station-secret", at(400));
    foreign.raw_title = "Foreign Artist - Foreign Title".to_owned();
    foreign.artist = Some("Foreign Artist".to_owned());
    foreign.title = Some("Foreign Title".to_owned());
    foreign.relative_path = "recordings/station-secret/foreign.mp3".to_owned();

    for recording in [late, middle, early, foreign] {
        store.insert_recording(recording).await.unwrap();
    }
    store
}

pub fn build_router(
    recording_store: Option<Arc<dyn RecordingStore>>,
    ha_bridge: Option<Arc<dyn BridgeStore>>,
    hub: RecordingBridgeHub,
    resolver: Arc<dyn BrowserSessionResolver>,
) -> Router {
    let mut builder = RouterBuilder::new()
        .with_browser_session_resolver(resolver)
        .with_trusted_proxy_token(PROXY_TOKEN)
        .with_recording_bridge(hub);
    if let Some(store) = recording_store {
        builder = builder.with_recording_store(store);
    }
    if let Some(bridge) = ha_bridge {
        builder = builder.with_ha_bridge(bridge);
    }
    builder.build()
}

pub fn browser_get(path: &str, cookie: Option<&str>, proxy: Option<&str>) -> Request<Body> {
    let mut builder = Request::get(path).header("x-request-id", REQUEST_ID);
    if let Some(cookie) = cookie {
        builder = builder.header(header::COOKIE, format!("rockserver_browser={cookie}"));
    }
    if let Some(proxy) = proxy {
        builder = builder.header("x-rockserver-proxy", proxy);
    }
    builder.body(Body::empty()).unwrap()
}

#[derive(Clone, Copy)]
pub struct SignedRequest<'a> {
    pub path: &'a str,
    pub cookie: Option<&'a str>,
    pub csrf: Option<&'a str>,
    pub proxy: Option<&'a str>,
    pub origin: Option<&'a str>,
    pub forwarded_proto: Option<&'a str>,
    pub body: Option<&'a str>,
    pub content_type: Option<&'a str>,
}

impl<'a> SignedRequest<'a> {
    pub fn put(path: &'a str, body: &'a str) -> Self {
        Self {
            path,
            cookie: Some(COOKIE_A),
            csrf: Some(CSRF_A),
            proxy: Some(PROXY_TOKEN),
            origin: Some(ORIGIN),
            forwarded_proto: Some("https"),
            body: Some(body),
            content_type: Some("application/json"),
        }
    }

    pub fn cookie(mut self, value: Option<&'a str>) -> Self {
        self.cookie = value;
        self
    }

    pub fn csrf(mut self, value: Option<&'a str>) -> Self {
        self.csrf = value;
        self
    }

    pub fn proxy(mut self, value: Option<&'a str>) -> Self {
        self.proxy = value;
        self
    }

    pub fn origin(mut self, value: Option<&'a str>) -> Self {
        self.origin = value;
        self
    }

    pub fn forwarded_proto(mut self, value: Option<&'a str>) -> Self {
        self.forwarded_proto = value;
        self
    }

    pub fn body(mut self, value: Option<&'a str>) -> Self {
        self.body = value;
        self
    }

    pub fn content_type(mut self, value: Option<&'a str>) -> Self {
        self.content_type = value;
        self
    }

    pub fn build(self) -> Request<Body> {
        let mut builder = Request::put(self.path).header("x-request-id", REQUEST_ID);
        if let Some(cookie) = self.cookie {
            builder = builder.header(header::COOKIE, format!("rockserver_browser={cookie}"));
        }
        if let Some(csrf) = self.csrf {
            builder = builder.header("x-csrf-token", csrf);
        }
        if let Some(proxy) = self.proxy {
            builder = builder.header("x-rockserver-proxy", proxy);
        }
        if let Some(origin) = self.origin {
            builder = builder.header("origin", origin);
        }
        if let Some(proto) = self.forwarded_proto {
            builder = builder.header("x-forwarded-proto", proto);
        }
        if let Some(content_type) = self.content_type {
            builder = builder.header(header::CONTENT_TYPE, content_type);
        }
        builder
            .body(
                self.body
                    .map_or_else(Body::empty, |text| Body::from(text.to_owned())),
            )
            .unwrap()
    }
}

pub async fn send(router: &Router, request: Request<Body>) -> Response {
    router.clone().oneshot(request).await.unwrap()
}

pub async fn json_body(response: Response) -> Value {
    let bytes = http_body_util::BodyExt::collect(response.into_body())
        .await
        .unwrap()
        .to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

pub async fn body_bytes(response: Response) -> Vec<u8> {
    http_body_util::BodyExt::collect(response.into_body())
        .await
        .unwrap()
        .to_bytes()
        .to_vec()
}

pub async fn expect_error(response: Response, status: StatusCode, code: &str) -> Value {
    assert_eq!(response.status(), status);
    let header_id = response
        .headers()
        .get("x-request-id")
        .expect("error response carries request id")
        .to_str()
        .unwrap()
        .to_owned();
    let body = json_body(response).await;
    assert_eq!(body["code"], code, "body: {body}");
    assert!(
        body["message"]
            .as_str()
            .is_some_and(|message| !message.is_empty()),
        "body: {body}"
    );
    assert_eq!(body["request_id"], header_id, "body: {body}");
    assert!(body["details"].is_object(), "body: {body}");
    body
}

pub async fn get_overview(router: &Router) -> Value {
    let response = send(
        router,
        browser_get(
            "/api/v1/browser/home-assistant",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get(header::CACHE_CONTROL),
        Some(&header::HeaderValue::from_static("no-store"))
    );
    assert_eq!(
        response
            .headers()
            .get("x-request-id")
            .unwrap()
            .to_str()
            .unwrap(),
        REQUEST_ID
    );
    json_body(response).await
}

pub async fn wait_online(hub: &RecordingBridgeHub, owner: Uuid) {
    for _ in 0..200 {
        if hub.is_online(owner) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(hub.is_online(owner), "bridge did not register in time");
}

pub async fn wait_offline(hub: &RecordingBridgeHub, owner: Uuid) {
    for _ in 0..200 {
        if !hub.is_online(owner) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(!hub.is_online(owner), "bridge did not unregister");
}

pub async fn wait_capabilities(
    hub: &RecordingBridgeHub,
    owner: Uuid,
    expected: RecordingCapabilities,
) {
    for _ in 0..200 {
        if hub.active_capabilities(owner) == Some(expected) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(hub.active_capabilities(owner), Some(expected));
}

pub fn forbidden_fragments() -> Vec<String> {
    vec![
        OWNER_A.to_string(),
        OWNER_B.to_string(),
        COOKIE_A.to_owned(),
        COOKIE_B.to_owned(),
        PROXY_TOKEN.to_owned(),
        CSRF_A.to_owned(),
        HA_TOKEN_A.to_owned(),
        HA_TOKEN_B.to_owned(),
        "user_id".to_owned(),
        "device_id".to_owned(),
        "session_id".to_owned(),
        "stream_url".to_owned(),
        "sha256".to_owned(),
    ]
}
