//! Resolution orchestration for each schema-valid [`UserIntent`] variant.

use crate::device_control::{
    CommandBody, DeviceCapability, DeviceControlScope, DeviceRole, EntityDomain, PlaybackState,
    Presentation, ViewKind,
};

use super::actuator::resolve_actuator;
use super::capabilities::{
    WithPresentation, command_plan, display_capable, has_capability, has_role, media_supported,
    presentation_supported, require_scope,
};
use super::model::{
    Clarification, ClarificationCode, IntentError, IntentErrorCode, IntentPlan, IntentTarget,
    MediaIntentAction, ResolutionRequest, ResolutionResult, UserIntent,
};
use super::presentation::{
    format_sensor_text, readable_sensor_count, sensor_card, sensor_value, state_for,
};
use super::targeting::{compatible_devices, select_device, select_surface, unique_device_ids};

/// Resolves a schema-valid user intent into a typed plan, clarification, confirmation, or error.
///
/// Ordering is fixed: validate intent, verify owner and scopes, resolve explicit IDs, apply the
/// request-local current target, use a supplied canonical area, then accept exactly one compatible
/// candidate. It never broadcasts, guesses names, persists a preference, or calls a provider.
pub fn resolve(request: &ResolutionRequest, intent: &UserIntent) -> ResolutionResult {
    if let Err(error) = intent.validate() {
        return ResolutionResult::Error(error);
    }
    if request.actor.user_id != request.directory.owner_id {
        return ResolutionResult::Error(IntentError::code(IntentErrorCode::Forbidden));
    }
    match intent {
        UserIntent::PlayRadio { station_id, target } => {
            resolve_radio(request, station_id, target.as_ref())
        }
        UserIntent::ShowSensors { target } => resolve_sensors(request, target.as_ref()),
        UserIntent::QuerySensor { entity_id, target } => {
            resolve_sensor_query(request, entity_id.as_deref(), target.as_ref())
        }
        UserIntent::Media { action, target } => resolve_media(request, action, target.as_ref()),
        UserIntent::ShowNowPlaying { target } => resolve_now_playing(request, target.as_ref()),
        UserIntent::Actuator {
            action,
            value,
            target,
        } => resolve_actuator(request, action, *value, target),
    }
}

fn resolve_radio(
    request: &ResolutionRequest,
    station_id: &str,
    target: Option<&IntentTarget>,
) -> ResolutionResult {
    if let Err(error) = require_scope(request, DeviceControlScope::MediaControl) {
        return ResolutionResult::Error(error);
    }
    let devices = compatible_devices(request, target, |device| {
        device.online
            && has_role(&device.manifest, DeviceRole::Player)
            && has_capability(&device.manifest, |capability| {
                matches!(capability, DeviceCapability::Station { .. })
            })
    });
    let device = match select_device(request, target, devices) {
        Ok(device) => device,
        Err(result) => return result,
    };
    ResolutionResult::Plan(command_plan(
        request,
        device,
        None,
        None,
        CommandBody::PlayStation {
            station_id: station_id.into(),
        },
    ))
}

fn resolve_media(
    request: &ResolutionRequest,
    action: &MediaIntentAction,
    target: Option<&IntentTarget>,
) -> ResolutionResult {
    if let Err(error) = require_scope(request, DeviceControlScope::MediaControl) {
        return ResolutionResult::Error(error);
    }
    let body = action.command_body();
    let devices = compatible_devices(request, target, |device| {
        device.online && media_supported(&device.manifest, &body)
    });
    let device = match select_device(request, target, devices) {
        Ok(device) => device,
        Err(result) => return result,
    };
    ResolutionResult::Plan(command_plan(request, device, None, None, body))
}

fn resolve_sensors(request: &ResolutionRequest, target: Option<&IntentTarget>) -> ResolutionResult {
    if let Err(error) = require_scope(request, DeviceControlScope::EntityStateRead)
        .and_then(|_| require_scope(request, DeviceControlScope::DisplayControl))
    {
        return ResolutionResult::Error(error);
    }
    // Dashboard-backed displays (ESP32 DASH-07) advertise `sensor_grid` and keep
    // their Home cards in the server snapshot, not in manifest sensor entities.
    // They still resolve a bounded `sensor_grid` display command that opens the
    // Home tab; devices with local readable sensors keep the compatibility cards.
    let devices = compatible_devices(request, target, |device| {
        device.online && display_capable(&device.manifest, ViewKind::SensorGrid)
    });
    let device = match select_device(request, target, devices) {
        Ok(device) => device,
        Err(result) => return result,
    };
    let surface = match select_surface(request, device, target, ViewKind::SensorGrid) {
        Ok(surface) => surface,
        Err(result) => return result,
    };
    let cards = device
        .manifest
        .entities
        .iter()
        .filter(|entity| entity.domain == EntityDomain::Sensor && entity.readable)
        .map(|entity| {
            sensor_card(
                entity,
                state_for(device, &entity.entity_id),
                &request.received_at,
            )
        })
        .collect::<Vec<_>>();
    // `sensor_grid` remains the v1 wire presentation for "show sensors":
    // dashboard-capable devices open the Home tab on it, while legacy displays
    // render the bounded `items` compatibility cards (possibly empty).
    let presentation = Presentation::SensorGrid {
        title: "Sensors".into(),
        items: cards,
    };
    if presentation.validate().is_err() || !presentation_supported(&device.manifest, &presentation)
    {
        return ResolutionResult::Error(IntentError::code(IntentErrorCode::CapabilityNotSupported));
    }
    ResolutionResult::Plan(
        command_plan(
            request,
            device,
            None,
            Some(surface),
            CommandBody::Display {
                presentation: presentation.clone(),
            },
        )
        .with_presentation(presentation),
    )
}

fn resolve_sensor_query(
    request: &ResolutionRequest,
    entity_id: Option<&str>,
    target: Option<&IntentTarget>,
) -> ResolutionResult {
    if let Err(error) = require_scope(request, DeviceControlScope::EntityStateRead) {
        return ResolutionResult::Error(error);
    }
    let device_candidates = compatible_devices(request, target, |device| {
        device.online && readable_sensor_count(device) > 0
    });
    let mut candidates = Vec::new();
    for device in device_candidates {
        for entity in &device.manifest.entities {
            if entity.domain == EntityDomain::Sensor
                && entity.readable
                && entity_id.is_none_or(|id| entity.entity_id == id)
            {
                candidates.push((device, entity));
            }
        }
    }
    if candidates.is_empty() {
        return ResolutionResult::Clarification(Clarification {
            code: ClarificationCode::MissingTarget,
            device_ids: Vec::new(),
            surface_ids: Vec::new(),
        });
    }
    if candidates.len() != 1 {
        return ResolutionResult::Clarification(Clarification {
            code: ClarificationCode::AmbiguousEntity,
            device_ids: unique_device_ids(
                candidates.iter().map(|(device, _)| device.device.device_id),
            ),
            surface_ids: Vec::new(),
        });
    }
    let (device, entity) = candidates[0];
    let Some(state) = state_for(device, &entity.entity_id) else {
        return ResolutionResult::Error(IntentError::code(IntentErrorCode::StateUnavailable));
    };
    let (value, quality, freshness) = sensor_value(state, &request.received_at);
    let text = format_sensor_text(entity, &value, state.unit.as_deref(), &quality, &freshness);
    let presentation = Presentation::Text { text };
    if presentation.validate().is_err() {
        return ResolutionResult::Error(IntentError::code(IntentErrorCode::CapabilityNotSupported));
    }
    ResolutionResult::Plan(IntentPlan {
        presentation: Some(presentation),
        commands: Vec::new(),
    })
}

fn resolve_now_playing(
    request: &ResolutionRequest,
    target: Option<&IntentTarget>,
) -> ResolutionResult {
    if let Err(error) = require_scope(request, DeviceControlScope::DisplayControl) {
        return ResolutionResult::Error(error);
    }
    let devices = compatible_devices(request, target, |device| {
        device.online
            && display_capable(&device.manifest, ViewKind::NowPlaying)
            && has_role(&device.manifest, DeviceRole::Player)
    });
    let device = match select_device(request, target, devices) {
        Ok(device) => device,
        Err(result) => return result,
    };
    let surface = match select_surface(request, device, target, ViewKind::NowPlaying) {
        Ok(surface) => surface,
        Err(result) => return result,
    };
    let Some(PlaybackState {
        status,
        station_id: Some(station_id),
        ..
    }) = device
        .runtime_state
        .as_ref()
        .and_then(|state| state.playback.as_ref())
    else {
        return ResolutionResult::Error(IntentError::code(IntentErrorCode::StateUnavailable));
    };
    if status != "playing" {
        return ResolutionResult::Error(IntentError::code(IntentErrorCode::StateUnavailable));
    }
    // v1 state has no catalog title field; echoing the observed stable station ID is truthful.
    let presentation = Presentation::NowPlaying {
        station_id: station_id.clone(),
        title: station_id.clone(),
        subtitle: None,
    };
    if presentation.validate().is_err() || !presentation_supported(&device.manifest, &presentation)
    {
        return ResolutionResult::Error(IntentError::code(IntentErrorCode::CapabilityNotSupported));
    }
    ResolutionResult::Plan(
        command_plan(
            request,
            device,
            None,
            Some(surface),
            CommandBody::Display {
                presentation: presentation.clone(),
            },
        )
        .with_presentation(presentation),
    )
}
