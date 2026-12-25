//! Recording setting PUT bridge push and next-welcome tests over a real WebSocket.

use std::sync::Arc;

use axum::http::StatusCode;
use rockserver::{ha_bridge::BridgeStore, http::RecordingBridgeHub, recording::RecordingStore};
use serde_json::json;

use super::{
    common::*,
    fake::{FakeBridgeStore, resolver},
    ws::{WsClient, heartbeat_barrier, hello_v2, snapshot_and_ack, spawn_server},
};

const PATH: &str = "/api/v1/browser/home-assistant/recording";

#[tokio::test]
async fn put_pushes_settings_to_the_owners_bridge_and_saves_without_one() {
    let store = seeded_store().await;
    let bridge = Arc::new(FakeBridgeStore::new());
    bridge.add_owner(
        OWNER_A,
        HA_TOKEN_A,
        &["sensor.room_temperature"],
        "weather.home",
        true,
    );
    bridge.add_owner(
        OWNER_B,
        HA_TOKEN_B,
        &["sensor.room_temperature"],
        "weather.home",
        true,
    );
    let hub = RecordingBridgeHub::default();
    let store_dyn: Arc<dyn RecordingStore> = store.clone();
    let bridge_dyn: Arc<dyn BridgeStore> = bridge;
    let router = build_router(Some(store_dyn), Some(bridge_dyn), hub.clone(), resolver());
    let server = spawn_server(router.clone()).await;

    let (mut client_a, _) = WsClient::connect(server.address, HA_TOKEN_A).await;
    let welcome = hello_v2(&mut client_a, &["passthrough", "ogg_transcode"]).await;
    assert_eq!(welcome["recording_enabled"], false);
    wait_online(&hub, OWNER_A).await;

    let response = send(
        &router,
        SignedRequest::put(PATH, r#"{"enabled":true}"#).build(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(response.headers().get("cache-control").unwrap(), "no-store");
    assert_eq!(response.headers().get("x-request-id").unwrap(), REQUEST_ID);
    assert!(body_bytes(response).await.is_empty());
    assert_eq!(
        client_a.read_json().await,
        json!({"type": "recording.settings", "enabled": true})
    );
    assert!(store.record_tracks_enabled(OWNER_A).await.unwrap());

    let response = send(
        &router,
        SignedRequest::put(PATH, r#"{"enabled":false}"#).build(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        client_a.read_json().await,
        json!({"type": "recording.settings", "enabled": false})
    );
    assert!(!store.record_tracks_enabled(OWNER_A).await.unwrap());

    let (mut client_b, _) = WsClient::connect(server.address, HA_TOKEN_B).await;
    let welcome_b = hello_v2(&mut client_b, &["passthrough"]).await;
    assert_eq!(welcome_b["recording_enabled"], false);
    wait_online(&hub, OWNER_B).await;

    // Another owner's setting change must not push a frame to owner B's bridge.
    let response = send(
        &router,
        SignedRequest::put(PATH, r#"{"enabled":true}"#).build(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        client_a.read_json().await,
        json!({"type": "recording.settings", "enabled": true})
    );
    snapshot_and_ack(&mut client_b).await;
    heartbeat_barrier(&mut client_b).await;
    assert!(
        !store.record_tracks_enabled(OWNER_B).await.unwrap(),
        "owner A enabling must not change owner B"
    );

    client_a.close().await;
    drop(client_a);
    wait_offline(&hub, OWNER_A).await;

    let response = send(
        &router,
        SignedRequest::put(PATH, r#"{"enabled":false}"#).build(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert!(!store.record_tracks_enabled(OWNER_A).await.unwrap());

    let response = send(
        &router,
        SignedRequest::put(PATH, r#"{"enabled":true}"#).build(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert!(store.record_tracks_enabled(OWNER_A).await.unwrap());

    let (mut reconnected, _) = WsClient::connect(server.address, HA_TOKEN_A).await;
    let welcome = hello_v2(&mut reconnected, &["passthrough"]).await;
    assert_eq!(
        welcome["recording_enabled"], true,
        "the persisted setting applies on the next welcome"
    );
    drop(client_b);
}
