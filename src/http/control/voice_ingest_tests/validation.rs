//! Rejections of client-claimed commands before anything is executed.

use serde_json::json;

use super::support::*;
use super::ws::*;

#[tokio::test]
async fn client_claimed_volume_command_without_delta_is_rejected() {
    let _gate = transport_gate().await;
    let (address, task, store) = start_app(None).await;
    let mut stream = register(address, voice_manifest()).await;

    let message_id = send_voice_command(&mut stream, json!({"intent": "volume_change"})).await;
    let error = read_until(&mut stream, "voice.command_error").await;

    assert_eq!(error["payload"]["message_id"], message_id.to_string());
    assert_eq!(error["payload"]["code"], "invalid_payload");
    assert!(store.commands.lock().unwrap().is_empty());
    task.abort();
}

#[tokio::test]
async fn client_claimed_payloads_are_validated_as_untrusted_data() {
    let _gate = transport_gate().await;
    let (address, task, store) = start_app(None).await;
    let mut stream = register(address, voice_manifest()).await;

    for (command, expected) in [
        // Unknown intent: well-formed but unsupported.
        (json!({"intent": "unknown"}), "unsupported_intent"),
        // A field outside the structured-command contract.
        (
            json!({"intent": "stop", "device_id": "40000000-0000-4000-8000-000000000001"}),
            "invalid_payload",
        ),
        // An out-of-range volume level.
        (
            json!({"intent": "set_volume", "volume_level": 101}),
            "invalid_payload",
        ),
        // A search with no criterion at all.
        (
            json!({"intent": "play_radio", "query": {}}),
            "invalid_payload",
        ),
    ] {
        let message_id = send_voice_command(&mut stream, command).await;
        let error = read_until(&mut stream, "voice.command_error").await;
        assert_eq!(error["payload"]["message_id"], message_id.to_string());
        assert_eq!(error["payload"]["code"], expected);
    }
    assert!(
        store.commands.lock().unwrap().is_empty(),
        "rejected commands must never reach the command router"
    );
    task.abort();
}

#[tokio::test]
async fn client_claimed_commands_require_the_voice_surface() {
    let _gate = transport_gate().await;
    let (address, task, store) = start_app(None).await;
    let mut stream = register(address, plain_manifest()).await;

    let message_id = send_voice_command(&mut stream, json!({"intent": "stop"})).await;
    let error = read_until(&mut stream, "voice.command_error").await;

    assert_eq!(error["payload"]["message_id"], message_id.to_string());
    assert_eq!(error["payload"]["code"], "capability_not_supported");
    assert!(
        store.commands.lock().unwrap().is_empty(),
        "a rejected command must never reach the command router"
    );
    task.abort();
}
