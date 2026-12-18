//! Translation of classified voice intents into the device-control intent and error vocabularies.

use uuid::Uuid;

use crate::{
    device_control::DeviceId,
    device_control_intent::{IntentErrorCode, IntentTarget, MediaIntentAction, UserIntent},
    voice::{Intent as VoiceIntent, VoiceCommand},
};

use super::super::protocol::VoiceStreamErrorCode;

/// Maps one classified control intent onto the media command vocabulary.
///
/// Search (`play_radio`) and favourites (`add_favorite`) never reach this mapping:
/// their dedicated terminal flows run earlier in `finish_device_voice`. The arms
/// for them below are a defensive fallback that keeps the match exhaustive.
pub(super) fn device_user_intent(
    command: &VoiceCommand,
    device_id: Uuid,
) -> Result<UserIntent, (VoiceStreamErrorCode, &'static str)> {
    let target = Some(IntentTarget {
        device_id: Some(DeviceId(device_id)),
        surface_id: None,
        area_id: None,
    });
    match command.intent {
        VoiceIntent::Stop => Ok(UserIntent::Media {
            action: MediaIntentAction::Stop,
            target,
        }),
        VoiceIntent::Resume => Ok(UserIntent::Media {
            action: MediaIntentAction::Play,
            target,
        }),
        VoiceIntent::NextStation => Ok(UserIntent::Media {
            action: MediaIntentAction::Next,
            target,
        }),
        VoiceIntent::PreviousStation => Ok(UserIntent::Media {
            action: MediaIntentAction::Previous,
            target,
        }),
        VoiceIntent::VolumeChange => match command.volume_delta {
            Some(delta) => Ok(UserIntent::Media {
                action: MediaIntentAction::ChangeVolume { delta },
                target,
            }),
            None => Err((
                VoiceStreamErrorCode::InvalidPayload,
                "The volume command is invalid.",
            )),
        },
        VoiceIntent::SetVolume => match command.volume_level {
            Some(level) => Ok(UserIntent::Media {
                action: MediaIntentAction::SetVolume { level },
                target,
            }),
            None => Err((
                VoiceStreamErrorCode::InvalidPayload,
                "The volume command is invalid.",
            )),
        },
        VoiceIntent::ShowSensors => Ok(UserIntent::ShowSensors { target }),
        VoiceIntent::PlayRadio | VoiceIntent::AddFavorite | VoiceIntent::Unknown => Err((
            VoiceStreamErrorCode::UnsupportedIntent,
            "This voice intent is not supported.",
        )),
    }
}

pub(super) fn map_intent_error(code: IntentErrorCode) -> (VoiceStreamErrorCode, &'static str) {
    match code {
        IntentErrorCode::TargetOffline => (
            VoiceStreamErrorCode::TargetOffline,
            "The target device is offline.",
        ),
        IntentErrorCode::CapabilityNotSupported => (
            VoiceStreamErrorCode::CapabilityNotSupported,
            "The target does not support this command.",
        ),
        IntentErrorCode::Forbidden => (
            VoiceStreamErrorCode::Forbidden,
            "The voice command is not permitted.",
        ),
        IntentErrorCode::InvalidIntent => (
            VoiceStreamErrorCode::InvalidPayload,
            "The voice command is invalid.",
        ),
        IntentErrorCode::StateUnavailable | IntentErrorCode::UnsupportedSelector => (
            VoiceStreamErrorCode::UnsupportedIntent,
            "This voice intent is not supported.",
        ),
    }
}

pub(super) fn map_command_error(code: &str) -> (VoiceStreamErrorCode, &'static str) {
    match code {
        "target_offline" => (
            VoiceStreamErrorCode::TargetOffline,
            "The target device is offline.",
        ),
        "capability_not_supported" => (
            VoiceStreamErrorCode::CapabilityNotSupported,
            "The target does not support this command.",
        ),
        "forbidden" => (
            VoiceStreamErrorCode::Forbidden,
            "The voice command is not permitted.",
        ),
        "invalid_payload" => (
            VoiceStreamErrorCode::InvalidPayload,
            "The device command is invalid.",
        ),
        "command_timeout" => (
            VoiceStreamErrorCode::CommandTimeout,
            "The device command timed out.",
        ),
        "duplicate_command" => (
            VoiceStreamErrorCode::DuplicateCommand,
            "The device command could not be admitted.",
        ),
        "too_many_in_flight" => (VoiceStreamErrorCode::TooManyInFlight, "The device is busy."),
        "persistence_unavailable" => (
            VoiceStreamErrorCode::PersistenceUnavailable,
            "Voice command state is temporarily unavailable.",
        ),
        _ => (
            VoiceStreamErrorCode::InternalError,
            "The voice command could not be executed.",
        ),
    }
}
