//! Protocol-origin validation tests for controller-supplied play_stream bodies.

use std::sync::Arc;

use uuid::Uuid;

use super::support::*;
use crate::{
    device_control::{
        CATALOG_STATION_SOURCE, CommandBody, DIRECT_STATION_SOURCE, DeviceControlStore,
        StationPresentation, StreamSource,
    },
    device_control_command::CommandRouter,
    device_control_presence::{ConnectionRegistry, OutboundFrame},
};

/// Asserts a router-only catalog stream is rejected before delivery or receipt.
#[allow(clippy::too_many_arguments)]
async fn assert_catalog_stream_rejected(
    router: &CommandRouter,
    registry: &ConnectionRegistry,
    store: &Arc<dyn DeviceControlStore>,
    owner: Uuid,
    controller: Uuid,
    controller_connection: Uuid,
    controller_messages: &mut tokio::sync::mpsc::Receiver<OutboundFrame>,
    target_messages: &mut tokio::sync::mpsc::Receiver<OutboundFrame>,
    target: Uuid,
) {
    let mut spoofed = command(target);
    spoofed.body = CommandBody::PlayStream {
        source: StreamSource::RockserverCatalog,
        station_id: Some("calm-jazz".into()),
        station: Some(StationPresentation {
            name: "Spoofed".into(),
            icon_url: None,
        }),
        stream_uri: "https://streams.example.com/spoofed.mp3".into(),
    };
    assert_eq!(
        submit_new(
            router,
            registry,
            store,
            owner,
            controller,
            controller_connection,
            spoofed,
        )
        .await
        .unwrap_err()
        .code,
        "invalid_payload"
    );
    assert!(controller_messages.try_recv().is_err());
    assert!(target_messages.try_recv().is_err());
}

/// Asserts a forbidden direct destination is rejected without creating a lifecycle.
async fn assert_forbidden_direct_stream_rejected(
    router: &CommandRouter,
    registry: &ConnectionRegistry,
    store: &Arc<dyn DeviceControlStore>,
    owner: Uuid,
    controller: Uuid,
    controller_connection: Uuid,
    target: Uuid,
) {
    let mut forbidden = command(target);
    forbidden.body = CommandBody::PlayStream {
        source: StreamSource::DirectStream,
        station_id: None,
        station: None,
        stream_uri: "https://10.0.0.5/private.mp3".into(),
    };
    assert_eq!(
        submit_new(
            router,
            registry,
            store,
            owner,
            controller,
            controller_connection,
            forbidden,
        )
        .await
        .unwrap_err()
        .code,
        "invalid_payload"
    );
}

/// Submits a valid direct stream and verifies it is dispatched unchanged to the target.
#[allow(clippy::too_many_arguments)]
async fn assert_direct_stream_dispatched(
    router: &CommandRouter,
    registry: &ConnectionRegistry,
    store: &Arc<dyn DeviceControlStore>,
    owner: Uuid,
    controller: Uuid,
    controller_connection: Uuid,
    controller_messages: &mut tokio::sync::mpsc::Receiver<OutboundFrame>,
    target_messages: &mut tokio::sync::mpsc::Receiver<OutboundFrame>,
    target: Uuid,
) {
    let mut direct = command(target);
    direct.body = CommandBody::PlayStream {
        source: StreamSource::DirectStream,
        station_id: None,
        station: None,
        stream_uri: "https://streams.example.com/direct.mp3".into(),
    };
    submit_new(
        router,
        registry,
        store,
        owner,
        controller,
        controller_connection,
        direct.clone(),
    )
    .await
    .unwrap();
    assert!(
        controller_frame(controller_messages)
            .await
            .contains("command")
    );
    let delivered = target_messages
        .recv()
        .await
        .expect("direct stream is dispatched");
    assert_eq!(
        delivered.payload["command_id"],
        serde_json::to_value(direct.command_id).unwrap()
    );
    assert_eq!(delivered.payload["body"]["source"], DIRECT_STATION_SOURCE);
    assert!(delivered.payload["body"].get("station_id").is_none());
}

#[tokio::test]
async fn controller_supplied_play_stream_variants_are_gated() {
    let registry = ConnectionRegistry::default();
    let router = station_router();
    let store: Arc<dyn DeviceControlStore> = Arc::new(MemoryStore::default());
    let owner = Uuid::new_v4();
    let (
        controller,
        controller_connection,
        mut controller_messages,
        _connection,
        mut target_messages,
        target,
    ) = registered_pair(
        &registry,
        owner,
        vec![CATALOG_STATION_SOURCE.into(), DIRECT_STATION_SOURCE.into()],
    )
    .await;
    store_target_manifest(&store, &registry, owner, target).await;

    // The server-resolved variant is router-only: a controller sending it is rejected outright.
    assert_catalog_stream_rejected(
        &router,
        &registry,
        &store,
        owner,
        controller,
        controller_connection,
        &mut controller_messages,
        &mut target_messages,
        target,
    )
    .await;
    // A forbidden direct destination is rejected before any lifecycle exists.
    assert_forbidden_direct_stream_rejected(
        &router,
        &registry,
        &store,
        owner,
        controller,
        controller_connection,
        target,
    )
    .await;
    // A well-formed direct stream is dispatched unchanged to the advertising target.
    assert_direct_stream_dispatched(
        &router,
        &registry,
        &store,
        owner,
        controller,
        controller_connection,
        &mut controller_messages,
        &mut target_messages,
        target,
    )
    .await;
}
