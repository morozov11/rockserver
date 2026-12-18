//! Confirmation-only actuator allowlist and schema rejection tests.

use serde_json::json;
use uuid::Uuid;

use crate::device_control::{ActuatorAction, DeviceId, Entity, EntityDomain};
use crate::device_control_intent::{
    ActuatorTarget, Confirmation, IntentError, IntentErrorCode, ResolutionResult, UserIntent,
    resolve,
};

use super::support::{device, request};

#[test]
fn actuator_is_explicit_allowlisted_and_confirmation_only() {
    let id = DeviceId(Uuid::new_v4());
    let mut controlled = device(id, true, 1);
    controlled.manifest.entities.push(Entity {
        entity_id: "switch.safe".into(),
        domain: EntityDomain::Switch,
        device_class: "switch".into(),
        label: "Safe switch".into(),
        readable: true,
        controllable: true,
        unit: None,
        stale_after_seconds: 60,
        allowed_commands: vec![ActuatorAction::TurnOn],
        minimum: None,
        maximum: None,
        step: None,
    });
    let result = resolve(
        &request(vec![controlled]),
        &UserIntent::Actuator {
            action: ActuatorAction::TurnOn,
            value: None,
            target: ActuatorTarget {
                device_id: id,
                entity_id: "switch.safe".into(),
            },
        },
    );
    assert!(matches!(
        result,
        ResolutionResult::Confirmation(Confirmation { .. })
    ));
    let mut high_risk = device(id, true, 1);
    high_risk.manifest.entities.push(Entity {
        entity_id: "switch.lock_like".into(),
        domain: EntityDomain::Switch,
        device_class: "lock".into(),
        label: "Lock".into(),
        readable: true,
        controllable: true,
        unit: None,
        stale_after_seconds: 60,
        allowed_commands: vec![ActuatorAction::TurnOn],
        minimum: None,
        maximum: None,
        step: None,
    });
    let denied = resolve(
        &request(vec![high_risk]),
        &UserIntent::Actuator {
            action: ActuatorAction::TurnOn,
            value: None,
            target: ActuatorTarget {
                device_id: id,
                entity_id: "switch.lock_like".into(),
            },
        },
    );
    assert!(matches!(
        denied,
        ResolutionResult::Error(IntentError {
            code: IntentErrorCode::CapabilityNotSupported,
            ..
        })
    ));
    let malformed = serde_json::from_value::<UserIntent>(
        json!({"kind":"media","action":"play","unknown":true}),
    );
    assert!(malformed.is_err());
    let unknown = serde_json::from_value::<UserIntent>(json!({"kind":"provider_call"}));
    assert!(unknown.is_err());
}
