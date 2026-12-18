//! Golden device-control fixture registration, schema, message-id, and flow checks.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde_json::Value as JsonValue;
use serde_yaml::Value;

use crate::common::{
    DEVICE_CONTROL_FIXTURES, FIXTURE_DIRECTORY, OPENAPI, fixture_at, fixture_schema, load_fixture,
};

use super::flows::{
    assert_command_flow_correlation, assert_dashboard_delivery_flow,
    assert_error_replies_and_semantic_rejection, assert_registration_and_ha_projections,
    assert_revision_flows, assert_runtime_state_directory_projection,
};

#[test]
fn device_control_v1_golden_fixtures_match_schemas_and_flows() {
    let document: JsonValue = serde_yaml::from_str(OPENAPI)
        .map(|value: Value| serde_json::to_value(value).expect("OpenAPI must convert to JSON"))
        .expect("OpenAPI YAML must parse");
    let fixture_directory = Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURE_DIRECTORY);
    let registered: BTreeSet<_> = DEVICE_CONTROL_FIXTURES
        .iter()
        .map(|fixture| fixture.file.to_owned())
        .collect();
    let discovered: BTreeSet<_> = fs::read_dir(&fixture_directory)
        .expect("fixture directory must exist")
        .map(|entry| entry.expect("fixture directory entry must be readable"))
        .filter_map(|entry| {
            (entry
                .path()
                .extension()
                .and_then(|extension| extension.to_str())
                == Some("json"))
            .then(|| {
                entry
                    .file_name()
                    .into_string()
                    .expect("fixture names must be UTF-8")
            })
        })
        .collect();
    assert_eq!(
        discovered, registered,
        "every JSON fixture must be registered exactly once"
    );

    for fixture in DEVICE_CONTROL_FIXTURES {
        let schema = fixture_schema(&document, fixture.schema);
        let validator = jsonschema::validator_for(&schema)
            .unwrap_or_else(|error| panic!("{} schema must compile: {error}", fixture.schema));
        let instance = load_fixture(fixture.file);
        let errors: Vec<_> = validator.iter_errors(&instance).collect();
        assert_eq!(
            errors.is_empty(),
            fixture.valid,
            "{} must be schema-{}; errors: {:?}",
            fixture.file,
            if fixture.valid { "valid" } else { "invalid" },
            errors
        );
    }

    let message_ids: BTreeSet<_> = DEVICE_CONTROL_FIXTURES
        .iter()
        .filter(|fixture| fixture.schema.ends_with("Message"))
        .map(|fixture| {
            fixture_at(&load_fixture(fixture.file), "/message_id")
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    assert_eq!(
        message_ids.len(),
        37,
        "message IDs must be distinct across the v1 flows"
    );

    assert_revision_flows();
    assert_command_flow_correlation();
    assert_error_replies_and_semantic_rejection();
    assert_registration_and_ha_projections();
    assert_runtime_state_directory_projection();
    assert_dashboard_delivery_flow();
}
