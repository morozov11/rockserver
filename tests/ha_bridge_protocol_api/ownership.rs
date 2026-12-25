//! Owner-scoped registry, capabilities, pushes and recordings isolation test.

use rockserver::{
    http::RecordingCapabilities,
    recording::{OutputFormat, SourceCodec},
};
use serde_json::json;
use uuid::Uuid;

use super::{
    common::{
        FakeBridgeStore, OTHER_OWNER, OTHER_TOKEN, OWNER, TOKEN, build_router, hello_v2,
        passthrough_start, started,
    },
    ws::{WsClient, spawn_server},
};

#[tokio::test]
async fn registry_login_capabilities_pushes_and_recordings_are_owner_scoped() {
    let bridge = FakeBridgeStore::new(OWNER, TOKEN, &["sensor.room_temperature"], "weather.home");
    bridge.add_owner(
        OTHER_OWNER,
        OTHER_TOKEN,
        &["sensor.room_temperature"],
        "weather.home",
    );
    let hub = rockserver::http::RecordingBridgeHub::default();
    let server = spawn_server(build_router(bridge, None, hub.clone())).await;

    let (mut other_client, _) = WsClient::connect(server.address, OTHER_TOKEN).await;
    hello_v2(&mut other_client, &["passthrough"]).await;
    assert!(hub.is_online(OTHER_OWNER));
    assert!(!hub.is_online(OWNER));
    assert_eq!(hub.active_capabilities(OWNER), None);
    assert_eq!(
        hub.active_capabilities(OTHER_OWNER),
        Some(RecordingCapabilities {
            passthrough: true,
            ogg_transcode: false,
        })
    );
    assert!(!hub.push_settings(OWNER, true));
    assert!(hub.push_settings(OTHER_OWNER, true));
    assert_eq!(
        other_client.read_json().await,
        json!({"type": "recording.settings", "enabled": true})
    );
    let spec = passthrough_start(
        Uuid::new_v4(),
        "recordings/station/other.mp3",
        SourceCodec::Mp3,
        OutputFormat::Mp3,
        128_000,
    );
    assert_eq!(
        hub.start_recording(OWNER, spec.clone())
            .err()
            .map(|error| error.reason()),
        Some("bridge_offline")
    );
    let id = spec.recording_id;
    let mut recording = started(hub.start_recording(OTHER_OWNER, spec));
    assert_eq!(recording.recording_id(), id);
    let start = other_client.read_json().await;
    assert_eq!(start["type"], "recording.start");
    recording.discard("user_cancelled").unwrap();
    let frame = other_client.read_json().await;
    assert_eq!(frame["type"], "recording.discard");
}
