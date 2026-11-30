//! The `add_favorite` voice intent: account data written through the personal-data store.

use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

use crate::{
    device_control::{CommandStatus, DeviceId},
    personal_data::{CollectionChanges, FavouriteUpsert, PersonalDataError, SyncRequest},
    voice::Intent as VoiceIntent,
};

use super::super::super::state::AppState;
use super::super::protocol::VoiceStreamErrorCode;
use super::DeviceVoiceOutcome;

/// Adds the device's currently reported station to the account favourites.
///
/// Uses the same personal-data store as `POST /api/v1/sync` (the RE-15 device star and
/// RockMobile), so every client observes the same collection. The write is idempotent:
/// an already-favourited station succeeds without a second record.
pub(super) async fn execute_add_favourite(
    state: &AppState,
    principal: &crate::device_control_auth::DeviceControlPrincipal,
) -> DeviceVoiceOutcome {
    let Some(store) = state.personal_store.as_ref() else {
        return DeviceVoiceOutcome::Failed {
            code: VoiceStreamErrorCode::PersistenceUnavailable,
            message: "Favourite state is temporarily unavailable.",
        };
    };
    let target = DeviceId(principal.device_id);
    let Some(station_id) = current_station_id(state, principal.user_id, target) else {
        return DeviceVoiceOutcome::Failed {
            code: VoiceStreamErrorCode::StationNotFound,
            message: "No station is currently playing.",
        };
    };
    let is_live = |records: &[crate::personal_data::FavouriteRecord]| {
        records.iter().any(|record| {
            record.deleted_at.is_none() && record.station_id.as_deref() == Some(station_id.as_str())
        })
    };
    let snapshot = match store
        .synchronize(principal.user_id, SyncRequest::default())
        .await
    {
        Ok(outcome) => outcome,
        Err(_) => return favourite_store_failure(),
    };
    if is_live(&snapshot.favourites) {
        return DeviceVoiceOutcome::Executed {
            status: CommandStatus::Succeeded,
            intent: VoiceIntent::AddFavorite,
        };
    }
    let now_text = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .expect("RFC3339 format is valid");
    let now = crate::personal_data::Timestamp::parse(now_text).expect("server timestamp is valid");
    let upsert = FavouriteUpsert {
        record_id: Uuid::new_v4(),
        station_id: station_id.clone(),
        added_at: now.clone(),
        updated_at: now,
    };
    let request = SyncRequest {
        since_revision: snapshot.server_revision,
        favourites: CollectionChanges {
            upserts: vec![upsert],
            deletes: Vec::new(),
        },
        history: CollectionChanges::default(),
    };
    match store.synchronize(principal.user_id, request).await {
        Ok(outcome) if is_live(&outcome.favourites) => DeviceVoiceOutcome::Executed {
            status: CommandStatus::Succeeded,
            intent: VoiceIntent::AddFavorite,
        },
        Ok(_) => DeviceVoiceOutcome::Failed {
            code: VoiceStreamErrorCode::InternalError,
            message: "The favourite could not be confirmed.",
        },
        Err(PersonalDataError::FavouriteLimitExceeded) => DeviceVoiceOutcome::Failed {
            code: VoiceStreamErrorCode::FavouriteLimitExceeded,
            message: "The account favourites limit was reached.",
        },
        Err(_) => favourite_store_failure(),
    }
}

/// Reports a transient personal-data failure without echoing store internals.
fn favourite_store_failure() -> DeviceVoiceOutcome {
    DeviceVoiceOutcome::Failed {
        code: VoiceStreamErrorCode::PersistenceUnavailable,
        message: "Favourite state is temporarily unavailable.",
    }
}

/// Returns the station the device last reported as current, regardless of playback status:
/// a paused station is still the user's current station and may be favourited.
fn current_station_id(state: &AppState, user_id: Uuid, target: DeviceId) -> Option<String> {
    state
        .control_state_hub
        .device_state(user_id, target)
        .and_then(|snapshot| snapshot.state.playback)
        .and_then(|playback| playback.station_id)
        .filter(|station_id| !station_id.is_empty())
}
