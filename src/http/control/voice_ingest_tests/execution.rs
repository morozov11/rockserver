//! Executed client-claimed commands: a station search and a control intent.

use std::{sync::Arc, time::Duration};

use serde_json::json;
use uuid::Uuid;

use super::support::*;
use super::ws::*;
use crate::{
    device_control::{
        CommandResult, CommandStatus, DeviceCommand, DeviceControlScope, DeviceControlStore,
        DeviceManifest, Timestamp,
    },
    device_control_auth::DeviceControlPrincipal,
    device_control_command::CommandRouter,
    device_control_presence::{ConnectionRegistration, ConnectionRegistry},
    http::endpoints::{
        RouterBuilder,
        voice::{DeviceVoiceOutcome, execute_client_claimed_command},
    },
    search::{InMemoryStationRepository, SearchService},
    voice::{Intent, VoiceCommand},
};

#[tokio::test]
async fn client_claimed_play_radio_returns_the_ranked_station_list() {
    let _gate = transport_gate().await;
    let (address, task, store) = start_app(None).await;
    let mut stream = register(address, voice_manifest()).await;

    let message_id = send_voice_command(
        &mut stream,
        json!({"intent": "play_radio", "query": {"genres": ["rock"]}}),
    )
    .await;
    let result = read_until(&mut stream, "voice.command_result").await;

    assert_eq!(result["payload"]["message_id"], message_id.to_string());
    assert_eq!(result["payload"]["intent"], "play_radio");
    assert_eq!(result["payload"]["status"], "succeeded");
    assert!(!result["payload"]["stations"].as_array().unwrap().is_empty());
    assert!(result["payload"]["selected_station"].is_object());
    assert!(
        store.commands.lock().unwrap().is_empty(),
        "a station search never dispatches a device command"
    );
    task.abort();
}

#[tokio::test]
async fn control_intent_executes_through_the_command_router() {
    // A controller-role device needs a real account store for the directory
    // snapshot sent after registration, so the control path is exercised through
    // the shared executor with a pre-registered connection instead of a socket.
    let owner_id = Uuid::new_v4();
    let device_id = Uuid::new_v4();
    let connection_id = Uuid::new_v4();
    let registry = ConnectionRegistry::default();
    let (replacement, _) = registry.replacement_channel();
    let (outbound, mut outbound_messages) = registry.outbound_channel();
    let manifest: DeviceManifest = serde_json::from_value(json!({
        "manifest_revision": 1,
        "roles": ["controller", "player", "voice_endpoint"],
        "capabilities": {"revision": 1, "items": [
            {"name": "media.playback", "version": 1, "actions": ["play", "stop", "next", "previous"]},
            {"name": "voice.input", "version": 1, "formats": ["pcm16_mono_16000"]}
        ]},
        "entities": [],
        "surfaces": [{"surface_id": "voice.main", "kind": "voice", "display_name": "Voice", "views": []}]
    }))
    .unwrap();
    registry.register(
        ConnectionRegistration {
            user_id: owner_id,
            device_id,
            connection_id,
            replacement,
            outbound,
            manifest: manifest.clone(),
            scopes: vec![DeviceControlScope::MediaControl],
        },
        std::time::Instant::now(),
    );
    let search = SearchService::new(Arc::new(
        InMemoryStationRepository::with_builtin_catalog().unwrap(),
    ));
    let commands = CommandRouter::default().with_station_catalog(Arc::new(search.clone()));
    let store = Arc::new(IngestMemoryStore::default()) as Arc<dyn DeviceControlStore>;
    let state = RouterBuilder::default()
        .with_search_service(search)
        .with_control_registry(registry.clone())
        .with_control_commands(commands.clone())
        .with_control_store(Arc::clone(&store))
        .build_state();
    let principal = DeviceControlPrincipal {
        user_id: owner_id,
        device_id,
    };

    let responder_registry = registry.clone();
    let responder = tokio::spawn(async move {
        loop {
            let frame = outbound_messages.recv().await.expect("outbound channel");
            if frame.kind != "device.command" {
                continue;
            }
            let command: DeviceCommand = serde_json::from_value(frame.payload).unwrap();
            commands
                .result(
                    &responder_registry,
                    Some(&store),
                    owner_id,
                    device_id,
                    connection_id,
                    CommandResult {
                        command_id: command.command_id,
                        error: None,
                        status: CommandStatus::Succeeded,
                        completed_at: Timestamp::parse("2026-09-02T12:00:01Z").unwrap(),
                    },
                )
                .await
                .unwrap();
            return;
        }
    });

    let outcome = execute_client_claimed_command(
        &state,
        &principal,
        &manifest,
        serde_json::from_value::<VoiceCommand>(json!({"intent": "stop"})).unwrap(),
        "en",
        "ingest-test",
    )
    .await;
    // Bound the responder even when the executor fails before dispatching.
    let _ = tokio::time::timeout(Duration::from_secs(5), responder).await;

    match outcome {
        DeviceVoiceOutcome::Executed { status, intent } => {
            assert_eq!(status, CommandStatus::Succeeded);
            assert_eq!(intent, Intent::Stop);
        }
        DeviceVoiceOutcome::Failed { code, message } => {
            panic!(
                "expected an executed command, got {}: {message}",
                json!(code)
            )
        }
        DeviceVoiceOutcome::Search(_) => {
            panic!("expected an executed command, got a search outcome")
        }
    }
}
