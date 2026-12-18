//! Structural bounding and link checks for the device-control OpenAPI contract.

use std::collections::BTreeSet;

use serde_yaml::Value;

use crate::common::{OPENAPI, collect_contract_links, value_at};

/// Verifies implementation status, single native-session security, and message/policy bounds.
fn assert_operations_and_connect_policy(paths: &Value) {
    for (path, status) in [
        ("/api/v1/device-control/directory", "implemented"),
        ("/api/v1/devices/connect", "implemented"),
    ] {
        let operation = paths
            .get(path)
            .and_then(|path_item| path_item.get("get"))
            .unwrap_or_else(|| panic!("{path} must define GET"));
        assert_eq!(
            operation.get("x-rockserver-status").and_then(Value::as_str),
            Some(status),
            "{path} must have the expected implementation status"
        );
        let security = operation
            .get("security")
            .and_then(Value::as_sequence)
            .expect("device-control operations must declare security");
        assert_eq!(security.len(), 1, "{path} must have one auth alternative");
        let schemes = security[0]
            .as_mapping()
            .expect("security alternative must be a mapping");
        assert_eq!(schemes.len(), 1, "{path} must accept only one scheme");
        assert!(
            schemes.contains_key(Value::String("RockserverBearer".to_owned())),
            "{path} must accept only the native-session bearer"
        );
    }

    let connect = paths
        .get("/api/v1/devices/connect")
        .and_then(|path| path.get("get"))
        .expect("device-control connect operation must exist");
    for direction in ["x-websocket-client-messages", "x-websocket-server-messages"] {
        let messages = connect
            .get(direction)
            .and_then(|message_set| message_set.get("oneOf"))
            .and_then(Value::as_sequence)
            .unwrap_or_else(|| panic!("{direction} must be a oneOf message set"));
        assert!(!messages.is_empty(), "{direction} must not be empty");
    }
    let policy = connect
        .get("x-device-control-policy")
        .expect("device-control limits must be machine-readable");
    for (name, expected) in [
        ("protocol_major", 1),
        ("max_json_frame_bytes", 65_536),
        ("max_payload_bytes", 61_440),
        ("heartbeat_interval_seconds", 20),
        ("offline_ttl_seconds", 60),
        ("registration_deadline_seconds", 10),
        ("command_idempotency_window_seconds", 86_400),
    ] {
        assert_eq!(
            policy.get(name).and_then(Value::as_i64),
            Some(expected),
            "unexpected device-control policy value for {name}"
        );
    }
}

/// Verifies sensitive identity fields and runtime-state declarations stay out of wire schemas.
fn assert_directory_schema_contract(document: &Value) {
    let register_properties = value_at(
        document,
        "components/schemas/DeviceRegisterPayload/properties",
    )
    .and_then(Value::as_mapping)
    .expect("device registration fields must be declared");
    for forbidden in ["user_id", "device_id", "device_secret", "access_token"] {
        assert!(
            !register_properties.contains_key(Value::String(forbidden.to_owned())),
            "registration must not accept {forbidden}"
        );
    }
    let directory_properties = value_at(
        document,
        "components/schemas/DeviceControlDirectoryEntry/properties",
    )
    .and_then(Value::as_mapping)
    .expect("directory fields must be declared");
    for forbidden in [
        "user_id",
        "device_secret",
        "access_token",
        "credential_id",
        "provider_native_id",
    ] {
        assert!(
            !directory_properties.contains_key(Value::String(forbidden.to_owned())),
            "directory must not expose {forbidden}"
        );
    }
    let runtime_state = directory_properties
        .get(Value::String("runtime_state".to_owned()))
        .expect("directory entries must declare the owner-scoped runtime_state projection");
    assert_eq!(
        runtime_state.get("$ref").and_then(Value::as_str),
        Some("#/components/schemas/DeviceStateSnapshot"),
        "runtime_state must reuse the revisioned DeviceStateSnapshot without duplication"
    );
    let directory_entry_required = value_at(
        document,
        "components/schemas/DeviceControlDirectoryEntry/required",
    )
    .and_then(Value::as_sequence)
    .expect("directory entry requirements must be declared");
    assert!(
        !directory_entry_required.contains(&Value::String("runtime_state".to_owned())),
        "runtime_state must stay optional for targets that never published state"
    );
}

/// Verifies every local reference and discriminator target resolves and operation IDs are unique.
fn assert_contract_links(document: &Value) {
    let mut references = Vec::new();
    let mut operation_ids = Vec::new();
    collect_contract_links(document, &mut references, &mut operation_ids);
    for reference in references {
        let local_path = reference
            .strip_prefix("#/")
            .unwrap_or_else(|| panic!("only local OpenAPI references are allowed: {reference}"));
        assert!(
            value_at(document, local_path).is_some(),
            "dangling OpenAPI reference {reference}"
        );
    }
    for schema_name in ["DeviceCapability", "DeviceCommandBody"] {
        let mapping = value_at(
            document,
            &format!("components/schemas/{schema_name}/discriminator/mapping"),
        )
        .and_then(Value::as_mapping)
        .unwrap_or_else(|| panic!("{schema_name} must declare a discriminator mapping"));
        for reference in mapping.values() {
            let reference = reference
                .as_str()
                .expect("discriminator targets must be strings");
            let local_path = reference
                .strip_prefix("#/")
                .expect("discriminator targets must be local references");
            assert!(
                value_at(document, local_path).is_some(),
                "dangling discriminator target {reference}"
            );
        }
    }
    let unique_operation_ids: BTreeSet<_> = operation_ids.iter().collect();
    assert_eq!(
        unique_operation_ids.len(),
        operation_ids.len(),
        "operationId values must be unique"
    );
}

#[test]
fn device_control_v1_is_bounded_and_fully_linked() {
    let document: Value = serde_yaml::from_str(OPENAPI).expect("OpenAPI YAML must parse");
    let paths = document
        .get("paths")
        .expect("OpenAPI paths must be declared");
    assert_operations_and_connect_policy(paths);
    assert_directory_schema_contract(&document);
    assert_contract_links(&document);
}
