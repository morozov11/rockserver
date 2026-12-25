//! Unit tests for worker lifecycle, cleanup, metrics, and capability/stop behavior.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use axum::body::Bytes;
use time::OffsetDateTime;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::{
    ha_bridge::{
        BridgePrincipal, BridgeStore, BridgeStoreError, IngestOutcome, OwnerHaRead, SensorBatch,
        WeatherBatch,
    },
    http::{RecordingBridgeHub, RecordingCapabilities, RecordingStartSpec},
    metrics::{RECORDING_DISCARDED, Registry, SnapshotValue},
    recording::{
        DiscardReason, InMemoryRecordingStore, Mp3FrameHeader, OutputFormat, RecordingEvent,
        RecordingStart, RecordingStore, SourceCodec, StorageMode,
    },
};

use super::{
    service::ServiceDeps,
    types::{ActiveRecording, RecordingTap, TapShared},
    worker::RecordingWorker,
};

struct TestBridgeStore;

#[async_trait]
impl BridgeStore for TestBridgeStore {
    async fn provision(
        &self,
        _: Uuid,
        _: &[u8; 32],
        _: &[String],
        _: &str,
    ) -> Result<bool, BridgeStoreError> {
        Ok(false)
    }

    async fn read_owner(&self, _: Uuid) -> Result<OwnerHaRead, BridgeStoreError> {
        Ok(OwnerHaRead::disconnected())
    }

    async fn update_selection(
        &self,
        _: Uuid,
        _: &[String],
        _: &str,
    ) -> Result<bool, BridgeStoreError> {
        Ok(false)
    }

    async fn revoke(&self, _: Uuid) -> Result<(), BridgeStoreError> {
        Ok(())
    }

    async fn authenticate(
        &self,
        _: &[u8; 32],
    ) -> Result<Option<BridgePrincipal>, BridgeStoreError> {
        Ok(None)
    }

    async fn begin(&self, _: &BridgePrincipal, _: Uuid) -> Result<(), BridgeStoreError> {
        Ok(())
    }

    async fn sensors(
        &self,
        _: &BridgePrincipal,
        _: Uuid,
        _: SensorBatch,
        _: bool,
    ) -> Result<IngestOutcome, BridgeStoreError> {
        Ok(IngestOutcome::Accepted)
    }

    async fn weather(
        &self,
        _: &BridgePrincipal,
        _: Uuid,
        _: WeatherBatch,
    ) -> Result<IngestOutcome, BridgeStoreError> {
        Ok(IngestOutcome::Accepted)
    }

    async fn heartbeat(&self, _: &BridgePrincipal, _: Uuid) -> Result<bool, BridgeStoreError> {
        Ok(true)
    }
}

fn discard_count(metrics: &Registry, reason: &str) -> u64 {
    metrics
        .snapshot()
        .into_iter()
        .filter(|row| row.metric == &RECORDING_DISCARDED)
        .filter(|row| {
            row.labels
                .iter()
                .any(|(key, value)| *key == "reason" && value == reason)
        })
        .map(|row| match row.value {
            SnapshotValue::Counter(value) => value,
            _ => 0,
        })
        .sum()
}

async fn wait_until(mut condition: impl FnMut() -> bool) {
    for _ in 0..400 {
        if condition() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("condition was not observed before timeout");
}

struct WorkerFixture {
    tap: RecordingTap,
    shared: Arc<TapShared>,
    metrics: Arc<Registry>,
    store: Arc<InMemoryRecordingStore>,
    outbound: mpsc::Receiver<super::super::ha_bridge::BridgeOutboundFrame>,
    task: tokio::task::JoinHandle<()>,
}

async fn worker_fixture(capacity: usize) -> WorkerFixture {
    let owner = Uuid::from_u128(1);
    let store = Arc::new(InMemoryRecordingStore::new());
    store.create_user(owner);
    store.provision_integration(owner);
    assert!(store.set_record_tracks_enabled(owner, true).await.unwrap());
    let hub = RecordingBridgeHub::default();
    let outbound = hub.register_test_bridge(
        owner,
        RecordingCapabilities {
            passthrough: true,
            ogg_transcode: false,
        },
    );
    let metrics = Arc::new(Registry::new());
    let deps = Arc::new(ServiceDeps {
        bridge_store: Arc::new(TestBridgeStore),
        recording_store: store.clone() as Arc<dyn RecordingStore>,
        hub,
        metrics: Arc::clone(&metrics),
        poll_interval: Duration::from_millis(20),
        tap_capacity: capacity,
    });
    let shared = Arc::new(TapShared::new(true));
    let (sender, receiver) = mpsc::channel(capacity);
    let tap = RecordingTap::new(sender, Arc::clone(&shared));
    let worker = RecordingWorker::new(
        deps,
        owner,
        "station".to_owned(),
        Arc::clone(&shared),
        receiver,
    );
    let task = tokio::spawn(worker.run());
    WorkerFixture {
        tap,
        shared,
        metrics,
        store,
        outbound,
        task,
    }
}

async fn next_outbound_text(
    outbound: &mut mpsc::Receiver<super::super::ha_bridge::BridgeOutboundFrame>,
) -> String {
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(2), outbound.recv())
            .await
            .expect("outbound frame before timeout")
            .expect("outbound channel open");
        if let super::super::ha_bridge::BridgeOutboundFrame::Text(text) = frame {
            return text;
        }
    }
}

fn mp3_frame_128k() -> Vec<u8> {
    let header_bytes = [0xFF, 0xFB, 0x90, 0x00];
    let header = Mp3FrameHeader::parse(&header_bytes).expect("valid MP3 fixture header");
    let mut frame = vec![0u8; header.frame_len];
    frame[..4].copy_from_slice(&header_bytes);
    frame
}

async fn feed_active_track(tap: &RecordingTap) {
    let frame = mp3_frame_128k();
    let audio = Bytes::from([frame.clone(), frame.clone()].concat());
    tap.on_audio(&audio);
    tap.on_title(Some("Baseline - Artist"), OffsetDateTime::UNIX_EPOCH);
    tap.on_audio(&audio);
    tap.on_title(Some("Artist - Song"), OffsetDateTime::UNIX_EPOCH);
    tap.on_audio(&audio);
}

#[tokio::test]
async fn terminal_stop_deactivates_tap_without_queueing_after_stop() {
    let fixture = worker_fixture(1).await;
    fixture
        .tap
        .on_audio(&Bytes::from_static(b"#EXTM3U\n#EXT-X-VERSION:3\n"));
    wait_until(|| discard_count(&fixture.metrics, "unsupported_format") == 1).await;
    assert!(!fixture.shared.is_active());
    fixture.tap.on_audio(&Bytes::from_static(b"after-stop-1"));
    fixture.tap.on_audio(&Bytes::from_static(b"after-stop-2"));
    assert!(!fixture.shared.failed());
    assert_eq!(discard_count(&fixture.metrics, "buffer_overflow"), 0);
    drop(fixture.tap);
    tokio::time::timeout(Duration::from_secs(2), fixture.task)
        .await
        .expect("worker exits after tap close")
        .expect("worker task does not panic");
}

#[tokio::test]
async fn zero_audio_channel_close_emits_no_discard_metric() {
    let fixture = worker_fixture(4).await;
    drop(fixture.tap);
    tokio::time::timeout(Duration::from_secs(2), fixture.task)
        .await
        .expect("worker exits after tap close")
        .expect("worker task does not panic");
    let rows = fixture.metrics.snapshot();
    assert!(
        rows.iter().all(|row| row.metric != &RECORDING_DISCARDED),
        "zero-audio session must not emit a discard metric"
    );
}

#[tokio::test]
async fn channel_close_and_server_interruption_discard_active_bridge_recording() {
    for send_session_end in [false, true] {
        let mut fixture = worker_fixture(64).await;
        feed_active_track(&fixture.tap).await;
        let start = next_outbound_text(&mut fixture.outbound).await;
        assert!(start.contains("\"recording.start\""), "{start}");
        if send_session_end {
            fixture.tap.on_session_end(true, OffsetDateTime::UNIX_EPOCH);
        }
        drop(fixture.tap);
        let discard = next_outbound_text(&mut fixture.outbound).await;
        assert!(discard.contains("\"recording.discard\""), "{discard}");
        assert!(discard.contains("\"interrupted\""), "{discard}");
        tokio::time::timeout(Duration::from_secs(2), fixture.task)
            .await
            .expect("worker exits after cleanup")
            .expect("worker task does not panic");
        assert_eq!(discard_count(&fixture.metrics, "interrupted"), 1);
        assert!(fixture.store.recordings().is_empty());
    }
}
#[tokio::test]
async fn interrupted_discards_are_order_independent_and_count_each_started_slot_once() {
    for reverse in [false, true] {
        let owner = Uuid::from_u128(1);
        let store = Arc::new(InMemoryRecordingStore::new());
        store.create_user(owner);
        store.provision_integration(owner);
        assert!(store.set_record_tracks_enabled(owner, true).await.unwrap());
        let hub = RecordingBridgeHub::default();
        let mut outbound = hub.register_test_bridge(
            owner,
            RecordingCapabilities {
                passthrough: true,
                ogg_transcode: false,
            },
        );
        let metrics = Arc::new(Registry::new());
        let deps = Arc::new(ServiceDeps {
            bridge_store: Arc::new(TestBridgeStore),
            recording_store: store as Arc<dyn RecordingStore>,
            hub: hub.clone(),
            metrics: Arc::clone(&metrics),
            poll_interval: Duration::from_millis(20),
            tap_capacity: 8,
        });
        let shared = Arc::new(TapShared::new(true));
        let (_sender, receiver) = mpsc::channel(8);
        let mut worker = RecordingWorker::new(deps, owner, "station".to_owned(), shared, receiver);

        let mut ids = Vec::new();
        for index in 0..2 {
            let id = Uuid::from_u128(0x100 + index);
            ids.push(id);
            let start = RecordingStart {
                recording_id: id,
                raw_title: "Artist - Title".to_owned(),
                storage_mode: StorageMode::Passthrough,
                source_codec: SourceCodec::Mp3,
                output_format: OutputFormat::Mp3,
                bitrate_bps: 128_000,
                relative_path: format!("recordings/station/slot-{index}.mp3"),
                started_at: OffsetDateTime::UNIX_EPOCH,
            };
            let bridge = hub
                .start_recording(owner, RecordingStartSpec::from(&start))
                .expect("stub bridge starts active recording");
            worker
                .active
                .insert(id, ActiveRecording::from_start(bridge, &start));
        }
        let mut events = vec![
            RecordingEvent::Discard {
                recording_id: None,
                reason: DiscardReason::Interrupted,
            },
            RecordingEvent::Discard {
                recording_id: None,
                reason: DiscardReason::Interrupted,
            },
            RecordingEvent::Discard {
                recording_id: Some(ids[0]),
                reason: DiscardReason::Interrupted,
            },
            RecordingEvent::Discard {
                recording_id: Some(ids[1]),
                reason: DiscardReason::Interrupted,
            },
        ];
        if reverse {
            events.reverse();
        }
        worker.process_events(events).await;
        assert_eq!(discard_count(&metrics, "interrupted"), 2);
        let mut discards = 0;
        while let Ok(frame) = outbound.try_recv() {
            if let super::super::ha_bridge::BridgeOutboundFrame::Text(text) = frame
                && text.contains("\"recording.discard\"")
            {
                discards += 1;
            }
        }
        assert_eq!(discards, 2);
        assert!(worker.active.is_empty());
    }
}
