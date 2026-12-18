//! Sensor-grid and sensor-query resolution tests.

use serde_json::{Value, json};
use uuid::Uuid;

use crate::device_control::{
    DeviceControlScope, DeviceId, Freshness, Presentation, Quality, Timestamp,
};
use crate::device_control_intent::{
    Clarification, ClarificationCode, IntentError, IntentErrorCode, IntentTarget, ResolutionResult,
    UserIntent, resolve,
};

use super::support::{device, request};

#[test]
fn show_sensors_builds_a_fresh_sensor_grid_for_explicit_target_and_surface() {
    let id = DeviceId(Uuid::new_v4());
    let result = resolve(
        &request(vec![device(id, true, 2)]),
        &UserIntent::ShowSensors {
            target: Some(IntentTarget {
                device_id: Some(id),
                surface_id: Some("display.main".into()),
                area_id: None,
            }),
        },
    );
    let ResolutionResult::Plan(plan) = result else {
        panic!("expected plan");
    };
    let Some(Presentation::SensorGrid { items, .. }) = plan.presentation else {
        panic!("expected grid");
    };
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].value, json!(21.5));
    assert_eq!(items[0].unit.as_deref(), Some("°C"));
    assert_eq!(items[0].freshness, Freshness::Fresh);
    assert_eq!(
        plan.commands[0].target.surface_id.as_deref(),
        Some("display.main")
    );
}

#[test]
fn stale_missing_and_unavailable_values_are_never_zero_or_current() {
    let id = DeviceId(Uuid::new_v4());
    let mut device = device(id, true, 2);
    device.entity_states[0].stale_after = Timestamp::parse("2026-09-03T11:00:00Z").unwrap();
    device.entity_states[1].quality = Quality::Unavailable;
    let result = resolve(
        &request(vec![device]),
        &UserIntent::ShowSensors {
            target: Some(IntentTarget {
                device_id: Some(id),
                ..IntentTarget::default()
            }),
        },
    );
    let ResolutionResult::Plan(plan) = result else {
        panic!("expected plan");
    };
    let Some(Presentation::SensorGrid { items, .. }) = plan.presentation else {
        panic!("expected grid");
    };
    assert_eq!(items[0].freshness, Freshness::Stale);
    assert_eq!(items[1].value, Value::Null);
    assert_eq!(items[1].quality, Quality::Unavailable);
}

#[test]
fn show_sensors_resolves_dashboard_device_with_empty_compatibility_items() {
    let id = DeviceId(Uuid::new_v4());
    let request = request(vec![device(id, true, 0)]);
    let result = resolve(
        &request,
        &UserIntent::ShowSensors {
            target: Some(IntentTarget {
                device_id: Some(id),
                surface_id: Some("display.main".into()),
                area_id: None,
            }),
        },
    );
    let ResolutionResult::Plan(plan) = result else {
        panic!("expected plan for dashboard device without local sensor entities");
    };
    assert_eq!(
        plan.presentation,
        Some(Presentation::SensorGrid {
            title: "Sensors".into(),
            items: Vec::new(),
        })
    );
    let command = &plan.commands[0];
    assert_eq!(command.target.surface_id.as_deref(), Some("display.main"));
    assert!(command.validate_at(&request.received_at).is_ok());
    assert_eq!(
        serde_json::to_value(&command.body).unwrap(),
        json!({
            "name": "display.show_view",
            "view": "sensor_grid",
            "title": "Sensors",
            "items": []
        })
    );
}

#[test]
fn query_sensor_requires_one_readable_entity_and_state_scope() {
    let id = DeviceId(Uuid::new_v4());
    let mut request = request(vec![device(id, true, 2)]);
    let ambiguous = resolve(
        &request,
        &UserIntent::QuerySensor {
            entity_id: None,
            target: Some(IntentTarget {
                device_id: Some(id),
                ..IntentTarget::default()
            }),
        },
    );
    assert!(matches!(
        ambiguous,
        ResolutionResult::Clarification(Clarification {
            code: ClarificationCode::AmbiguousEntity,
            ..
        })
    ));
    request
        .actor
        .scopes
        .retain(|scope| *scope != DeviceControlScope::EntityStateRead);
    let forbidden = resolve(
        &request,
        &UserIntent::QuerySensor {
            entity_id: Some("sensor.temperature".into()),
            target: Some(IntentTarget {
                device_id: Some(id),
                ..IntentTarget::default()
            }),
        },
    );
    assert!(matches!(
        forbidden,
        ResolutionResult::Error(IntentError {
            code: IntentErrorCode::Forbidden,
            ..
        })
    ));
}
