//! Socket-level control transport tests: authentication, lifecycle, and shutdown.

use std::{net::SocketAddr, time::Duration};

use serde_json::{Value, json};
use tokio::net::TcpListener;
use uuid::Uuid;

use super::support::*;
use super::*;

/// Verifies the server-side heartbeat acknowledgement for `sequence`.
async fn assert_heartbeat_acked(stream: &mut tokio::net::TcpStream, sequence: u64) {
    write_frame(
        stream,
        1,
        envelope("device.heartbeat", json!({"sequence": sequence})).as_bytes(),
    )
    .await;
    let (_, ack) = read_frame(stream).await;
    assert_eq!(
        serde_json::from_slice::<Value>(&ack).unwrap()["payload"]["sequence"],
        sequence
    );
}

/// Closes a fresh registered connection with a close frame and asserts its reason.
async fn assert_graceful_disconnect(
    address: SocketAddr,
    registry: &ConnectionRegistry,
    user_id: Uuid,
) {
    let (mut graceful, _) = registered(address, "native").await;
    write_frame(&mut graceful, 8, &[]).await;
    wait_until(|| registry.snapshot_for(user_id).is_empty()).await;
    assert_eq!(
        registry.events_for(user_id).last().unwrap().reason,
        Some(DisconnectReason::GracefulDisconnect)
    );
}

/// Leaves a fresh registered connection idle until the heartbeat TTL expires.
async fn assert_ttl_disconnect(address: SocketAddr, registry: &ConnectionRegistry, user_id: Uuid) {
    let (_ttl_stream, _) = registered(address, "native").await;
    wait_until(|| registry.snapshot_for(user_id).is_empty()).await;
    assert_eq!(
        registry.events_for(user_id).last().unwrap().reason,
        Some(DisconnectReason::HeartbeatExpired)
    );
}

#[tokio::test]
async fn authentication_happens_before_upgrade_and_registered_identity_is_server_derived() {
    let _gate = transport_gate().await;
    let (principal, registry, address, task) =
        start_control_server(Duration::from_secs(1), Default::default()).await;
    let (_, denied) = upgrade(address, "invalid").await;
    assert!(denied.starts_with("HTTP/1.1 401"));
    let (stream, response) = registered(address, "native").await;
    assert_eq!(
        response["payload"]["authenticated_user_id"],
        principal.user_id.to_string()
    );
    assert_eq!(
        response["payload"]["authenticated_device_id"],
        principal.device_id.to_string()
    );
    drop(stream);
    wait_until(|| registry.snapshot_for(principal.user_id).is_empty()).await;
    task.abort();

    let unavailable = unavailable_resolver();
    let (address, task) = server(app(
        unavailable,
        ConnectionRegistry::default(),
        Duration::from_secs(1),
        Default::default(),
    ))
    .await;
    let (_, unavailable) = upgrade(address, "native").await;
    assert!(unavailable.starts_with("HTTP/1.1 503"));
    task.abort();
}

#[tokio::test]
async fn heartbeat_reconnect_transport_loss_and_ttl_have_one_active_offline_transition() {
    let _gate = transport_gate().await;
    let (principal, registry, address, task) =
        start_control_server(Duration::from_millis(70), Default::default()).await;
    let (mut old, old_registered) = registered(address, "native").await;
    let old_id = old_registered["payload"]["connection_id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_heartbeat_acked(&mut old, 7).await;
    let (new, new_registered) = registered(address, "native").await;
    assert_ne!(
        old_id,
        new_registered["payload"]["connection_id"].as_str().unwrap()
    );
    drop(old);
    assert_eq!(registry.snapshot_for(principal.user_id).len(), 1);
    drop(new);
    wait_until(|| registry.snapshot_for(principal.user_id).is_empty()).await;
    assert_eq!(
        registry
            .events_for(principal.user_id)
            .iter()
            .filter(|event| !event.online)
            .count(),
        1
    );
    assert_graceful_disconnect(address, &registry, principal.user_id).await;
    assert_ttl_disconnect(address, &registry, principal.user_id).await;
    task.abort();
}

#[tokio::test]
async fn forward_full_state_revision_on_reconnect_keeps_the_player_online() {
    let _gate = transport_gate().await;
    let hub = StateHub::default();
    let (principal, registry, address, task) =
        start_control_server(Duration::from_secs(5), hub.clone()).await;
    let (mut first, _) = registered_player(address, "native", 1).await;
    write_frame(
        &mut first,
        1,
        envelope("device.heartbeat", json!({"sequence":1})).as_bytes(),
    )
    .await;
    let (_, ack) = read_frame(&mut first).await;
    assert_eq!(
        serde_json::from_slice::<Value>(&ack).unwrap()["type"],
        "device.heartbeat_ack"
    );
    drop(first);
    wait_until(|| registry.snapshot_for(principal.user_id).is_empty()).await;
    let (mut second, second_registered) = registered_player(address, "native", 19).await;
    assert_eq!(
        hub.device_state(principal.user_id, DeviceId(principal.device_id))
            .expect("forward snapshot overwrites the projection")
            .state_revision,
        19
    );
    write_frame(
        &mut second,
        1,
        envelope("device.heartbeat", json!({"sequence":0})).as_bytes(),
    )
    .await;
    let (opcode, ack) = read_frame(&mut second).await;
    assert_eq!(opcode, 1);
    assert_eq!(
        serde_json::from_slice::<Value>(&ack).unwrap()["type"],
        "device.heartbeat_ack"
    );
    assert_eq!(
        registry.snapshot_for(principal.user_id).len(),
        1,
        "the forward-revision connection stays the single active generation"
    );
    let _ = second_registered;
    drop(second);
    task.abort();
}

#[tokio::test]
async fn wrong_first_frame_binary_and_registration_timeout_close_without_presence() {
    let _gate = transport_gate().await;
    let (principal, registry, address, task) =
        start_control_server(Duration::from_secs(1), Default::default()).await;
    let (mut wrong, _) = upgrade(address, "native").await;
    write_frame(
        &mut wrong,
        1,
        envelope("device.register", json!({})).as_bytes(),
    )
    .await;
    assert_eq!(read_frame(&mut wrong).await.0, 1);
    let (mut binary, _) = upgrade(address, "native").await;
    write_frame(&mut binary, 2, b"binary").await;
    assert_eq!(read_frame(&mut binary).await.0, 1);
    let (mut oversized, _) = upgrade(address, "native").await;
    write_frame(&mut oversized, 1, &vec![b'x'; MAX_FRAME_BYTES + 1]).await;
    let (_, error) = read_frame(&mut oversized).await;
    assert_eq!(
        serde_json::from_slice::<Value>(&error).unwrap()["payload"]["error"]["code"],
        "frame_too_large"
    );
    let (mut identity, _) = upgrade(address, "native").await;
    write_frame(
        &mut identity,
        1,
        envelope("protocol.hello", json!({"supported_protocol_versions":[1]})).as_bytes(),
    )
    .await;
    let _ = read_frame(&mut identity).await;
    write_frame(
        &mut identity,
        1,
        envelope(
            "device.register",
            json!({"device_type":"rockcast","app_version":"test","manifest":{},"device_id":Uuid::new_v4()}),
        )
        .as_bytes(),
    )
    .await;
    assert_eq!(read_frame(&mut identity).await.0, 1);
    let (_timeout, _) = upgrade(address, "native").await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(registry.snapshot_for(principal.user_id).is_empty());
    task.abort();
}

#[tokio::test]
async fn server_shutdown_closes_registered_connections_and_cleans_presence() {
    let _gate = transport_gate().await;
    let principal = test_principal();
    let registry = ConnectionRegistry::default();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(crate::serve(
        listener,
        app(
            resolver("native", principal),
            registry.clone(),
            Duration::from_secs(1),
            Default::default(),
        ),
        async move {
            let _ = shutdown_rx.await;
        },
    ));
    let (mut stream, _) = registered(address, "native").await;
    shutdown_tx.send(()).unwrap();
    assert_eq!(read_frame(&mut stream).await.0, 8);
    wait_until(|| registry.snapshot_for(principal.user_id).is_empty()).await;
    tokio::time::timeout(Duration::from_secs(1), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}
