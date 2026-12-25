//! Active epoch/permission verification before starting a recording.

use std::sync::Arc;
use std::time::Duration;

use rockserver::{
    http::{RecordingBridgeError, RecordingBridgeHub, RecordingBridgeTimeouts},
    recording::{OutputFormat, SourceCodec},
};
use serde_json::json;
use uuid::Uuid;

use super::{
    common::{
        FakeBridgeStore, HeartbeatFault, OWNER, TOKEN, build_router, hello_v2, passthrough_start,
        recording_store, set_enabled,
    },
    ws::{Frame, WsClient, spawn_server},
};

fn spec(id: Uuid) -> rockserver::http::RecordingStartSpec {
    passthrough_start(
        id,
        &format!("recordings/s/verified-{id}.mp3"),
        SourceCodec::Mp3,
        OutputFormat::Mp3,
        128_000,
    )
}

async fn setup() -> (
    Arc<FakeBridgeStore>,
    Arc<rockserver::recording::InMemoryRecordingStore>,
    RecordingBridgeHub,
    super::ws::TestServer,
    WsClient,
) {
    let bridge = FakeBridgeStore::new(OWNER, TOKEN, &["sensor.room_temperature"], "weather.home");
    let store = recording_store(OWNER);
    set_enabled(&store, OWNER, true).await;
    let hub = RecordingBridgeHub::default();
    let server = spawn_server(build_router(
        bridge.clone(),
        Some(store.clone()),
        hub.clone(),
    ))
    .await;
    let (mut client, _) = WsClient::connect(server.address, TOKEN).await;
    hello_v2(&mut client, &["passthrough", "ogg_transcode"]).await;
    (bridge, store, hub, server, client)
}

#[tokio::test]
async fn verified_start_checks_epoch_and_disabled_recording() {
    let (bridge, store, hub, _server, mut client) = setup().await;
    let id = Uuid::new_v4();
    let recording = hub
        .start_recording_verified(bridge.as_ref(), store.as_ref(), OWNER, spec(id))
        .await
        .unwrap();
    let start = client.read_json().await;
    assert_eq!(start["type"], "recording.start");
    assert_eq!(start["recording_id"], id.to_string());
    drop(recording);
    let discard = client.read_json().await;
    assert_eq!(discard["type"], "recording.discard");

    // Disabled setting does not disconnect the online bridge but refuses new recordings.
    set_enabled(&store, OWNER, false).await;
    assert_eq!(
        hub.start_recording_verified(bridge.as_ref(), store.as_ref(), OWNER, spec(Uuid::new_v4()))
            .await
            .unwrap_err(),
        RecordingBridgeError::RecordingDisabled
    );
    assert!(hub.is_online(OWNER));
    assert!(hub.push_settings(OWNER, true));
    let next = client.read_json().await;
    assert_eq!(
        next["type"], "recording.settings",
        "disabled verified start must not queue recording.start"
    );

    // Stale epoch (for example out-of-process CLI rotation) is rejected and removes the bridge.
    set_enabled(&store, OWNER, true).await;
    bridge.rotate_epoch(OWNER);
    assert_eq!(
        hub.start_recording_verified(bridge.as_ref(), store.as_ref(), OWNER, spec(Uuid::new_v4()))
            .await
            .unwrap_err(),
        RecordingBridgeError::BridgeOffline
    );
    assert!(!hub.is_online(OWNER));
    assert!(matches!(client.read_frame().await, Frame::Close { .. }));
}

#[tokio::test]
async fn verified_start_rejects_revoked_integration_before_sending_start() {
    let (bridge, store, hub, _server, mut client) = setup().await;
    bridge.revoke_owner(OWNER);
    store.revoke_integration(OWNER);
    assert_eq!(
        hub.start_recording_verified(bridge.as_ref(), store.as_ref(), OWNER, spec(Uuid::new_v4()))
            .await
            .unwrap_err(),
        RecordingBridgeError::BridgeOffline
    );
    assert!(!hub.is_online(OWNER));
    assert!(matches!(client.read_frame().await, Frame::Close { .. }));
}

#[tokio::test]
async fn verified_start_requires_online_bridge() {
    let bridge = FakeBridgeStore::new(OWNER, TOKEN, &["sensor.room_temperature"], "weather.home");
    let store = recording_store(OWNER);
    set_enabled(&store, OWNER, true).await;
    let hub = RecordingBridgeHub::default();
    assert_eq!(
        hub.start_recording_verified(bridge.as_ref(), store.as_ref(), OWNER, spec(Uuid::new_v4()))
            .await
            .unwrap_err(),
        RecordingBridgeError::BridgeOffline
    );
}

#[tokio::test]
async fn verified_start_keeps_live_bridge_on_heartbeat_error_and_timeout() {
    for fault in [HeartbeatFault::Error, HeartbeatFault::Hang] {
        let bridge =
            FakeBridgeStore::new(OWNER, TOKEN, &["sensor.room_temperature"], "weather.home");
        let store = recording_store(OWNER);
        set_enabled(&store, OWNER, true).await;
        let hub = RecordingBridgeHub::with_timeouts(RecordingBridgeTimeouts {
            settings_read: Duration::from_millis(50),
            ..RecordingBridgeTimeouts::default()
        });
        let server = spawn_server(build_router(
            bridge.clone(),
            Some(store.clone()),
            hub.clone(),
        ))
        .await;
        let (mut client, _) = WsClient::connect(server.address, TOKEN).await;
        hello_v2(&mut client, &["passthrough"]).await;

        bridge.set_heartbeat_fault(fault);
        assert_eq!(
            hub.start_recording_verified(
                bridge.as_ref(),
                store.as_ref(),
                OWNER,
                spec(Uuid::new_v4())
            )
            .await
            .unwrap_err(),
            RecordingBridgeError::BridgeOffline,
            "fault {fault:?}"
        );
        assert!(
            hub.is_online(OWNER),
            "transient heartbeat result must keep the live registration"
        );
        assert!(hub.push_settings(OWNER, true));
        let alive = client.read_json().await;
        assert_eq!(
            alive,
            json!({"type": "recording.settings", "enabled": true}),
            "socket stays open after transient heartbeat failure {fault:?}"
        );

        bridge.set_heartbeat_fault(HeartbeatFault::None);
        let recording = hub
            .start_recording_verified(bridge.as_ref(), store.as_ref(), OWNER, spec(Uuid::new_v4()))
            .await
            .unwrap();
        let start = client.read_json().await;
        assert_eq!(start["type"], "recording.start");
        drop(recording);
    }
}
