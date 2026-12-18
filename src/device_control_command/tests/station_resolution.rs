//! Server-side station resolution, failure and replay tests for the command router.

use std::{collections::HashMap, sync::Arc};

use uuid::Uuid;

use super::support::*;
use crate::{
    device_control::{CommandBody, DeviceControlStore},
    device_control_command::CommandRouter,
    device_control_presence::ConnectionRegistry,
};

/// Submits one invalid station and checks the deterministic terminal failure plus replay.
#[allow(clippy::too_many_arguments)]
async fn assert_invalid_station_replays_without_dispatch(
    router: &CommandRouter,
    registry: &ConnectionRegistry,
    store: &Arc<dyn DeviceControlStore>,
    owner: Uuid,
    controller: Uuid,
    controller_connection: Uuid,
    controller_messages: &mut tokio::sync::mpsc::Receiver<
        crate::device_control_presence::OutboundFrame,
    >,
    target_messages: &mut tokio::sync::mpsc::Receiver<
        crate::device_control_presence::OutboundFrame,
    >,
    station_id: &str,
    sent: crate::device_control::DeviceCommand,
) {
    let received = controller_frame(controller_messages).await;
    assert!(received.contains("command"), "receipt precedes the failure");
    let result = controller_frame(controller_messages).await;
    assert!(result.contains("\"failed\""), "{station_id} must fail");
    assert!(
        result.contains("invalid_payload"),
        "{station_id} is deterministic"
    );
    assert!(
        !result.contains("stream_uri") && !result.contains("never-echo-this"),
        "terminal results never carry a stream URI"
    );
    assert!(
        target_messages.try_recv().is_err(),
        "an unresolvable station is never dispatched"
    );

    // The same controller request replays the stored failure without re-resolution.
    router
        .submit(
            registry,
            Some(store),
            owner,
            controller,
            controller_connection,
            Uuid::new_v4().to_string(),
            sent,
        )
        .await
        .unwrap();
    let replay = controller_frame(controller_messages).await;
    assert!(
        replay.contains("\"duplicate\":true"),
        "{station_id} replays"
    );
    assert!(
        controller_frame(controller_messages)
            .await
            .contains("invalid_payload")
    );
    assert!(
        target_messages.try_recv().is_err(),
        "replays never re-dispatch"
    );
}

#[tokio::test]
async fn deterministic_resolution_failures_terminate_without_dispatch_or_uri_leak() {
    let registry = ConnectionRegistry::default();
    let router = CommandRouter::default().with_station_catalog(FakeCatalog::with_stations(&[
        ("station-empty-001", "Empty", ""),
        ("station-broken-002", "Broken", "not a valid url"),
        (
            "station-private-003",
            "Private",
            "https://192.0.2.10/never-echo-this.mp3",
        ),
        (
            "station-loopback-004",
            "Loopback",
            "http://127.0.0.1:8000/live",
        ),
    ]));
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
        vec![crate::device_control::CATALOG_STATION_SOURCE.into()],
    )
    .await;
    store_target_manifest(&store, &registry, owner, target).await;

    for station_id in [
        "station-unknown-000",
        "station-empty-001",
        "station-broken-002",
        "station-private-003",
        "station-loopback-004",
    ] {
        let mut sent = command(target);
        sent.body = CommandBody::PlayStation {
            station_id: station_id.into(),
        };
        submit_new(
            &router,
            &registry,
            &store,
            owner,
            controller,
            controller_connection,
            sent.clone(),
        )
        .await
        .unwrap();
        assert_invalid_station_replays_without_dispatch(
            &router,
            &registry,
            &store,
            owner,
            controller,
            controller_connection,
            &mut controller_messages,
            &mut target_messages,
            station_id,
            sent,
        )
        .await;
    }
}
#[tokio::test]
async fn transient_catalog_failure_completes_with_retryable_terminal_result() {
    let registry = ConnectionRegistry::default();
    let router = CommandRouter::default().with_station_catalog(Arc::new(FakeCatalog {
        stations: HashMap::new(),
        unavailable: true,
    }));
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
        vec![crate::device_control::CATALOG_STATION_SOURCE.into()],
    )
    .await;
    store_target_manifest(&store, &registry, owner, target).await;
    let request_id = "rs-5-terminal-request".to_owned();
    let sent = command(target);
    router
        .submit(
            &registry,
            Some(&store),
            owner,
            controller,
            controller_connection,
            request_id.clone(),
            sent.clone(),
        )
        .await
        .unwrap();
    assert!(
        controller_frame(&mut controller_messages)
            .await
            .contains("command")
    );
    let result = controller_frame(&mut controller_messages).await;
    assert!(result.contains("persistence_unavailable"));
    let result: serde_json::Value = serde_json::from_str(&result).unwrap();
    assert_eq!(
        result["command_id"],
        serde_json::to_value(sent.command_id).unwrap()
    );
    assert_eq!(result["error"]["request_id"], request_id);
    assert_eq!(result["error"]["details"], serde_json::json!({}));
    assert!(target_messages.try_recv().is_err(), "nothing is dispatched");
}
#[tokio::test]
async fn play_station_requires_catalog_wiring_and_a_catalog_source_target() {
    let registry = ConnectionRegistry::default();
    let router = station_router();
    let store: Arc<dyn DeviceControlStore> = Arc::new(MemoryStore::default());
    let owner = Uuid::new_v4();
    let (controller, controller_connection, _messages, _connection, _target_messages, direct_only) =
        registered_pair(
            &registry,
            owner,
            vec![crate::device_control::DIRECT_STATION_SOURCE.into()],
        )
        .await;
    let (_controller, _connection, _messages, _connection2, _target_messages, catalog_target) =
        registered_pair(
            &registry,
            owner,
            vec![crate::device_control::CATALOG_STATION_SOURCE.into()],
        )
        .await;
    store_target_manifest(&store, &registry, owner, direct_only).await;
    // A direct-stream-only player cannot receive catalog-resolved playback.
    assert_eq!(
        router
            .submit(
                &registry,
                Some(&store),
                owner,
                controller,
                controller_connection,
                Uuid::new_v4().to_string(),
                command(direct_only),
            )
            .await
            .unwrap_err()
            .code,
        "capability_not_supported"
    );
    // A router without the catalog boundary stays retryable without creating lifecycle.
    assert_eq!(
        CommandRouter::default()
            .submit(
                &registry,
                Some(&store),
                owner,
                controller,
                controller_connection,
                Uuid::new_v4().to_string(),
                command(catalog_target),
            )
            .await
            .unwrap_err()
            .code,
        "persistence_unavailable"
    );
}
