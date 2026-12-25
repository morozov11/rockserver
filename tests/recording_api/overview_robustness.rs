//! Home Assistant overview storage-failure and revoked-integration robustness tests.

use std::{sync::Arc, time::Duration};

use axum::{
    Router,
    http::{StatusCode, header},
};
use rockserver::{
    ha_bridge::BridgeStore,
    http::{RecordingBridgeHub, RecordingBridgeTimeouts, RecordingCapabilities},
    recording::RecordingStore,
};

use super::{
    common::*,
    fake::{
        FailingRecordingStore, FakeBridgeStore, HangingRecordingStore, active_bridge, resolver,
    },
    gate::GatedRecordingStore,
    ws::{WsClient, hello_v2, snapshot_and_ack, spawn_server},
};

fn overview_router(
    store: Option<Arc<dyn RecordingStore>>,
    bridge: Option<Arc<dyn BridgeStore>>,
    hub: RecordingBridgeHub,
) -> Router {
    build_router(store, bridge, hub, resolver())
}

#[tokio::test]
async fn overview_handles_missing_failing_and_hanging_recording_stores() {
    let bridge: Arc<dyn BridgeStore> = active_bridge();
    let no_store = overview_router(None, Some(bridge.clone()), RecordingBridgeHub::default());
    let body = get_overview(&no_store).await;
    assert_eq!(body["connected"], true);
    assert_eq!(
        body["recording"],
        serde_json::json!({
            "enabled": false,
            "bridge_online": false,
            "capabilities": [],
            "ready": false,
            "reason": "store_unavailable"
        })
    );

    let failing_store: Arc<dyn RecordingStore> = Arc::new(FailingRecordingStore);
    let failing = overview_router(
        Some(failing_store),
        Some(bridge.clone()),
        RecordingBridgeHub::default(),
    );
    let body = get_overview(&failing).await;
    assert_eq!(body["connected"], true);
    assert_eq!(body["recording"]["enabled"], false);
    assert_eq!(body["recording"]["reason"], "store_unavailable");

    let short_hub = RecordingBridgeHub::with_timeouts(RecordingBridgeTimeouts {
        settings_read: Duration::from_millis(40),
        ..RecordingBridgeTimeouts::default()
    });
    let hanging_store: Arc<dyn RecordingStore> = Arc::new(HangingRecordingStore);
    let hanging = overview_router(Some(hanging_store), Some(bridge), short_hub);
    let response = tokio::time::timeout(Duration::from_secs(2), async {
        send(
            &hanging,
            browser_get(
                "/api/v1/browser/home-assistant",
                Some(COOKIE_A),
                Some(PROXY_TOKEN),
            ),
        )
        .await
    })
    .await
    .expect("overview read must stay bounded by the settings timeout");
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["recording"]["enabled"], false);
    assert_eq!(body["recording"]["reason"], "store_unavailable");
}

#[tokio::test]
async fn overview_keeps_existing_codes_and_handles_revoked_integration() {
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
    let bridge_dyn: Arc<dyn BridgeStore> = bridge.clone();
    let router = overview_router(Some(store_dyn), Some(bridge_dyn), hub.clone());
    let server = spawn_server(router.clone()).await;

    let (mut client, _) = WsClient::connect(server.address, HA_TOKEN_A).await;
    hello_v2(&mut client, &["passthrough"]).await;
    wait_capabilities(
        &hub,
        OWNER_A,
        RecordingCapabilities {
            passthrough: true,
            ogg_transcode: false,
        },
    )
    .await;

    // CLI-style revocation can leave the in-process socket online until its next
    // heartbeat; the overview must still report the integration as disconnected.
    bridge.revoke_owner(OWNER_A);
    store.revoke_integration(OWNER_A);
    let body = get_overview(&router).await;
    assert_eq!(body["connected"], false);
    assert_eq!(body["online"], false);
    assert_eq!(body["allowed_sensors"], serde_json::json!([]));
    assert_eq!(body["weather_entity"], serde_json::Value::Null);
    assert_eq!(
        body["recording"],
        serde_json::json!({
            "enabled": false,
            "bridge_online": true,
            "capabilities": ["passthrough"],
            "ready": false,
            "reason": "integration_not_connected"
        })
    );

    // Existing authentication and storage-unavailable codes are unchanged.
    let response = send(
        &router,
        browser_get("/api/v1/browser/home-assistant", Some(COOKIE_A), None),
    )
    .await;
    expect_error(response, StatusCode::FORBIDDEN, "untrusted_request").await;

    let response = send(
        &router,
        browser_get("/api/v1/browser/home-assistant", None, Some(PROXY_TOKEN)),
    )
    .await;
    expect_error(
        response,
        StatusCode::UNAUTHORIZED,
        "authentication_required",
    )
    .await;

    let response = send(
        &router,
        browser_get(
            "/api/v1/browser/home-assistant",
            Some("unknown-cookie"),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    expect_error(
        response,
        StatusCode::UNAUTHORIZED,
        "authentication_required",
    )
    .await;

    let no_bridge_store = overview_router(
        Some(store.clone() as Arc<dyn RecordingStore>),
        None,
        RecordingBridgeHub::default(),
    );
    let response = send(
        &no_bridge_store,
        browser_get(
            "/api/v1/browser/home-assistant",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    assert_eq!(
        response.headers().get(header::CACHE_CONTROL),
        None,
        "error responses keep the existing contract"
    );
    expect_error(
        response,
        StatusCode::SERVICE_UNAVAILABLE,
        "integration_unavailable",
    )
    .await;

    let fresh_bridge = active_bridge();
    fresh_bridge.set_fail_read(true);
    let failing_bridge = overview_router(
        Some(store as Arc<dyn RecordingStore>),
        Some(fresh_bridge as Arc<dyn BridgeStore>),
        RecordingBridgeHub::default(),
    );
    let response = send(
        &failing_bridge,
        browser_get(
            "/api/v1/browser/home-assistant",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    expect_error(
        response,
        StatusCode::SERVICE_UNAVAILABLE,
        "integration_unavailable",
    )
    .await;
}

#[tokio::test]
async fn overview_recording_status_uses_one_snapshot_after_the_bounded_store_read() {
    // Bridge disconnects while the recording store read is in flight: the post-read
    // snapshot must report bridge_offline with empty capabilities and ready=false.
    let (started_tx, mut started_rx) = tokio::sync::mpsc::unbounded_channel();
    let release = Arc::new(tokio::sync::Notify::new());
    let store = Arc::new(GatedRecordingStore::new(
        true,
        3,
        started_tx,
        release.clone(),
    ));
    let hub = RecordingBridgeHub::default();
    let bridge_dyn: Arc<dyn BridgeStore> = active_bridge();
    let store_dyn: Arc<dyn RecordingStore> = store;
    let router = overview_router(Some(store_dyn), Some(bridge_dyn), hub.clone());
    let server = spawn_server(router.clone()).await;
    let (mut client, _) = WsClient::connect(server.address, HA_TOKEN_A).await;
    hello_v2(&mut client, &["passthrough"]).await;
    snapshot_and_ack(&mut client).await;
    wait_capabilities(
        &hub,
        OWNER_A,
        RecordingCapabilities {
            passthrough: true,
            ogg_transcode: false,
        },
    )
    .await;

    let request_router = router.clone();
    let pending = tokio::spawn(async move {
        send(
            &request_router,
            browser_get(
                "/api/v1/browser/home-assistant",
                Some(COOKIE_A),
                Some(PROXY_TOKEN),
            ),
        )
        .await
    });
    started_rx.recv().await.expect("store read must start");
    client.close().await;
    drop(client);
    wait_offline(&hub, OWNER_A).await;
    release.notify_one();
    let response = pending.await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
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

    // Bridge connects while the store read is in flight: the snapshot reflects the online
    // bridge and its capabilities while enabled/disabled comes from the completed read.
    let (started_tx, mut started_rx) = tokio::sync::mpsc::unbounded_channel();
    let release = Arc::new(tokio::sync::Notify::new());
    let store = Arc::new(GatedRecordingStore::new(
        false,
        1,
        started_tx,
        release.clone(),
    ));
    let hub = RecordingBridgeHub::default();
    let bridge_dyn: Arc<dyn BridgeStore> = active_bridge();
    let store_dyn: Arc<dyn RecordingStore> = store;
    let router = overview_router(Some(store_dyn), Some(bridge_dyn), hub.clone());
    let server = spawn_server(router.clone()).await;

    let request_router = router.clone();
    let pending = tokio::spawn(async move {
        send(
            &request_router,
            browser_get(
                "/api/v1/browser/home-assistant",
                Some(COOKIE_A),
                Some(PROXY_TOKEN),
            ),
        )
        .await
    });
    started_rx.recv().await.expect("store read must start");
    let (mut connected, _) = WsClient::connect(server.address, HA_TOKEN_A).await;
    hello_v2(&mut connected, &["passthrough"]).await;
    wait_capabilities(
        &hub,
        OWNER_A,
        RecordingCapabilities {
            passthrough: true,
            ogg_transcode: false,
        },
    )
    .await;
    release.notify_one();
    let response = pending.await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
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
}
