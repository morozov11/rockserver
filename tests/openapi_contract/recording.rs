//! Contract checks for owner-scoped recording read/settings endpoints and schemas.

use serde_json::{Value, json};
use serde_yaml::Value as YamlValue;

use super::common::{OPENAPI, assert_component_invalid, assert_component_valid};

fn document() -> Value {
    let yaml: YamlValue = serde_yaml::from_str(OPENAPI).expect("OpenAPI YAML must parse");
    serde_json::to_value(yaml).expect("OpenAPI must convert to JSON")
}

#[test]
fn recording_paths_are_implemented_browser_only_and_strict() {
    let document = document();
    let list = &document["paths"]["/api/v1/browser/recordings"]["get"];
    assert_eq!(list["operationId"], "listBrowserRecordings");
    assert_eq!(list["x-rockserver-status"], "implemented");
    let security = list["security"].as_array().unwrap();
    assert_eq!(security.len(), 1);
    assert!(security[0].get("RockserverBrowserCookie").is_some());
    for status in ["200", "400", "401", "403", "503"] {
        assert!(
            list["responses"].get(status).is_some(),
            "recording list must document {status}"
        );
    }
    assert_eq!(
        list["responses"]["200"]["headers"]["Cache-Control"]["schema"]["example"],
        "no-store"
    );
    assert_eq!(
        list["responses"]["200"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/RecordingsPage"
    );
    let parameters = list["parameters"].as_array().unwrap();
    let station_id = parameters
        .iter()
        .find(|parameter| parameter["name"] == "station_id")
        .expect("recording list accepts optional station_id");
    assert_eq!(station_id["required"], false);
    assert_eq!(station_id["schema"]["minLength"], 1);
    assert_eq!(station_id["schema"]["maxLength"], 256);
    let limit = parameters
        .iter()
        .find(|parameter| parameter["name"] == "limit")
        .unwrap();
    assert_eq!(limit["schema"]["minimum"], 1);
    assert_eq!(limit["schema"]["maximum"], 50);
    assert_eq!(limit["schema"]["default"], 20);
    let offset = parameters
        .iter()
        .find(|parameter| parameter["name"] == "offset")
        .unwrap();
    assert_eq!(offset["schema"]["minimum"], 0);
    assert_eq!(offset["schema"]["maximum"], 10000);
    assert_eq!(offset["schema"]["default"], 0);
    for forbidden in ["user_id", "device_id", "session_id", "csrf"] {
        assert!(
            parameters
                .iter()
                .all(|parameter| parameter["name"] != forbidden),
            "recording list must not accept {forbidden}"
        );
    }

    let put = &document["paths"]["/api/v1/browser/home-assistant/recording"]["put"];
    assert_eq!(put["operationId"], "updateHomeAssistantRecordingSetting");
    assert_eq!(put["x-rockserver-status"], "implemented");
    let security = put["security"].as_array().unwrap();
    assert_eq!(security.len(), 1);
    assert!(security[0].get("RockserverBrowserCookie").is_some());
    let csrf = put["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|parameter| parameter["name"] == "X-CSRF-Token")
        .expect("recording PUT requires CSRF header");
    assert_eq!(csrf["in"], "header");
    assert_eq!(csrf["required"], true);
    assert_eq!(csrf["schema"]["minLength"], 1);
    assert_eq!(csrf["schema"]["maxLength"], 256);
    assert_eq!(put["requestBody"]["required"], true);
    assert_eq!(
        put["requestBody"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/RecordingSettingsRequest"
    );
    for status in ["204", "400", "401", "403", "404", "413", "503"] {
        assert!(
            put["responses"].get(status).is_some(),
            "recording PUT must document {status}"
        );
    }
    for status in ["400", "401", "403", "404", "413", "503"] {
        assert_eq!(
            put["responses"][status]["content"]["application/json"]["schema"]["$ref"],
            "#/components/schemas/ErrorResponse",
            "recording PUT {status} must use the shared error envelope"
        );
    }
    assert!(
        put["responses"]["400"]["description"]
            .as_str()
            .is_some_and(|text| text.contains("Content-Type")),
        "recording PUT 400 must document invalid Content-Type"
    );
    assert_eq!(
        put["responses"]["204"]["headers"]["Cache-Control"]["schema"]["example"],
        "no-store"
    );
    for forbidden in ["user_id", "device_id", "session_id"] {
        assert!(
            put["parameters"]
                .as_array()
                .unwrap()
                .iter()
                .all(|parameter| parameter["name"] != forbidden),
            "recording PUT must not accept {forbidden}"
        );
    }

    let overview = &document["paths"]["/api/v1/browser/home-assistant"]["get"];
    assert_eq!(
        overview["responses"]["200"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/HaBridgeOverview"
    );
}

#[test]
fn recording_schemas_enforce_fields_enums_and_bounds() {
    let document = document();
    let page = json!({
        "recordings": [{
            "id": "00000000-0000-0000-0000-000000000010",
            "station_id": "station-rock",
            "station_name": "Rock Radio",
            "raw_title": "Artist - Title",
            "artist": "Artist",
            "title": "Title",
            "storage_mode": "passthrough",
            "source_codec": "mp3",
            "format": "mp3",
            "mime": "audio/mpeg",
            "bitrate_bps": 128000,
            "recorded_at": "2026-12-24T12:00:00Z",
            "duration_ms": 61000,
            "byte_size": 976000,
            "relative_path": "recordings/station-rock/track.mp3"
        }, {
            "id": "00000000-0000-0000-0000-000000000011",
            "station_id": "station-missing",
            "station_name": null,
            "raw_title": "Raw title only",
            "artist": null,
            "title": null,
            "storage_mode": "ogg_transcode",
            "source_codec": "opus",
            "format": "mp3",
            "mime": "audio/mpeg",
            "bitrate_bps": 192000,
            "recorded_at": "2026-12-24T11:00:00Z",
            "duration_ms": 32000,
            "byte_size": 512000,
            "relative_path": "recordings/station-missing/track.mp3"
        }],
        "limit": 20,
        "offset": 0,
        "has_more": false
    });
    assert_component_valid(&document, "RecordingsPage", &page);
    assert_component_valid(&document, "RecordingItem", &page["recordings"][0]);
    assert_component_valid(&document, "RecordingItem", &page["recordings"][1]);

    let mut extra = page.clone();
    extra["recordings"][0]["user_id"] = json!("00000000-0000-0000-0000-000000000001");
    assert_component_invalid(
        &document,
        "RecordingsPage",
        &extra,
        "recordings must not expose owner identifiers",
    );
    let mut digest = page.clone();
    digest["recordings"][0]["sha256"] = json!("0".repeat(64));
    assert_component_invalid(
        &document,
        "RecordingItem",
        &digest,
        "recordings must not expose file digests",
    );
    let mut bad_limit = page.clone();
    bad_limit["limit"] = json!(51);
    assert_component_invalid(&document, "RecordingsPage", &bad_limit, "limit bound");
    let mut bad_mode = page.clone();
    bad_mode["recordings"][0]["storage_mode"] = json!("transcode");
    assert_component_invalid(&document, "RecordingItem", &bad_mode, "storage_mode enum");
    let mut bad_mime = page.clone();
    bad_mime["recordings"][0]["mime"] = json!("audio/ogg");
    assert_component_invalid(&document, "RecordingItem", &bad_mime, "mime enum");
    let mut missing_path = page.clone();
    missing_path["recordings"][0]
        .as_object_mut()
        .unwrap()
        .remove("relative_path");
    assert_component_invalid(
        &document,
        "RecordingItem",
        &missing_path,
        "relative_path is required",
    );

    for reason in [
        json!("disabled"),
        json!("bridge_offline"),
        json!("store_unavailable"),
        json!("capability_missing"),
        json!("integration_not_connected"),
        json!(null),
    ] {
        let status = json!({
            "enabled": true,
            "bridge_online": false,
            "capabilities": ["passthrough", "ogg_transcode"],
            "ready": false,
            "reason": reason
        });
        assert_component_valid(&document, "RecordingStatus", &status);
    }
    let mut bad_status = json!({
        "enabled": true,
        "bridge_online": true,
        "capabilities": ["passthrough"],
        "ready": true,
        "reason": null
    });
    bad_status["reason"] = json!("revoked");
    assert_component_invalid(&document, "RecordingStatus", &bad_status, "unknown reason");
    bad_status["reason"] = json!(null);
    bad_status["capabilities"] = json!(["passthrough", "flac"]);
    assert_component_invalid(
        &document,
        "RecordingStatus",
        &bad_status,
        "unknown capability",
    );
    bad_status["capabilities"] = json!(["passthrough"]);
    bad_status["extra"] = json!(true);
    assert_component_invalid(
        &document,
        "RecordingStatus",
        &bad_status,
        "unknown status field",
    );

    assert_component_valid(
        &document,
        "RecordingSettingsRequest",
        &json!({"enabled": true}),
    );
    assert_component_valid(
        &document,
        "RecordingSettingsRequest",
        &json!({"enabled": false}),
    );
    assert_component_invalid(
        &document,
        "RecordingSettingsRequest",
        &json!({}),
        "enabled is required",
    );
    assert_component_invalid(
        &document,
        "RecordingSettingsRequest",
        &json!({"enabled": "true"}),
        "enabled must be boolean",
    );
    assert_component_invalid(
        &document,
        "RecordingSettingsRequest",
        &json!({"enabled": true, "extra": 1}),
        "unknown fields are rejected",
    );

    let overview = json!({
        "connected": false,
        "online": false,
        "allowed_sensors": [],
        "weather_entity": null,
        "sensors": [],
        "weather": null,
        "recording": {
            "enabled": false,
            "bridge_online": false,
            "capabilities": [],
            "ready": false,
            "reason": "integration_not_connected"
        }
    });
    assert_component_valid(&document, "HaBridgeOverview", &overview);
    let mut missing_recording = overview.clone();
    missing_recording
        .as_object_mut()
        .unwrap()
        .remove("recording");
    assert_component_invalid(
        &document,
        "HaBridgeOverview",
        &missing_recording,
        "recording block is required",
    );
}
