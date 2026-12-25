//! Shared deterministic fixtures for HA bridge protocol v1/v2 integration tests.

use std::sync::Arc;

use rockserver::{
    http::{
        BridgeRecording, RecordingBridgeHub, RecordingBridgeTimeouts, RecordingStartSpec,
        RouterBuilder,
    },
    recording::{
        InMemoryRecordingStore, OutputFormat, RecordingStore as RecordingStoreTrait, SourceCodec,
        StorageMode,
    },
};
use serde_json::{Value, json};
use time::{Duration as TimeDuration, OffsetDateTime};
use uuid::Uuid;

use super::ws::{TestServer, WsClient, spawn_server};

pub use super::fake::{FakeBridgeStore, HeartbeatFault};

/// Primary owner account identifier used across protocol fixtures.
pub const OWNER: Uuid = Uuid::from_u128(0xAA00_0000_0000_0000_0000_0000_0000_0001);
/// A second owner used to verify owner-scoped registry lookups.
pub const OTHER_OWNER: Uuid = Uuid::from_u128(0xAA00_0000_0000_0000_0000_0000_0000_0002);
/// Valid long-form `ha1.` credential accepted by the ingress length filter.
pub const TOKEN: &str = "ha1.0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
/// Second owner's credential.
pub const OTHER_TOKEN: &str =
    "ha1.fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

/// Builds the application router with explicit bridge/recording fakes and hub.
pub fn build_router(
    bridge: Arc<FakeBridgeStore>,
    recording_store: Option<Arc<dyn RecordingStoreTrait>>,
    hub: RecordingBridgeHub,
) -> axum::Router {
    let mut builder = RouterBuilder::default()
        .with_ha_bridge(bridge)
        .with_recording_bridge(hub);
    if let Some(store) = recording_store {
        builder = builder.with_recording_store(store);
    }
    builder.build()
}

/// Creates an active owner account and provisioned integration in the in-memory store.
pub fn recording_store(owner: Uuid) -> Arc<InMemoryRecordingStore> {
    let store = Arc::new(InMemoryRecordingStore::new());
    store.create_user(owner);
    store.provision_integration(owner);
    store
}

/// Enables or disables track recording in the in-memory store.
pub async fn set_enabled(store: &InMemoryRecordingStore, owner: Uuid, enabled: bool) {
    assert!(
        store
            .set_record_tracks_enabled(owner, enabled)
            .await
            .unwrap()
    );
}

/// Short hub timeouts so timeout/backpressure tests stay fast and deterministic.
pub fn fast_hub() -> RecordingBridgeHub {
    RecordingBridgeHub::with_timeouts(RecordingBridgeTimeouts {
        ready: std::time::Duration::from_millis(120),
        commit: std::time::Duration::from_millis(120),
        settings_read: std::time::Duration::from_millis(60),
        outbound_send: std::time::Duration::from_millis(120),
    })
}

/// Sends a v2 sensor snapshot at revision 1 and asserts its acknowledgement.
pub async fn snapshot_and_ack(client: &mut WsClient) -> Value {
    client
        .send_json(&json!({
            "type": "integration.snapshot",
            "revision": 1,
            "sensors": [],
        }))
        .await;
    let ack = client.read_json().await;
    assert_eq!(ack, json!({"type": "integration.ack", "revision": 1}));
    ack
}

/// Sends a heartbeat barrier and returns the heartbeat reply after all prior frames are handled.
pub async fn heartbeat_barrier(client: &mut WsClient) -> Value {
    client
        .send_json(&json!({"type": "integration.heartbeat"}))
        .await;
    let reply = client.read_json().await;
    assert_eq!(reply["type"], "integration.heartbeat");
    reply
}

/// Sends a v1 hello and asserts the legacy welcome shape, returning the welcome frame.
pub async fn hello_v1(client: &mut WsClient) -> Value {
    client
        .send_json(&json!({"type": "integration.hello", "protocol_version": 1}))
        .await;
    let welcome = client.read_json().await;
    assert_eq!(welcome["type"], "integration.welcome");
    assert_eq!(welcome["protocol_version"], 1);
    assert!(welcome.get("capabilities").is_none());
    assert!(welcome.get("recording_enabled").is_none());
    welcome
}

/// Sends a v2 hello with `capabilities` and asserts the v2 welcome shape.
pub async fn hello_v2(client: &mut WsClient, capabilities: &[&str]) -> Value {
    client
        .send_json(&json!({
            "type": "integration.hello",
            "protocol_version": 2,
            "recording_capabilities": capabilities,
        }))
        .await;
    let welcome = client.read_json().await;
    assert_eq!(welcome["type"], "integration.welcome");
    assert_eq!(welcome["protocol_version"], 2);
    assert_eq!(welcome["capabilities"], json!(["recordings"]));
    assert!(welcome["recording_enabled"].is_boolean());
    welcome
}

/// Builds a deterministic passthrough recording start spec.
pub fn passthrough_start(
    recording_id: Uuid,
    path: &str,
    codec: SourceCodec,
    format: OutputFormat,
    bitrate_bps: i32,
) -> RecordingStartSpec {
    RecordingStartSpec {
        recording_id,
        relative_path: path.to_owned(),
        storage_mode: StorageMode::Passthrough,
        source_codec: codec,
        output_format: format,
        bitrate_bps,
        started_at: OffsetDateTime::UNIX_EPOCH + TimeDuration::seconds(1_700_000_000),
    }
}

/// Builds a deterministic Ogg transcode recording start spec.
pub fn transcode_start(recording_id: Uuid, path: &str, codec: SourceCodec) -> RecordingStartSpec {
    RecordingStartSpec {
        recording_id,
        relative_path: path.to_owned(),
        storage_mode: StorageMode::OggTranscode,
        source_codec: codec,
        output_format: OutputFormat::Mp3,
        bitrate_bps: 192_000,
        started_at: OffsetDateTime::UNIX_EPOCH + TimeDuration::seconds(1_700_000_000),
    }
}

/// Returns a deterministic non-zero SHA-256 digest filled with `byte`.
pub fn sha(byte: u8) -> [u8; 32] {
    [byte; 32]
}

/// Formats a digest as lowercase hex matching the wire format.
pub fn sha_hex(bytes: &[u8; 32]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Unwraps a started recording or panics with its bounded reason.
pub fn started(
    result: Result<BridgeRecording, rockserver::http::RecordingBridgeError>,
) -> BridgeRecording {
    result.unwrap_or_else(|error| panic!("start_recording failed: {}", error.reason()))
}

/// Connects a v2 bridge to a router backed by the supplied hub.
pub async fn connect_with_hub(
    hub: RecordingBridgeHub,
    capabilities: &[&str],
) -> (TestServer, WsClient) {
    let bridge = FakeBridgeStore::new(OWNER, TOKEN, &["sensor.room_temperature"], "weather.home");
    let store = recording_store(OWNER);
    set_enabled(&store, OWNER, true).await;
    let server = spawn_server(build_router(bridge, Some(store), hub)).await;
    let (mut client, _) = WsClient::connect(server.address, TOKEN).await;
    let welcome = hello_v2(&mut client, capabilities).await;
    assert_eq!(welcome["recording_enabled"], true);
    (server, client)
}

/// Starts a server with enabled recording, connects a v2 bridge and reads its welcome.
pub async fn connect_capable(capabilities: &[&str]) -> (TestServer, WsClient, RecordingBridgeHub) {
    let hub = RecordingBridgeHub::default();
    let (server, client) = connect_with_hub(hub.clone(), capabilities).await;
    (server, client, hub)
}

/// Reads one server `recording.discard` frame and asserts its id and bounded reason.
pub async fn assert_discard(client: &mut WsClient, recording_id: Uuid, reason: &str) {
    let frame = client.read_json().await;
    assert_eq!(frame["type"], "recording.discard", "frame: {frame}");
    assert_eq!(frame["recording_id"], recording_id.to_string());
    assert_eq!(frame["reason"], reason);
}

/// Decoded server-to-bridge binary recording chunk frame.
#[derive(Debug)]
pub struct ChunkFrame {
    pub version: u8,
    pub recording_id: Uuid,
    pub seq: u32,
    pub payload: Vec<u8>,
}

/// Decodes `[version u8][recording_id 16 bytes][seq u32 BE][payload]`.
pub fn decode_chunk_frame(frame: &[u8]) -> ChunkFrame {
    assert!(
        frame.len() > 21,
        "chunk frame must carry a header and payload"
    );
    let version = frame[0];
    let recording_id = Uuid::from_slice(&frame[1..17]).expect("16-byte recording UUID");
    let seq = u32::from_be_bytes([frame[17], frame[18], frame[19], frame[20]]);
    ChunkFrame {
        version,
        recording_id,
        seq,
        payload: frame[21..].to_vec(),
    }
}

/// Drives `recording.commit` on the hub and acknowledges `recording.committed` as the bridge.
pub async fn commit_and_ack(
    client: &mut WsClient,
    recording: &mut BridgeRecording,
) -> Result<(), rockserver::http::RecordingBridgeError> {
    let id = recording.recording_id();
    let commit = recording.commit();
    let bridge = async {
        let frame = client.read_json().await;
        assert_eq!(frame["type"], "recording.commit");
        assert_eq!(frame["recording_id"], id.to_string());
        client
            .send_json(&json!({"type": "recording.committed", "recording_id": id.to_string()}))
            .await;
    };
    let (result, ()) = tokio::join!(commit, bridge);
    result
}

/// Valid sensor reading JSON matching the allowlisted `sensor.room_temperature` fixture.
pub fn sensor_payload() -> Value {
    json!({
        "entity_id": "sensor.room_temperature",
        "display_name": "Room temperature",
        "value": 21.5,
        "unit": "°C",
        "device_class": "temperature",
        "quality": "ok",
        "observed_at": "2026-11-12T12:00:00Z",
    })
}

/// Valid weather reading JSON matching the configured `weather.home` fixture.
pub fn weather_payload() -> Value {
    json!({
        "entity_id": "weather.home",
        "condition": "cloudy",
        "temperature": 8.0,
        "temperature_unit": "°C",
        "humidity": 80.0,
        "wind_speed": 4.0,
        "wind_speed_unit": "km/h",
        "precipitation_unit": "mm",
        "quality": "ok",
        "observed_at": "2026-11-12T12:00:00Z",
        "forecast_observed_at": "2026-11-12T12:00:00Z",
        "forecast": [],
    })
}
