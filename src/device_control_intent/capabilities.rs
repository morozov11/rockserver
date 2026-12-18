//! Capability, role, scope, and plan-construction helpers shared by resolver paths.

use crate::device_control::{
    CommandBody, CommandTarget, DeviceCapability, DeviceCommand, DeviceControlScope,
    DeviceManifest, DeviceRole, Presentation, Surface, ViewKind, VolumeCommand,
};

use super::model::{DirectoryDevice, IntentError, IntentErrorCode, IntentPlan, ResolutionRequest};

/// Builds one command plan for a resolved device, optional entity, optional surface, and body.
pub(super) fn command_plan(
    request: &ResolutionRequest,
    device: &DirectoryDevice,
    entity_id: Option<String>,
    surface: Option<&Surface>,
    body: CommandBody,
) -> IntentPlan {
    IntentPlan {
        presentation: None,
        commands: vec![DeviceCommand {
            command_id: request.command_id,
            target: CommandTarget {
                device_id: device.device.device_id,
                entity_id,
                surface_id: surface.map(|surface| surface.surface_id.clone()),
            },
            deadline_at: None,
            body,
        }],
    }
}

pub(super) trait WithPresentation {
    fn with_presentation(self, presentation: Presentation) -> Self;
}

impl WithPresentation for IntentPlan {
    fn with_presentation(mut self, presentation: Presentation) -> Self {
        self.presentation = Some(presentation);
        self
    }
}

/// Checks that a player manifest supports the command body derived from a media intent action.
pub(super) fn media_supported(manifest: &DeviceManifest, body: &CommandBody) -> bool {
    has_role(manifest, DeviceRole::Player)
        && match body {
            CommandBody::Playback { action } => has_capability(
                manifest,
                |capability| matches!(capability, DeviceCapability::Playback { actions } if actions.contains(action)),
            ),
            CommandBody::Volume { command } => has_capability(manifest, |capability| {
                matches!(capability, DeviceCapability::Volume { mute, .. } if match command {
                    VolumeCommand::SetMute { .. } => *mute,
                    VolumeCommand::SetLevel { .. } | VolumeCommand::Change { .. } => true,
                })
            }),
            _ => false,
        }
}

/// Checks that a display-surface device declares the requested view.
pub(super) fn display_capable(manifest: &DeviceManifest, view: ViewKind) -> bool {
    has_role(manifest, DeviceRole::DisplaySurface)
        && has_capability(
            manifest,
            |capability| matches!(capability, DeviceCapability::Display { views, .. } if views.contains(&view)),
        )
}

/// Checks the target's declared presentation limits before a plan reaches the command router.
pub(super) fn presentation_supported(
    manifest: &DeviceManifest,
    presentation: &Presentation,
) -> bool {
    has_capability(manifest, |capability| {
        matches!(capability, DeviceCapability::Display { views, max_items, max_text_length } if match presentation {
            Presentation::Text { text } => text.len() <= usize::from(*max_text_length),
            Presentation::NowPlaying { .. } => views.contains(&ViewKind::NowPlaying),
            Presentation::SensorGrid { items, .. } => views.contains(&ViewKind::SensorGrid) && items.len() <= usize::from(*max_items),
        })
    })
}

/// Checks whether a manifest advertises an exact role.
pub(super) fn has_role(manifest: &DeviceManifest, role: DeviceRole) -> bool {
    manifest.roles.contains(&role)
}

/// Checks whether any declared capability item satisfies the predicate.
pub(super) fn has_capability(
    manifest: &DeviceManifest,
    predicate: impl Fn(&DeviceCapability) -> bool,
) -> bool {
    manifest.capabilities.items.iter().any(predicate)
}

/// Verifies that the server-derived actor holds the required scope.
pub(super) fn require_scope(
    request: &ResolutionRequest,
    scope: DeviceControlScope,
) -> Result<(), IntentError> {
    request
        .actor
        .scopes
        .contains(&scope)
        .then_some(())
        .ok_or_else(|| IntentError::code(IntentErrorCode::Forbidden))
}
