//! Home Assistant overview `recording` status and capability tests.

use std::sync::Arc;

use axum::Router;
use rockserver::{
    ha_bridge::BridgeStore,
    http::{RecordingBridgeHub, RecordingCapabilities},
    recording::RecordingStore,
};

use super::{
    common::*,
    fake::{FakeBridgeStore, active_bridge, resolver},
    ws::{WsClient, hello_v2, spawn_server},
};

fn overview_router(
    store: Option<Arc<dyn RecordingStore>>,
    bridge: Option<Arc<dyn BridgeStore>>,
    hub: RecordingBridgeHub,
) -> Router {
    build_router(store, bridge, hub, resolver())
}

#[tokio::test]
async fn overview_preserves_existing_fields_and_reports_offline_disabled_status() {
    let store = seeded_store().await;
    let bridge = active_bridge();
    let store_dyn: Arc<dyn RecordingStore> = store;
    let bridge_dyn: Arc<dyn BridgeStore> = bridge;
    let router = overview_router(
        Some(store_dyn),
        Some(bridge_dyn),
        RecordingBridgeHub::default(),
    );

    let body = get_overview(&router).await;
    assert_eq!(body["connected"], true);
    assert_eq!(body["online"], true);
    assert_eq!(
        body["allowed_sensors"],
        serde_json::json!(["sensor.room_temperature"])
    );
    assert_eq!(body["weather_entity"], "weather.home");
    assert_eq!(body["sensors"], serde_json::json!([]));
    assert_eq!(body["weather"], serde_json::Value::Null);
    assert_eq!(
        body["recording"],
        serde_json::json!({
            "enabled": false,
            "bridge_online": false,
            "capabilities": [],
            "ready": false,
            "reason": "disabled"
        })
    );
    assert_eq!(body.as_object().unwrap().len(), 7);
    assert_eq!(body["recording"].as_object().unwrap().len(), 5);
    let serialized = body.to_string();
    for forbidden in forbidden_fragments()
        .into_iter()
        .chain(["native_id".to_owned(), "HA_TOKEN".to_owned()])
    {
        assert!(
            !serialized.contains(&forbidden),
            "overview leaked `{forbidden}`: {serialized}"
        );
    }
}

#[tokio::test]
async fn overview_reports_enabled_bridge_capabilities_and_readiness() {
    let store = seeded_store().await;
    assert!(
        store
            .set_record_tracks_enabled(OWNER_A, true)
            .await
            .unwrap()
    );
    let bridge: Arc<FakeBridgeStore> = active_bridge();
    let hub = RecordingBridgeHub::default();
    let store_dyn: Arc<dyn RecordingStore> = store.clone();
    let bridge_dyn: Arc<dyn BridgeStore> = bridge;
    let router = overview_router(Some(store_dyn), Some(bridge_dyn), hub.clone());
    let server = spawn_server(router.clone()).await;

    let body = get_overview(&router).await;
    assert_eq!(
        body["recording"],
        serde_json::json!({
            "enabled": true,
            "bridge_online": false,
            "capabilities": [],
            "ready": false,
            "reason": "bridge_offline"
        })
    );

    let (mut first, _) = WsClient::connect(server.address, HA_TOKEN_A).await;
    let welcome = hello_v2(&mut first, &["passthrough"]).await;
    assert_eq!(welcome["recording_enabled"], true);
    let passthrough = RecordingCapabilities {
        passthrough: true,
        ogg_transcode: false,
    };
    wait_capabilities(&hub, OWNER_A, passthrough).await;
    let body = get_overview(&router).await;
    assert_eq!(
        body["recording"],
        serde_json::json!({
            "enabled": true,
            "bridge_online": true,
            "capabilities": ["passthrough"],
            "ready": true,
            "reason": null
        })
    );

    assert!(
        store
            .set_record_tracks_enabled(OWNER_A, false)
            .await
            .unwrap()
    );
    let body = get_overview(&router).await;
    assert_eq!(
        body["recording"],
        serde_json::json!({
            "enabled": false,
            "bridge_online": true,
            "capabilities": ["passthrough"],
            "ready": false,
            "reason": "disabled"
        })
    );
    assert!(
        store
            .set_record_tracks_enabled(OWNER_A, true)
            .await
            .unwrap()
    );

    let (mut both, _) = WsClient::connect(server.address, HA_TOKEN_A).await;
    hello_v2(&mut both, &["passthrough", "ogg_transcode"]).await;
    drop(first);
    wait_capabilities(
        &hub,
        OWNER_A,
        RecordingCapabilities {
            passthrough: true,
            ogg_transcode: true,
        },
    )
    .await;
    let body = get_overview(&router).await;
    assert_eq!(
        body["recording"]["capabilities"],
        serde_json::json!(["passthrough", "ogg_transcode"])
    );
    assert_eq!(body["recording"]["ready"], true);
    assert_eq!(body["recording"]["reason"], serde_json::Value::Null);

    let (mut ogg_only, _) = WsClient::connect(server.address, HA_TOKEN_A).await;
    hello_v2(&mut ogg_only, &["ogg_transcode"]).await;
    drop(both);
    wait_capabilities(
        &hub,
        OWNER_A,
        RecordingCapabilities {
            passthrough: false,
            ogg_transcode: true,
        },
    )
    .await;
    let body = get_overview(&router).await;
    assert_eq!(
        body["recording"],
        serde_json::json!({
            "enabled": true,
            "bridge_online": true,
            "capabilities": ["ogg_transcode"],
            "ready": false,
            "reason": "capability_missing"
        })
    );

    let (mut empty, _) = WsClient::connect(server.address, HA_TOKEN_A).await;
    hello_v2(&mut empty, &[]).await;
    drop(ogg_only);
    wait_capabilities(&hub, OWNER_A, RecordingCapabilities::default()).await;
    let body = get_overview(&router).await;
    assert_eq!(
        body["recording"],
        serde_json::json!({
            "enabled": true,
            "bridge_online": true,
            "capabilities": [],
            "ready": false,
            "reason": "capability_missing"
        })
    );

    drop(empty);
    wait_offline(&hub, OWNER_A).await;
    let body = get_overview(&router).await;
    assert_eq!(
        body["recording"],
        serde_json::json!({
            "enabled": true,
            "bridge_online": false,
            "capabilities": [],
            "ready": false,
            "reason": "bridge_offline"
        })
    );
}
