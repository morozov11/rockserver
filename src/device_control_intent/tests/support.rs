//! Shared deterministic fixtures for device-control intent resolver tests.

use serde_json::json;
use uuid::Uuid;

use crate::device_control::{
    ActuatorAction, CommandId, Device, DeviceCapabilities, DeviceCapability, DeviceControlScope,
    DeviceId, DeviceManifest, DeviceRole, DeviceRuntimeState, Entity, EntityDomain, EntityState,
    Freshness, PlaybackState, Quality, Surface, SurfaceKind, Timestamp, ViewKind,
};
use crate::device_control_intent::{
    DirectoryDevice, DirectoryProjection, ResolutionActor, ResolutionContext, ResolutionRequest,
};

/// Fixed receipt time used by every fixture request and state observation.
pub(super) fn timestamp() -> Timestamp {
    Timestamp::parse("2026-09-03T12:00:00Z").unwrap()
}

/// Actor holding every device-control scope required by the test intents.
pub(super) fn actor(user_id: Uuid) -> ResolutionActor {
    ResolutionActor {
        user_id,
        scopes: vec![
            DeviceControlScope::DirectoryRead,
            DeviceControlScope::EntityStateRead,
            DeviceControlScope::MediaControl,
            DeviceControlScope::DisplayControl,
            DeviceControlScope::ActuatorControl,
        ],
    }
}

/// Builds a readable sensor entity with a class-dependent unit.
pub(super) fn sensor(id: &str, class: &str, label: &str) -> Entity {
    Entity {
        entity_id: id.into(),
        domain: EntityDomain::Sensor,
        device_class: class.into(),
        label: label.into(),
        readable: true,
        controllable: false,
        unit: Some(if class == "temperature" {
            "°C".into()
        } else {
            "%".into()
        }),
        stale_after_seconds: 60,
        allowed_commands: Vec::new(),
        minimum: None,
        maximum: None,
        step: None,
    }
}

/// Builds the default directory device with sensor, player, display, and actuator support.
pub(super) fn device(id: DeviceId, online: bool, sensor_count: usize) -> DirectoryDevice {
    let entities = sensor_entities(sensor_count);
    let states = entity_states(&entities);
    DirectoryDevice {
        device: Device {
            device_id: id,
            display_name: "Device".into(),
            device_type: "test".into(),
        },
        manifest: manifest(entities),
        online,
        runtime_state: Some(playing_runtime_state()),
        entity_states: states,
    }
}

fn sensor_entities(sensor_count: usize) -> Vec<Entity> {
    let mut entities = Vec::new();
    if sensor_count > 0 {
        entities.push(sensor("sensor.temperature", "temperature", "Temperature"));
    }
    if sensor_count > 1 {
        entities.push(sensor("sensor.humidity", "humidity", "Humidity"));
    }
    entities
}

fn entity_states(entities: &[Entity]) -> Vec<EntityState> {
    entities
        .iter()
        .enumerate()
        .map(|(index, entity)| EntityState {
            entity_id: entity.entity_id.clone(),
            entity_revision: 1,
            value: if index == 0 { json!(21.5) } else { json!(48) },
            unit: entity.unit.clone(),
            quality: Quality::Ok,
            freshness: Some(Freshness::Fresh),
            observed_at: timestamp(),
            received_at: Some(timestamp()),
            stale_after: Timestamp::parse("2026-09-03T12:01:00Z").unwrap(),
        })
        .collect()
}

fn manifest(entities: Vec<Entity>) -> DeviceManifest {
    DeviceManifest {
        manifest_revision: 1,
        roles: vec![
            DeviceRole::Player,
            DeviceRole::DisplaySurface,
            DeviceRole::SensorSource,
            DeviceRole::Actuator,
        ],
        capabilities: DeviceCapabilities {
            revision: 1,
            items: vec![
                DeviceCapability::Playback {
                    actions: vec![
                        "play".into(),
                        "pause".into(),
                        "stop".into(),
                        "next".into(),
                        "previous".into(),
                    ],
                },
                DeviceCapability::Station {
                    sources: vec!["rockserver_catalog".into()],
                },
                DeviceCapability::Volume {
                    step: 1,
                    mute: true,
                },
                DeviceCapability::Display {
                    views: vec![ViewKind::Text, ViewKind::NowPlaying, ViewKind::SensorGrid],
                    max_items: 8,
                    max_text_length: 128,
                },
                DeviceCapability::Actuator {
                    commands: vec![ActuatorAction::TurnOn],
                },
            ],
        },
        entities,
        surfaces: vec![Surface {
            surface_id: "display.main".into(),
            kind: SurfaceKind::Display,
            label: "Main".into(),
            views: vec![ViewKind::Text, ViewKind::NowPlaying, ViewKind::SensorGrid],
        }],
    }
}

fn playing_runtime_state() -> DeviceRuntimeState {
    DeviceRuntimeState {
        playback: Some(PlaybackState {
            status: "playing".into(),
            station_id: Some("station.rock".into()),
            track_title: None,
        }),
        volume: None,
        display: None,
    }
}

/// Builds an owner-matched resolution request around the supplied directory devices.
pub(super) fn request(devices: Vec<DirectoryDevice>) -> ResolutionRequest {
    let user = Uuid::new_v4();
    ResolutionRequest {
        actor: actor(user),
        directory: DirectoryProjection {
            owner_id: user,
            devices,
        },
        command_id: CommandId(Uuid::new_v4()),
        received_at: timestamp(),
        context: ResolutionContext::default(),
    }
}
