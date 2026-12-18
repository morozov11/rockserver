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
