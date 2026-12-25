//! Deterministic tests for post-registration settings reconciliation failures and identity scope.

use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use async_trait::async_trait;
use rockserver::{
    ha_bridge::BridgeStore,
    http::{RecordingBridgeHub, RecordingBridgeTimeouts, RouterBuilder},
    recording::{
        NewTrackRecording, RecordingError, RecordingOutcome, RecordingStore, TrackRecordingListItem,
    },
};
use tokio::sync::{Notify, mpsc};
use uuid::Uuid;

use super::{
    common::{FakeBridgeStore, OWNER, TOKEN, heartbeat_barrier, hello_v2, snapshot_and_ack},
    ws::{WsClient, spawn_server},
};

enum SecondRead {
    Error,
    Hang,
}

struct ScriptedRecordingStore {
    first: bool,
    second: SecondRead,
    reads: AtomicUsize,
}

impl ScriptedRecordingStore {
    fn new(first: bool, second: SecondRead) -> Self {
        Self {
            first,
            second,
            reads: AtomicUsize::new(0),
        }
    }
}

#[async_trait]
impl RecordingStore for ScriptedRecordingStore {
    async fn record_tracks_enabled(&self, _: Uuid) -> Result<bool, RecordingError> {
        if self.reads.fetch_add(1, Ordering::SeqCst) == 0 {
            return Ok(self.first);
        }
        match &self.second {
            SecondRead::Error => Err(RecordingError::Database),
            SecondRead::Hang => std::future::pending().await,
        }
    }

    async fn set_record_tracks_enabled(&self, _: Uuid, _: bool) -> Result<bool, RecordingError> {
        Err(RecordingError::Database)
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

struct ReplacementRecordingStore {
    reads: AtomicUsize,
    second_started: mpsc::UnboundedSender<()>,
    second_release: Arc<Notify>,
}

#[async_trait]
impl RecordingStore for ReplacementRecordingStore {
    async fn record_tracks_enabled(&self, _: Uuid) -> Result<bool, RecordingError> {
        match self.reads.fetch_add(1, Ordering::SeqCst) {
            0 => Ok(true),
            1 => {
                let _ = self.second_started.send(());
                self.second_release.notified().await;
                Ok(false)
            }
            _ => Ok(true),
        }
    }

    async fn set_record_tracks_enabled(&self, _: Uuid, _: bool) -> Result<bool, RecordingError> {
        Err(RecordingError::Database)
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

fn race_app(store: Arc<dyn RecordingStore>, hub: RecordingBridgeHub) -> axum::Router {
    let bridge: Arc<dyn BridgeStore> =
        FakeBridgeStore::new(OWNER, TOKEN, &["sensor.room_temperature"], "weather.home");
    RouterBuilder::default()
        .with_ha_bridge(bridge)
        .with_recording_bridge(hub)
        .with_recording_store(store)
        .build()
}

#[tokio::test]
async fn second_read_error_or_timeout_does_not_push_a_false_setting() {
    for second in [SecondRead::Error, SecondRead::Hang] {
        let store: Arc<dyn RecordingStore> = Arc::new(ScriptedRecordingStore::new(true, second));
        let hub = RecordingBridgeHub::with_timeouts(RecordingBridgeTimeouts {
            settings_read: Duration::from_millis(60),
            ..RecordingBridgeTimeouts::default()
        });
        let server = spawn_server(race_app(store, hub.clone())).await;
        let (mut client, _) = WsClient::connect(server.address, TOKEN).await;
        let welcome = hello_v2(&mut client, &["passthrough"]).await;
        assert_eq!(welcome["recording_enabled"], true);
        // A spurious `recording.settings {enabled:false}` would be queued ahead of the snapshot
        // acknowledgement; the heartbeat additionally proves the session stays usable.
        snapshot_and_ack(&mut client).await;
        heartbeat_barrier(&mut client).await;
        assert!(hub.is_online(OWNER));
    }
}

#[tokio::test]
async fn stale_welcome_reconciliation_does_not_push_into_a_replacement_bridge() {
    let (started_tx, mut started_rx) = mpsc::unbounded_channel();
    let release = Arc::new(Notify::new());
    let store: Arc<dyn RecordingStore> = Arc::new(ReplacementRecordingStore {
        reads: AtomicUsize::new(0),
        second_started: started_tx,
        second_release: release.clone(),
    });
    let hub = RecordingBridgeHub::with_timeouts(RecordingBridgeTimeouts {
        settings_read: Duration::from_secs(5),
        ..RecordingBridgeTimeouts::default()
    });
    let server = spawn_server(race_app(store, hub.clone())).await;

    // A sends hello: first read is true, welcome true, then its second read blocks.
    let (mut client_a, _) = WsClient::connect(server.address, TOKEN).await;
    let welcome_a = hello_v2(&mut client_a, &["passthrough"]).await;
    assert_eq!(welcome_a["recording_enabled"], true);
    started_rx.recv().await.expect("A second read must start");

    // B replaces A while A is still awaiting its second read.
    let (mut client_b, _) = WsClient::connect(server.address, TOKEN).await;
    let welcome_b = hello_v2(&mut client_b, &["passthrough"]).await;
    assert_eq!(welcome_b["recording_enabled"], true);
    snapshot_and_ack(&mut client_b).await;
    assert!(hub.is_online(OWNER));

    // A finishes with false, differing from A's welcome; it must not reach B's connection.
    release.notify_one();
    let (code, reason) = client_a.read_close().await;
    assert_eq!(code, Some(1008));
    assert_eq!(reason, "stale_session");
    heartbeat_barrier(&mut client_b).await;
    assert!(hub.is_online(OWNER));
}
