//! Voice command ingest channel declaration and payload validation checks.

use serde_json::{Value as JsonValue, json};
use serde_yaml::Value;

use crate::common::{OPENAPI, assert_component_invalid, assert_component_valid};

/// The E7 third voice input form: `voice.command` on the control channel.
#[test]
fn voice_command_ingest_is_declared_and_validated_as_untrusted() {
    let document = openapi_json();
    assert_channel_declares_voice_messages(&document);
    assert_voice_payload_schemas(&document);
}

/// Parses the pinned OpenAPI document into JSON for schema-driven assertions.
fn openapi_json() -> JsonValue {
    serde_yaml::from_str(OPENAPI)
        .map(|value: Value| serde_json::to_value(value).expect("OpenAPI must convert to JSON"))
        .expect("OpenAPI YAML must parse")
}

/// Collects the referenced message schema names from one WebSocket message set.
fn message_kinds(messages: &JsonValue) -> Vec<&str> {
    messages
        .as_array()
        .expect("message set")
        .iter()
        .filter_map(|message| {
            message["$ref"]
                .as_str()
                .map(|reference| reference.rsplit('/').next().expect("reference name"))
        })
        .collect()
}

/// Asserts the control channel declares client-claimed voice input and both typed outcomes.
fn assert_channel_declares_voice_messages(document: &JsonValue) {
    let connect = &document["paths"]["/api/v1/devices/connect"]["get"];
    let client_kinds = message_kinds(&connect["x-websocket-client-messages"]["oneOf"]);
    let server_kinds = message_kinds(&connect["x-websocket-server-messages"]["oneOf"]);
    assert!(
        client_kinds.contains(&"VoiceCommandMessage"),
        "the control channel must declare the client-claimed voice command input"
    );
    for kind in ["VoiceCommandResultMessage", "VoiceCommandErrorMessage"] {
        assert!(
            server_kinds.contains(&kind),
            "the control channel must declare {kind}"
        );
    }
}

/// Asserts closed intent vocabulary, volume bounds, result variants, and correlated errors.
fn assert_voice_payload_schemas(document: &JsonValue) {
    // The structured payload validates like the voice command contract.
    assert_component_valid(document, "VoiceCommandPayload", &json!({"intent": "stop"}));
    assert_component_valid(
        document,
        "VoiceCommandPayload",
        &json!({"intent": "show_sensors"}),
    );
    assert_component_valid(
        document,
        "VoiceCommandPayload",
        &json!({"intent": "play_radio", "query": {"genres": ["rock"]}}),
    );
    assert_component_invalid(
        document,
        "VoiceCommandPayload",
        &json!({"intent": "detonate"}),
        "the intent vocabulary is closed",
    );
    assert_component_invalid(
        document,
        "VoiceCommandPayload",
        &json!({"intent": "volume_change", "volume_delta": 200}),
        "the volume delta bounds are schema-enforced",
    );
    assert_component_valid(
        document,
        "VoiceCommandResultPayload",
        &json!({
            "message_id": "40000000-0000-4000-8000-000000000009",
            "intent": "stop",
            "status": "succeeded"
        }),
    );
    assert_component_valid(
        document,
        "VoiceCommandResultPayload",
        &json!({
            "message_id": "40000000-0000-4000-8000-000000000009",
            "intent": "show_sensors",
            "status": "succeeded"
        }),
    );
    let station = json!({
        "id": "test-station",
        "name": "Test Station",
        "stream_url": "https://example.com/radio.mp3",
        "homepage_url": null,
        "favicon_url": null,
        "tags": [],
        "language": null,
        "country_code": null,
        "codec": null,
        "bitrate_kbps": null,
        "score": 1.0,
        "reason": "Matched catalog metadata.",
        "health": "healthy"
    });
    assert_component_valid(
        document,
        "VoiceCommandResultPayload",
        &json!({
            "message_id": "40000000-0000-4000-8000-000000000009",
            "intent": "play_radio",
            "status": "succeeded",
            "selected_station": station,
            "stations": [station]
        }),
    );
    assert_component_invalid(
        document,
        "VoiceCommandErrorPayload",
        &json!({"code": "invalid_payload", "message": "The voice command is invalid."}),
        "the error payload must echo the correlated message id",
    );
}
