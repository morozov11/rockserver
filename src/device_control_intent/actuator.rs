//! Confirmation-only actuator resolution against the v1 safe entity allowlist.

use crate::device_control::{
    ActuatorAction, CommandTarget, DeviceCapability, DeviceControlScope, DeviceRole, Entity,
    EntityDomain,
};

use super::capabilities::{has_capability, has_role, require_scope};
use super::model::{
    ActuatorTarget, Confirmation, IntentError, IntentErrorCode, ResolutionRequest, ResolutionResult,
};

/// Validates an explicit actuator request and returns confirmation details without a command.
pub(super) fn resolve_actuator(
    request: &ResolutionRequest,
    action: &ActuatorAction,
    value: Option<f64>,
    target: &ActuatorTarget,
) -> ResolutionResult {
    if let Err(error) = require_scope(request, DeviceControlScope::ActuatorControl) {
        return ResolutionResult::Error(error);
    }
    let device_id = target.device_id;
    let Some(device) = request
        .directory
        .devices
        .iter()
        .find(|device| device.device.device_id == device_id)
    else {
        return ResolutionResult::Error(IntentError::code(IntentErrorCode::Forbidden));
    };
    if !device.online {
        return ResolutionResult::Error(IntentError::code(IntentErrorCode::TargetOffline));
    }
    let Some(entity) = device
        .manifest
        .entities
        .iter()
        .find(|entity| entity.entity_id == target.entity_id)
    else {
        return ResolutionResult::Error(IntentError::code(IntentErrorCode::CapabilityNotSupported));
    };
    let allowed = entity.controllable
        && entity.allowed_commands.contains(action)
        && has_role(&device.manifest, DeviceRole::Actuator)
        && has_capability(
            &device.manifest,
            |capability| matches!(capability, DeviceCapability::Actuator { commands } if commands.contains(action)),
        );
    if !allowed || !safe_actuator_entity(entity) {
        return ResolutionResult::Error(IntentError::code(IntentErrorCode::CapabilityNotSupported));
    }
    if matches!(action, ActuatorAction::SetValue)
        && (entity
            .minimum
            .is_some_and(|minimum| value.unwrap_or_default() < minimum)
            || entity
                .maximum
                .is_some_and(|maximum| value.unwrap_or_default() > maximum))
    {
        return ResolutionResult::Error(IntentError::invalid("value"));
    }
    ResolutionResult::Confirmation(Confirmation {
        target: CommandTarget {
            device_id,
            entity_id: Some(target.entity_id.clone()),
            surface_id: None,
        },
        action: action.clone(),
        value,
    })
}

// v1 intentionally has no lock/climate actuator vocabulary; a permissive manifest cannot widen it.
fn safe_actuator_entity(entity: &Entity) -> bool {
    matches!(entity.domain, EntityDomain::Switch | EntityDomain::Light)
        && !matches!(entity.device_class.as_str(), "lock" | "climate")
}
