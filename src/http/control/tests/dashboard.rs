//! Socket-level dashboard subscription tests over the authenticated control channel.

use std::{sync::Arc, time::Duration};

use serde_json::{Value, json};

use super::dashboard_support::{
    FakeBridgeStore, NATIVE_HOME_ID, NATIVE_PC_ID, NATIVE_WEATHER_ID, owner_read,
    start_dashboard_server,
};
use super::support::{
    envelope, read_frame, registered, test_principal, transport_gate, write_frame,
};

async fn read_json(stream: &mut tokio::net::TcpStream) -> Value {
    let (opcode, payload) = tokio::time::timeout(Duration::from_secs(3), read_frame(stream))
        .await
        .expect("a control frame must arrive");
    assert_eq!(opcode, 1);
    serde_json::from_slice(&payload).expect("server frame must be JSON")
}

async fn read_until(stream: &mut tokio::net::TcpStream, kind: &str) -> Value {
    for _ in 0..50 {
        let message = read_json(stream).await;
        if message["type"] == kind {
            return message;
        }
    }
    panic!("frame of kind {kind} never arrived");
}

async fn subscribe(stream: &mut tokio::net::TcpStream, payload: Value) {
    write_frame(
        stream,
        1,
        envelope("dashboard.subscribe", payload).as_bytes(),
    )
    .await;
}

#[tokio::test]
async fn subscription_pushes_only_changed_snapshots_and_sends_unchanged_acks() {
    let _gate = transport_gate().await;
    let principal = test_principal();
    let owner = principal.user_id;
    let bridge = Arc::new(FakeBridgeStore::with_owner(owner, owner_read(17.4)));
    let (address, task) = start_dashboard_server(
        principal,
        bridge.clone(),
        Duration::from_millis(40),
        Duration::from_secs(1),
    )
    .await;
    let (mut stream, _) = registered(address, "native").await;
    subscribe(&mut stream, json!({})).await;
    let snapshot = read_until(&mut stream, "dashboard.snapshot").await;
    assert_eq!(snapshot["payload"]["revision"], 1);
    assert_eq!(
        snapshot["payload"]["snapshot"]["pc"]["items"][0]["value"],
        17.4
    );
    let first_etag = snapshot["payload"]["etag"].as_str().unwrap().to_owned();
    assert!(first_etag.starts_with("\"sha256:"));
    let wire = snapshot.to_string();
    for secret in [NATIVE_PC_ID, NATIVE_HOME_ID, NATIVE_WEATHER_ID] {
        assert!(!wire.contains(secret), "frame must not leak {secret}");
    }

    // The next periodic resync sees identical content and only acknowledges unchanged.
    let unchanged = read_json(&mut stream).await;
    assert_eq!(unchanged["type"], "dashboard.unchanged");
    assert_eq!(unchanged["payload"]["revision"], 1);
    assert_eq!(unchanged["payload"]["etag"], first_etag);
    assert!(unchanged["payload"].get("snapshot").is_none());

    // A changed allowed section advances the revision and pushes exactly that snapshot.
    bridge.set_owner(owner, owner_read(42.0));
    let changed = loop {
        let message = read_json(&mut stream).await;
        if message["type"] == "dashboard.snapshot" {
            assert_ne!(
                message["payload"]["revision"], 1,
                "identical snapshots must never be resent as changed"
            );
            break message;
        }
        assert_eq!(message["type"], "dashboard.unchanged");
        assert_eq!(message["payload"]["revision"], 1);
    };
    assert_eq!(changed["payload"]["revision"], 2);
    assert_eq!(
        changed["payload"]["snapshot"]["pc"]["items"][0]["value"],
        42.0
    );
    assert_ne!(changed["payload"]["etag"], first_etag);
    drop(stream);
    task.abort();
}

#[tokio::test]
async fn subscribe_validates_payload_rate_and_skips_matching_etag() {
    let _gate = transport_gate().await;
    let principal = test_principal();
    let owner = principal.user_id;
    let bridge = Arc::new(FakeBridgeStore::with_owner(owner, owner_read(17.4)));
    let (address, task) = start_dashboard_server(
        principal,
        bridge,
        Duration::from_secs(60),
        Duration::from_secs(1),
    )
    .await;
    let (mut stream, _) = registered(address, "native").await;
    for bad in [
        json!({"if_none_match": 42}),
        json!({"if_none_match": "x".repeat(129)}),
        json!({"if_none_match": "has space"}),
        json!({"if_none_match": "\"ok\"", "unknown": true}),
    ] {
        subscribe(&mut stream, bad).await;
        let error = read_until(&mut stream, "protocol.error").await;
        assert_eq!(error["payload"]["error"]["code"], "invalid_payload");
    }

    subscribe(&mut stream, json!({})).await;
    let snapshot = read_until(&mut stream, "dashboard.snapshot").await;
    let etag = snapshot["payload"]["etag"].as_str().unwrap().to_owned();
    assert_eq!(snapshot["payload"]["revision"], 1);

    // A second immediate subscription is bounded even though a fresh connection may subscribe.
    subscribe(&mut stream, json!({})).await;
    let limited = read_until(&mut stream, "protocol.error").await;
    assert_eq!(limited["payload"]["error"]["code"], "rate_limited");
    drop(stream);

    let (mut second, _) = registered(address, "native").await;
    subscribe(&mut second, json!({"if_none_match": etag})).await;
    let unchanged = read_until(&mut second, "dashboard.unchanged").await;
    assert_eq!(unchanged["payload"]["revision"], 1);
    assert_eq!(unchanged["payload"]["etag"], etag);
    drop(second);
    task.abort();
}
