//! The per-connection in-flight budget and the off-loop execution of commands.

use std::time::Duration;

use serde_json::json;

use super::support::*;
use super::ws::*;

#[tokio::test]
async fn in_flight_budget_rejects_the_fifth_command_and_recovers() {
    let _gate = transport_gate().await;
    let (address, task, _store) = start_app(Some(Duration::from_millis(600))).await;
    let mut stream = register(address, voice_manifest()).await;

    let mut ids = Vec::new();
    for _ in 0..5 {
        ids.push(
            send_voice_command(
                &mut stream,
                json!({"intent": "play_radio", "query": {"genres": ["rock"]}}),
            )
            .await,
        );
    }
    // Four commands run; the fifth is refused immediately while they are in flight.
    let refusal = read_until(&mut stream, "voice.command_error").await;
    assert_eq!(refusal["payload"]["code"], "too_many_in_flight");
    assert_eq!(ids[4].to_string(), refusal["payload"]["message_id"]);

    let mut answered = Vec::new();
    for _ in 0..4 {
        let result = read_until(&mut stream, "voice.command_result").await;
        answered.push(result["payload"]["message_id"].as_str().unwrap().to_owned());
    }
    for id in &ids[..4] {
        assert!(
            answered.contains(&id.to_string()),
            "every admitted command completes"
        );
    }

    // The budget is released as commands finish, so a later command is admitted again.
    let later = send_voice_command(
        &mut stream,
        json!({"intent": "play_radio", "query": {"genres": ["rock"]}}),
    )
    .await;
    let result = read_until(&mut stream, "voice.command_result").await;
    assert_eq!(result["payload"]["message_id"], later.to_string());
    task.abort();
}

#[tokio::test]
async fn slow_commands_do_not_delay_heartbeats() {
    let _gate = transport_gate().await;
    let (address, task, _store) = start_app(Some(Duration::from_millis(600))).await;
    let mut stream = register(address, voice_manifest()).await;

    send_voice_command(
        &mut stream,
        json!({"intent": "play_radio", "query": {"genres": ["rock"]}}),
    )
    .await;
    write_frame(
        &mut stream,
        1,
        envelope("device.heartbeat", json!({"sequence": 1})).as_bytes(),
    )
    .await;

    // The heartbeat is acknowledged while the command is still searching: the
    // very next frame must be the acknowledgement, not the command result.
    let first = read_json(&mut stream).await;
    assert_eq!(
        first["type"], "device.heartbeat_ack",
        "heartbeats must not wait for voice command completion, got {first}"
    );
    let result = read_until(&mut stream, "voice.command_result").await;
    assert_eq!(result["payload"]["status"], "succeeded");
    task.abort();
}
