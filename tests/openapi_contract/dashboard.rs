//! Golden dashboard snapshot contract fixtures and provenance/limit checks.

use super::common::{OPENAPI, assert_component_invalid, assert_component_valid};
use serde_json::Value;
use std::{fs, path::Path};

fn fixture(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/dashboard/v1")
        .join(name);
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn dashboard_contract_accepts_fresh_stale_unavailable_and_rejects_native_ids() {
    let yaml: serde_yaml::Value = serde_yaml::from_str(OPENAPI).unwrap();
    let document = serde_json::to_value(yaml).unwrap();
    let route = &document["paths"]["/api/v1/browser/dashboard"]["get"];
    assert_eq!(route["x-rockserver-status"], "implemented");
    assert_eq!(
        route["security"][0]
            .as_object()
            .unwrap()
            .keys()
            .next()
            .unwrap(),
        "RockserverBrowserCookie"
    );
    for name in ["fresh.json", "stale.json", "unavailable.json"] {
        assert_component_valid(&document, "DashboardSnapshot", &fixture(name));
    }
    assert_component_invalid(
        &document,
        "DashboardSnapshot",
        &fixture("invalid-native-entity-id.json"),
        "native HA entity IDs are forbidden in card IDs",
    );
    let cards = &document["components"]["schemas"]["DashboardSensorCard"];
    let required = cards["required"].as_array().unwrap();
    for field in ["source", "source_label", "quality", "freshness"] {
        assert!(
            required.iter().any(|value| value.as_str() == Some(field)),
            "dashboard cards must require {field}"
        );
    }
    assert_eq!(
        document["components"]["schemas"]["DashboardSensorSection"]["properties"]["items"]["maxItems"],
        8
    );
    assert_eq!(
        document["components"]["schemas"]["DashboardWeatherSection"]["properties"]["forecast"]["maxItems"],
        3
    );
}

#[test]
fn device_dashboard_contract_requires_native_auth_and_documents_etag_revalidation() {
    let yaml: serde_yaml::Value = serde_yaml::from_str(OPENAPI).unwrap();
    let document = serde_json::to_value(yaml).unwrap();
    let path = &document["paths"]["/api/v1/device-control/dashboard"];
    let route = &path["get"];
    assert_eq!(route["operationId"], "getDeviceDashboardSnapshot");
    assert_eq!(route["x-rockserver-status"], "implemented");
    let security = route["security"].as_array().unwrap();
    assert_eq!(security.len(), 1);
    assert_eq!(
        security[0].as_object().unwrap().keys().next().unwrap(),
        "RockserverBearer"
    );
    for status in ["200", "304", "400", "401", "429", "503"] {
        assert!(
            route["responses"].get(status).is_some(),
            "device dashboard must document {status}"
        );
    }
    for header in ["Cache-Control", "ETag", "X-Dashboard-Revision"] {
        assert!(
            route["responses"]["200"]["headers"].get(header).is_some(),
            "device dashboard 200 must document {header}"
        );
    }
    for header in ["Cache-Control", "ETag", "X-Dashboard-Revision"] {
        assert!(
            route["responses"]["304"]["headers"].get(header).is_some(),
            "device dashboard 304 must document {header}"
        );
    }
    assert_eq!(
        route["responses"]["200"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/DeviceDashboardSnapshot"
    );
    for forbidden in ["user_id", "device_id", "native_id", "token"] {
        assert!(
            document["components"]["schemas"]["DeviceDashboardSnapshot"]["properties"]
                .get(forbidden)
                .is_none(),
            "device dashboard envelope must not accept caller identity or secrets: {forbidden}"
        );
    }

    let schema = &document["components"]["schemas"]["DeviceDashboardSnapshot"];
    assert_eq!(schema["additionalProperties"], false);
    assert_eq!(
        schema["required"],
        serde_json::json!(["revision", "etag", "snapshot"])
    );
    let etag = "\"sha256:0000000000000000000000000000000000000000000000000000000000000000\"";
    let valid = serde_json::json!({
        "revision": 1,
        "etag": etag,
        "snapshot": fixture("fresh.json"),
    });
    assert_component_valid(&document, "DeviceDashboardSnapshot", &valid);
    let mut zero_revision = valid.clone();
    zero_revision["revision"] = serde_json::json!(0);
    assert_component_invalid(
        &document,
        "DeviceDashboardSnapshot",
        &zero_revision,
        "revision must start at 1",
    );
    let mut malformed_etag = valid.clone();
    malformed_etag["etag"] = serde_json::json!("sha256:not-a-strong-etag");
    assert_component_invalid(
        &document,
        "DeviceDashboardSnapshot",
        &malformed_etag,
        "etag must be a quoted sha256 strong validator",
    );
    let mut extra = valid;
    extra["request_id"] = serde_json::json!("req_not_part_of_contract");
    assert_component_invalid(
        &document,
        "DeviceDashboardSnapshot",
        &extra,
        "device dashboard envelope stays closed",
    );
}

#[test]
fn dashboard_control_messages_are_versioned_bounded_and_linked() {
    let yaml: serde_yaml::Value = serde_yaml::from_str(OPENAPI).unwrap();
    let document = serde_json::to_value(yaml).unwrap();
    let connect = &document["paths"]["/api/v1/devices/connect"]["get"];
    let client = connect["x-websocket-client-messages"]["oneOf"]
        .as_array()
        .unwrap();
    let server = connect["x-websocket-server-messages"]["oneOf"]
        .as_array()
        .unwrap();
    for schema in [
        "DashboardSubscribeMessage",
        "DashboardSnapshotMessage",
        "DashboardUnchangedMessage",
    ] {
        assert!(
            client
                .iter()
                .chain(server.iter())
                .any(|entry| entry["$ref"] == format!("#/components/schemas/{schema}")),
            "connect WebSocket message set must include {schema}"
        );
    }
    assert_eq!(
        connect["x-device-control-policy"]["dashboard_resync_seconds"],
        60
    );
    let subscribe = &document["components"]["schemas"]["DashboardSubscribePayload"];
    assert_eq!(subscribe["additionalProperties"], false);
    assert_eq!(subscribe["properties"]["if_none_match"]["maxLength"], 128);
    assert_component_valid(
        &document,
        "DashboardSubscribePayload",
        &serde_json::json!({}),
    );
    assert_component_valid(
        &document,
        "DashboardSubscribePayload",
        &serde_json::json!({"if_none_match": null}),
    );
    assert_component_valid(
        &document,
        "DashboardSubscribePayload",
        &serde_json::json!({
            "if_none_match": "\"sha256:0000000000000000000000000000000000000000000000000000000000000000\"",
        }),
    );
    assert_component_invalid(
        &document,
        "DashboardSubscribePayload",
        &serde_json::json!({"if_none_match": "x".repeat(129)}),
        "oversized validators are rejected",
    );
    assert_component_invalid(
        &document,
        "DashboardSubscribePayload",
        &serde_json::json!({"if_none_match": "\"ok\"", "unknown": true}),
        "unknown subscription fields are rejected",
    );
    let unchanged = &document["components"]["schemas"]["DashboardUnchangedPayload"];
    assert_eq!(unchanged["additionalProperties"], false);
    assert_eq!(
        unchanged["required"],
        serde_json::json!(["revision", "etag"])
    );
    assert_component_valid(
        &document,
        "DashboardUnchangedPayload",
        &serde_json::json!({
            "revision": 2,
            "etag": "\"sha256:1111111111111111111111111111111111111111111111111111111111111111\"",
        }),
    );
    assert_component_invalid(
        &document,
        "DashboardUnchangedPayload",
        &serde_json::json!({
            "revision": 2,
            "etag": "\"sha256:1111111111111111111111111111111111111111111111111111111111111111\"",
            "snapshot": fixture("fresh.json"),
        }),
        "unchanged acknowledgements must not carry a snapshot body",
    );
}
