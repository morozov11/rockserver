//! Delivery, acknowledgement, result, and replay behavior of the command router.

use std::sync::Arc;

use time::OffsetDateTime;
use tokio::sync::mpsc;
use uuid::Uuid;

use super::support::*;
use crate::{
    device_control::{
        CATALOG_STATION_SOURCE, CommandAccepted, CommandId, CommandResult, CommandStatus,
        DeviceCapability, DeviceControlScope, DeviceControlStore, DeviceRole,
    },
    device_control_command::{CommandRouter, timestamp},
    device_control_presence::{ConnectionRegistry, DisconnectReason, OutboundFrame},
};

/// Asserts the target received the server-resolved catalog stream for the original command ID.
fn assert_resolved_delivery(delivered: &OutboundFrame, command_id: CommandId) {
    assert_eq!(delivered.kind, "device.command");
    assert_eq!(
        delivered.payload["command_id"],
        serde_json::to_value(command_id).unwrap()
    );
    assert_eq!(delivered.payload["body"]["name"], "station.play_stream");
    assert_eq!(delivered.payload["body"]["source"], CATALOG_STATION_SOURCE);
    assert_eq!(delivered.payload["body"]["station_id"], "calm-jazz");
    assert_eq!(
        delivered.payload["body"]["station"],
        serde_json::json!({"name":"Calm Jazz","icon_url":null})
    );
    assert_eq!(
        delivered.payload["body"]["stream_uri"],
        "https://streams.example.com/calm-jazz.mp3"
    );
}

/// Acknowledges and completes the command, then verifies that a second result is rejected.
#[allow(clippy::too_many_arguments)]
async fn acknowledge_and_complete(
    router: &CommandRouter,
    registry: &ConnectionRegistry,
    store: &Arc<dyn DeviceControlStore>,
    owner: Uuid,
    target: Uuid,
    target_connection: Uuid,
    controller_messages: &mut mpsc::Receiver<OutboundFrame>,
    command_id: CommandId,
) {
    router
        .accepted(
            registry,
            owner,
            target,
            target_connection,
            CommandAccepted {
                command_id,
                accepted_at: timestamp(OffsetDateTime::now_utc()),
            },
        )
        .unwrap();
    assert_eq!(
        controller_messages.recv().await.unwrap().kind,
        "command.accepted"
    );
    let result = CommandResult {
        command_id,
        status: CommandStatus::Succeeded,
        completed_at: timestamp(OffsetDateTime::now_utc()),
        error: None,
    };
    router
        .result(
            registry,
            Some(store),
            owner,
            target,
            target_connection,
            result.clone(),
        )
        .await
        .unwrap();
    assert_eq!(
        controller_messages.recv().await.unwrap().kind,
        "command.result"
    );
    router
        .result(
            registry,
            Some(store),
            owner,
            target,
            target_connection,
            result,
        )
        .await
        .unwrap_err();
}

#[tokio::test]
async fn command_is_delivered_once_and_only_terminal_target_result_completes_it() {
    let registry = ConnectionRegistry::default();
    let router = station_router();
    let store: Arc<dyn DeviceControlStore> = Arc::new(MemoryStore::default());
    let owner = Uuid::new_v4();
    let controller = Uuid::new_v4();
    let target = Uuid::new_v4();
    let (controller_connection, mut controller_messages) = register(
        &registry,
        owner,
        controller,
        manifest(vec![DeviceRole::Controller], Vec::new()),
        vec![DeviceControlScope::MediaControl],
    );
    let (target_connection, mut target_messages) = register(
        &registry,
        owner,
        target,
        manifest(
            vec![DeviceRole::Player],
            vec![DeviceCapability::Station {
                sources: vec![crate::device_control::CATALOG_STATION_SOURCE.into()],
            }],
        ),
        Vec::new(),
    );
    store_target_manifest(&store, &registry, owner, target).await;
    let command = command(target);
    submit_new(
        &router,
        &registry,
        &store,
        owner,
        controller,
        controller_connection,
        command.clone(),
    )
    .await
    .unwrap();
    assert_eq!(
        controller_messages.recv().await.unwrap().kind,
        "command.received"
    );
    // The target — never the controller — receives the server-resolved play_stream body
    // under the original command_id, with the resolved station echoed.
    let delivered = target_messages.recv().await.unwrap();
    assert_resolved_delivery(&delivered, command.command_id);
    acknowledge_and_complete(
        &router,
        &registry,
        &store,
        owner,
        target,
        target_connection,
        &mut controller_messages,
        command.command_id,
    )
    .await;
    router
        .submit(
            &registry,
            Some(&store),
            owner,
            controller,
            controller_connection,
            Uuid::new_v4().to_string(),
            command,
        )
        .await
        .unwrap();
    assert_eq!(
        controller_messages.recv().await.unwrap().kind,
        "command.received"
    );
    assert_eq!(
        controller_messages.recv().await.unwrap().kind,
        "command.result"
    );
    assert!(target_messages.try_recv().is_err());
}

#[tokio::test]
async fn spoofed_or_offline_targets_are_never_delivered() {
    let registry = ConnectionRegistry::default();
    let router = station_router();
    let store: Arc<dyn DeviceControlStore> = Arc::new(MemoryStore::default());
    let owner = Uuid::new_v4();
    let controller = Uuid::new_v4();
    let target = Uuid::new_v4();
    let (controller_connection, mut controller_messages) = register(
        &registry,
        owner,
        controller,
        manifest(vec![DeviceRole::Controller], Vec::new()),
        vec![DeviceControlScope::MediaControl],
    );
    let (target_connection, mut target_messages) = register(
        &registry,
        owner,
        target,
        manifest(
            vec![DeviceRole::Player],
            vec![DeviceCapability::Station {
                sources: vec![crate::device_control::CATALOG_STATION_SOURCE.into()],
            }],
        ),
        Vec::new(),
    );
    store_target_manifest(&store, &registry, owner, target).await;
    let sent = command(target);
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
    let _ = controller_messages.recv().await;
    let _ = target_messages.recv().await;
    assert_eq!(
        router
            .accepted(
                &registry,
                owner,
                Uuid::new_v4(),
                target_connection,
                CommandAccepted {
                    command_id: sent.command_id,
                    accepted_at: timestamp(OffsetDateTime::now_utc())
                }
            )
            .unwrap_err()
            .code,
        "forbidden"
    );
    registry.disconnect(
        target,
        target_connection,
        DisconnectReason::TransportLost,
        std::time::Instant::now(),
    );
    router
        .disconnected(&registry, Some(&store), owner, target, target_connection)
        .await;
    assert_eq!(
        submit_new(
            &router,
            &registry,
            &store,
            owner,
            controller,
            controller_connection,
            command(target),
        )
        .await
        .unwrap_err()
        .code,
        "target_offline"
    );
}
