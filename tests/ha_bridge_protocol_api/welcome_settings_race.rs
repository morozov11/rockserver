//! Deterministic welcome/registration race against a concurrent recording-setting PUT.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use async_trait::async_trait;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use rockserver::{
    auth::{BrowserSessionResolver, SecretHash},
    ha_bridge::BridgeStore,
    http::{RecordingBridgeHub, RecordingBridgeTimeouts, RouterBuilder},
    recording::{
        NewTrackRecording, RecordingError, RecordingOutcome, RecordingStore, TrackRecordingListItem,
    },
};
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::sync::{Notify, mpsc};
use tower::ServiceExt;
use uuid::Uuid;

use super::{
    common::{FakeBridgeStore, OWNER, TOKEN, snapshot_and_ack},
    ws::{WsClient, spawn_server},
};

const COOKIE: &str = "welcome-race-cookie";
const CSRF: &str = "welcome-race-csrf";
const PROXY: &str = "welcome-race-proxy";

struct RacyRecordingStore {
    enabled: AtomicBool,
    reads: AtomicUsize,
    first_started: mpsc::UnboundedSender<()>,
    release: Arc<Notify>,
}

impl RacyRecordingStore {
    fn new(first_started: mpsc::UnboundedSender<()>, release: Arc<Notify>) -> Self {
        Self {
            enabled: AtomicBool::new(false),
            reads: AtomicUsize::new(0),
            first_started,
            release,
        }
    }
}

#[async_trait]
impl RecordingStore for RacyRecordingStore {
    async fn record_tracks_enabled(&self, _: Uuid) -> Result<bool, RecordingError> {
        if self.reads.fetch_add(1, Ordering::SeqCst) == 0 {
            let captured = self.enabled.load(Ordering::SeqCst);
            let _ = self.first_started.send(());
            self.release.notified().await;
            Ok(captured)
        } else {
            Ok(self.enabled.load(Ordering::SeqCst))
        }
    }

    async fn set_record_tracks_enabled(
        &self,
        _: Uuid,
        enabled: bool,
    ) -> Result<bool, RecordingError> {
        self.enabled.store(enabled, Ordering::SeqCst);
        Ok(true)
    }

    async fn insert_recording(
        &self,
        _: NewTrackRecording,
    ) -> Result<RecordingOutcome, RecordingError> {
        Err(RecordingError::Database)
    }

    async fn list_recordings_for_user(
        &self,
        _: Uuid,
        _: Option<&str>,
        _: usize,
        _: usize,
    ) -> Result<Vec<TrackRecordingListItem>, RecordingError> {
        Err(RecordingError::Database)
    }
}

struct BrowserResolver;

#[async_trait]
impl BrowserSessionResolver for BrowserResolver {
    async fn resolve_browser_session_user(&self, _: &SecretHash) -> Result<Option<Uuid>, ()> {
        Ok(None)
    }

    async fn resolve_browser_mutation_user(
        &self,
        session_token_hash: &SecretHash,
        csrf_token_hash: &SecretHash,
    ) -> Result<Option<Uuid>, ()> {
        let cookie = SecretHash::new(Sha256::digest(COOKIE.as_bytes()).into());
        let csrf = SecretHash::new(Sha256::digest(CSRF.as_bytes()).into());
        if session_token_hash == &cookie && csrf_token_hash == &csrf {
            Ok(Some(OWNER))
        } else {
            Ok(None)
        }
    }
}

#[tokio::test]
async fn put_during_welcome_delivers_the_new_setting_without_reconnect() {
    let (started_tx, mut started_rx) = mpsc::unbounded_channel();
    let release = Arc::new(Notify::new());
    let store = Arc::new(RacyRecordingStore::new(started_tx, release.clone()));
    let store_dyn: Arc<dyn RecordingStore> = store.clone();
    let hub = RecordingBridgeHub::with_timeouts(RecordingBridgeTimeouts {
        settings_read: Duration::from_secs(5),
        ..RecordingBridgeTimeouts::default()
    });
    let bridge: Arc<dyn BridgeStore> =
        FakeBridgeStore::new(OWNER, TOKEN, &["sensor.room_temperature"], "weather.home");
    let app = RouterBuilder::default()
        .with_ha_bridge(bridge)
        .with_recording_bridge(hub.clone())
        .with_recording_store(store_dyn)
        .with_browser_session_resolver(Arc::new(BrowserResolver))
        .with_trusted_proxy_token(PROXY)
        .build();
    let server = spawn_server(app.clone()).await;
    let (mut client, _) = WsClient::connect(server.address, TOKEN).await;
    client
        .send_json(&json!({
            "type": "integration.hello",
            "protocol_version": 2,
            "recording_capabilities": ["passthrough"],
        }))
        .await;
    started_rx
        .recv()
        .await
        .expect("welcome must await the first recording-store read");
    assert!(
        !hub.is_online(OWNER),
        "connection is not registered until the welcome is written"
    );

    let request = Request::builder()
        .method("PUT")
        .uri("/api/v1/browser/home-assistant/recording")
        .header("origin", "https://rockplatform.win")
        .header("x-forwarded-proto", "https")
        .header("x-rockserver-proxy", PROXY)
        .header("cookie", format!("rockserver_browser={COOKIE}"))
        .header("x-csrf-token", CSRF)
        .header("content-type", "application/json")
        .header("x-request-id", "welcome-race-request")
        .body(Body::from(r#"{"enabled":true}"#))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert!(
        !hub.is_online(OWNER),
        "PUT before registration cannot push to the pending bridge"
    );

    release.notify_one();
    let welcome = client.read_json().await;
    assert_eq!(welcome["type"], "integration.welcome");
    assert_eq!(welcome["protocol_version"], 2);
    assert_eq!(welcome["recording_enabled"], false);
    assert_eq!(
        client.read_json().await,
        json!({"type": "recording.settings", "enabled": true}),
        "the post-registration re-read must push the saved setting"
    );
    assert!(hub.is_online(OWNER));
    assert!(store.record_tracks_enabled(OWNER).await.unwrap());
    snapshot_and_ack(&mut client).await;
}
