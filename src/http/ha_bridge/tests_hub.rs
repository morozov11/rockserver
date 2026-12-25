//! Deterministic unit tests for bounded queues, replacement and timeout cleanup.

use std::{collections::HashSet, time::Duration};

use time::OffsetDateTime;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::{
    ha_bridge::BridgePrincipal,
    recording::{OutputFormat, SourceCodec, StorageMode},
};

use super::super::{
    protocol::{MAX_RECORDING_BYTE_SIZE, MAX_RECORDING_DURATION_MS, RecordingCapabilities},
    registry::{
        BridgeIdentity, BridgeOutboundFrame, BridgeRecordingEvent, DispatchOutcome,
        RecordingBridgeHub,
    },
    types::{RecordingBridgeError, RecordingBridgeTimeouts, RecordingStartSpec},
};

fn identity(user_id: Uuid, integration_id: Uuid, connection_id: Uuid) -> BridgeIdentity {
    BridgeIdentity {
        user_id,
        integration_id,
        epoch: Uuid::new_v4(),
        connection_id,
    }
}

fn passthrough_spec(recording_id: Uuid, path: &str) -> RecordingStartSpec {
    RecordingStartSpec {
        recording_id,
        relative_path: path.to_owned(),
        storage_mode: StorageMode::Passthrough,
        source_codec: SourceCodec::Mp3,
        output_format: OutputFormat::Mp3,
        bitrate_bps: 128_000,
        started_at: OffsetDateTime::UNIX_EPOCH,
    }
}

fn principal(identity: BridgeIdentity) -> BridgePrincipal {
    BridgePrincipal {
        user_id: identity.user_id,
        integration_id: identity.integration_id,
        credential_hash: [0; 32],
        sensors: HashSet::new(),
        weather_entity: "weather.home".to_owned(),
    }
}

async fn register_fake(
    hub: &RecordingBridgeHub,
    identity: BridgeIdentity,
    capacity: usize,
    capabilities: RecordingCapabilities,
) -> mpsc::Receiver<BridgeOutboundFrame> {
    let (outbound_tx, outbound_rx) = mpsc::channel(capacity);
    let (signal_tx, _signal_rx) = mpsc::channel(1);
    hub.register(
        identity,
        principal(identity),
        capabilities,
        outbound_tx,
        signal_tx,
    );
    outbound_rx
}

#[tokio::test]
async fn bounded_outbound_queue_aborts_chunks_and_start_with_queue_full() {
    let hub = RecordingBridgeHub::default();
    let user = Uuid::new_v4();
    let id = identity(user, Uuid::new_v4(), Uuid::new_v4());
    let caps = RecordingCapabilities {
        passthrough: true,
        ogg_transcode: true,
    };
    let mut outbound = register_fake(&hub, id, 2, caps).await;
    let recording_id = Uuid::new_v4();
    let mut recording = hub
        .start_recording(
            user,
            passthrough_spec(recording_id, "recordings/s/queue.mp3"),
        )
        .unwrap();
    recording.send_chunk(b"one").unwrap();
    assert_eq!(
        recording.send_chunk(b"two"),
        Err(RecordingBridgeError::QueueFull)
    );
    assert_eq!(
        recording.wait_ready().await,
        Err(RecordingBridgeError::InvalidState)
    );

    let BridgeOutboundFrame::Text(start) = outbound.try_recv().unwrap() else {
        panic!("expected start text frame");
    };
    assert!(start.contains("\"type\":\"recording.start\""));
    assert!(start.contains(&recording_id.to_string()));
    let BridgeOutboundFrame::Binary(chunk) = outbound.try_recv().unwrap() else {
        panic!("expected chunk binary frame");
    };
    assert_eq!(chunk[0], 1);
    assert_eq!(&chunk[1..17], recording_id.as_bytes());
    assert_eq!(&chunk[17..21], &0_u32.to_be_bytes());
    assert_eq!(&chunk[21..], b"one");
    assert!(outbound.try_recv().is_err());

    // A full queue also rejects start and setting pushes without blocking.
    let hub = RecordingBridgeHub::default();
    let user = Uuid::new_v4();
    let id = identity(user, Uuid::new_v4(), Uuid::new_v4());
    let mut outbound = register_fake(&hub, id, 1, caps).await;
    assert!(hub.push_settings(user, true));
    assert!(!hub.push_settings(user, false));
    let spec = passthrough_spec(Uuid::new_v4(), "recordings/s/start.mp3");
    assert_eq!(
        hub.start_recording(user, spec.clone()).unwrap_err(),
        RecordingBridgeError::QueueFull
    );
    let BridgeOutboundFrame::Text(settings) = outbound.try_recv().unwrap() else {
        panic!("expected settings text frame");
    };
    assert!(settings.contains("recording.settings"));
    // The rejected start did not leak a pending slot.
    let expected_id = spec.recording_id;
    let recording = hub.start_recording(user, spec).unwrap();
    assert_eq!(recording.recording_id(), expected_id);
}

#[tokio::test]
async fn stale_unregister_and_dispatch_do_not_touch_replacement() {
    let hub = RecordingBridgeHub::default();
    let user = Uuid::new_v4();
    let integration = Uuid::new_v4();
    let old = identity(user, integration, Uuid::new_v4());
    let new = identity(user, integration, Uuid::new_v4());
    let old_caps = RecordingCapabilities {
        passthrough: true,
        ogg_transcode: false,
    };
    let new_caps = RecordingCapabilities {
        passthrough: false,
        ogg_transcode: true,
    };
    let (old_outbound_tx, mut old_outbound_rx) = mpsc::channel(2);
    let (old_signal_tx, mut old_signal_rx) = mpsc::channel(1);
    hub.register(
        old,
        principal(old),
        old_caps,
        old_outbound_tx,
        old_signal_tx,
    );
    let (new_outbound_tx, _new_outbound_rx) = mpsc::channel(2);
    let (new_signal_tx, _new_signal_rx) = mpsc::channel(1);
    hub.register(
        new,
        principal(new),
        new_caps,
        new_outbound_tx,
        new_signal_tx,
    );

    assert_eq!(old_signal_rx.try_recv(), Ok(()));
    assert!(matches!(
        old_outbound_rx.try_recv(),
        Err(mpsc::error::TryRecvError::Disconnected)
    ));
    assert_eq!(hub.active_capabilities(user), Some(new_caps));
    assert!(!hub.unregister(old));
    assert!(hub.is_online(user));
    assert_eq!(
        hub.dispatch(
            old,
            BridgeRecordingEvent::Error {
                recording_id: Uuid::new_v4(),
                code: "disk_full".to_owned(),
            }
        ),
        DispatchOutcome::StaleConnection
    );
    assert!(hub.unregister(new));
    assert!(!hub.is_online(user));
}

#[tokio::test]
async fn ready_timeout_emits_bounded_discard_without_a_connection_loop() {
    let hub = RecordingBridgeHub::with_timeouts(RecordingBridgeTimeouts {
        ready: Duration::from_millis(20),
        commit: Duration::from_millis(20),
        settings_read: Duration::from_millis(10),
        outbound_send: Duration::from_millis(20),
    });
    let user = Uuid::new_v4();
    let id = identity(user, Uuid::new_v4(), Uuid::new_v4());
    let caps = RecordingCapabilities {
        passthrough: true,
        ogg_transcode: true,
    };
    let mut outbound = register_fake(&hub, id, 8, caps).await;
    let recording_id = Uuid::new_v4();
    let mut recording = hub
        .start_recording(
            user,
            passthrough_spec(recording_id, "recordings/s/timeout.mp3"),
        )
        .unwrap();
    recording.send_chunk(b"x").unwrap();
    recording.finish(30_000, Some(1), Some([7; 32])).unwrap();
    assert_eq!(
        recording.wait_ready().await,
        Err(RecordingBridgeError::Timeout)
    );
    let mut texts = Vec::new();
    while let Ok(frame) = outbound.try_recv() {
        if let BridgeOutboundFrame::Text(text) = frame {
            texts.push(text);
        }
    }
    assert_eq!(texts.len(), 3, "start, finish and timeout discard");
    assert!(texts[0].contains("recording.start"));
    assert!(texts[1].contains("recording.finish"));
    let discard: serde_json::Value = serde_json::from_str(&texts[2]).unwrap();
    assert_eq!(discard["type"], "recording.discard");
    assert_eq!(discard["recording_id"], recording_id.to_string());
    assert_eq!(discard["reason"], "timeout");
}

fn transcode_spec(recording_id: Uuid, path: &str) -> RecordingStartSpec {
    RecordingStartSpec {
        recording_id,
        relative_path: path.to_owned(),
        storage_mode: StorageMode::OggTranscode,
        source_codec: SourceCodec::Vorbis,
        output_format: OutputFormat::Mp3,
        bitrate_bps: 192_000,
        started_at: OffsetDateTime::UNIX_EPOCH,
    }
}

#[tokio::test]
async fn finish_duration_and_size_bounds_accept_edges_and_reject_outside_values() {
    let hub = RecordingBridgeHub::default();
    let user = Uuid::new_v4();
    let id = identity(user, Uuid::new_v4(), Uuid::new_v4());
    let caps = RecordingCapabilities {
        passthrough: true,
        ogg_transcode: true,
    };
    let mut outbound = register_fake(&hub, id, 16, caps).await;

    let recording_id = Uuid::new_v4();
    let mut recording = hub
        .start_recording(
            user,
            passthrough_spec(recording_id, "recordings/s/bounds.mp3"),
        )
        .unwrap();
    for result in [
        recording.finish(19_999, Some(1), Some([1; 32])),
        recording.finish(MAX_RECORDING_DURATION_MS + 1, Some(1), Some([1; 32])),
        recording.finish(0, Some(1), Some([1; 32])),
        recording.finish(-1, Some(1), Some([1; 32])),
        recording.finish(30_000, Some(0), Some([1; 32])),
        recording.finish(30_000, Some(MAX_RECORDING_BYTE_SIZE + 1), Some([1; 32])),
        recording.finish(30_000, Some(-1), Some([1; 32])),
        recording.finish(30_000, Some(1), None),
    ] {
        assert_eq!(result, Err(RecordingBridgeError::InvalidRequest));
    }
    // Empty chunks are rejected before finish and leave the slot streaming.
    assert_eq!(
        recording.send_chunk(&[]),
        Err(RecordingBridgeError::InvalidChunk)
    );
    recording
        .finish(20_000, Some(MAX_RECORDING_BYTE_SIZE), Some([2; 32]))
        .unwrap();
    let mut frames = 0;
    while let Ok(frame) = outbound.try_recv() {
        if let BridgeOutboundFrame::Text(text) = frame {
            if text.contains("recording.finish") {
                let finish: serde_json::Value = serde_json::from_str(&text).unwrap();
                assert_eq!(finish["source_duration_ms"], 20_000);
                assert_eq!(finish["expected_byte_size"], MAX_RECORDING_BYTE_SIZE);
                assert_eq!(
                    finish["expected_sha256"],
                    super::super::protocol::hex_sha256(&[2; 32])
                );
            }
            frames += 1;
        }
    }
    assert_eq!(frames, 2, "start + finish");

    let transcode_id = Uuid::new_v4();
    let mut transcode = hub
        .start_recording(
            user,
            transcode_spec(transcode_id, "recordings/s/transcode-bounds.mp3"),
        )
        .unwrap();
    transcode
        .finish(MAX_RECORDING_DURATION_MS, None, None)
        .unwrap();
    transcode.discard("user_cancelled").unwrap();
}

#[tokio::test]
async fn start_for_identity_rejects_mismatched_generation_without_queueing() {
    let hub = RecordingBridgeHub::default();
    let user = Uuid::new_v4();
    let integration = Uuid::new_v4();
    let old = identity(user, integration, Uuid::new_v4());
    let new = identity(user, integration, Uuid::new_v4());
    let caps = RecordingCapabilities {
        passthrough: true,
        ogg_transcode: false,
    };
    let _old_outbound = register_fake(&hub, old, 4, caps).await;
    let mut new_outbound = register_fake(&hub, new, 4, caps).await;

    assert_eq!(
        hub.start_recording_for_identity(
            Some(old),
            user,
            passthrough_spec(Uuid::new_v4(), "recordings/s/stale-gen.mp3"),
        )
        .unwrap_err(),
        RecordingBridgeError::BridgeOffline
    );
    assert!(
        new_outbound.try_recv().is_err(),
        "a start validated for the old generation must not reach the replacement"
    );

    let id = Uuid::new_v4();
    let recording = hub
        .start_recording_for_identity(
            Some(new),
            user,
            passthrough_spec(id, "recordings/s/current-gen.mp3"),
        )
        .unwrap();
    assert_eq!(recording.recording_id(), id);
    let BridgeOutboundFrame::Text(start) = new_outbound.try_recv().unwrap() else {
        panic!("expected recording.start frame");
    };
    assert!(start.contains("recording.start"));
    assert!(start.contains(&id.to_string()));
}
