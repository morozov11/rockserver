//! Deterministic in-memory track-recording store for unit and state-machine tests.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard},
};

use async_trait::async_trait;
use time::OffsetDateTime;
use uuid::Uuid;

use super::domain::{
    NewTrackRecording, RecordingError, RecordingOutcome, RecordingStore, TrackRecording,
    TrackRecordingListItem,
};
use super::validation::{validate_recording_read_window, validate_station_id};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum AccountStatus {
    Active,
    Deleted,
}

#[derive(Clone)]
struct IntegrationState {
    active: bool,
    record_tracks: bool,
}

#[derive(Default)]
struct State {
    accounts: BTreeMap<Uuid, AccountStatus>,
    integrations: BTreeMap<Uuid, IntegrationState>,
    recordings: BTreeMap<Uuid, TrackRecording>,
    station_names: BTreeMap<String, String>,
}

impl State {
    fn active_user(&self, user_id: Uuid) -> bool {
        self.accounts.get(&user_id) == Some(&AccountStatus::Active)
    }
}

/// Cloneable deterministic [`RecordingStore`] mirroring the PostgreSQL semantics in memory.
#[derive(Clone, Default)]
pub struct InMemoryRecordingStore {
    state: Arc<Mutex<State>>,
}

impl InMemoryRecordingStore {
    /// Creates an empty in-memory store.
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .expect("recording state mutex is not poisoned")
    }

    /// Creates one active synthetic account; repeated calls keep its existing status.
    pub fn create_user(&self, user_id: Uuid) {
        self.lock()
            .accounts
            .entry(user_id)
            .or_insert(AccountStatus::Active);
    }

    /// Activates an owner integration with the default disabled recording setting.
    ///
    /// Requires an active account created with [`Self::create_user`]; re-provisioning an
    /// existing or revoked integration resets the setting to `false`, matching
    /// [`crate::ha_bridge::BridgeStore::provision`] in PostgreSQL.
    pub fn provision_integration(&self, user_id: Uuid) {
        let mut state = self.lock();
        if !state.active_user(user_id) {
            return;
        }
        state.integrations.insert(
            user_id,
            IntegrationState {
                active: true,
                record_tracks: false,
            },
        );
    }

    /// Revokes an owner integration, hiding its recording setting until re-provisioned.
    pub fn revoke_integration(&self, user_id: Uuid) {
        let mut state = self.lock();
        if let Some(integration) = state.integrations.get_mut(&user_id) {
            integration.active = false;
        }
    }

    /// Sets the catalog name exposed for one station in recording list results.
    pub fn set_station_name(&self, station_id: impl Into<String>, name: impl Into<String>) {
        self.lock()
            .station_names
            .insert(station_id.into(), name.into());
    }

    /// Soft-deletes an active account without cascading rows, matching PostgreSQL
    /// `PostgresAccountStore::delete_account`.
    ///
    /// Existing recording metadata remains readable (the PostgreSQL list query does not
    /// filter account status), while settings reads/updates and new inserts are rejected.
    pub fn delete_account(&self, user_id: Uuid) {
        let mut state = self.lock();
        if let Some(status) = state.accounts.get_mut(&user_id)
            && *status == AccountStatus::Active
        {
            *status = AccountStatus::Deleted;
        }
    }

    /// Simulates account hard deletion cascades and blocks late writes for that account.
    pub fn delete_user(&self, user_id: Uuid) {
        let mut state = self.lock();
        state.accounts.remove(&user_id);
        state.integrations.remove(&user_id);
        state
            .recordings
            .retain(|_, recording| recording.user_id != user_id);
    }

    /// Returns a snapshot of all stored recordings ordered by identifier.
    pub fn recordings(&self) -> Vec<TrackRecording> {
        self.lock().recordings.values().cloned().collect()
    }
}

#[async_trait]
impl RecordingStore for InMemoryRecordingStore {
    async fn record_tracks_enabled(&self, user_id: Uuid) -> Result<bool, RecordingError> {
        let state = self.lock();
        if !state.active_user(user_id) {
            return Ok(false);
        }
        Ok(state
            .integrations
            .get(&user_id)
            .is_some_and(|integration| integration.active && integration.record_tracks))
    }

    async fn set_record_tracks_enabled(
        &self,
        user_id: Uuid,
        enabled: bool,
    ) -> Result<bool, RecordingError> {
        let mut state = self.lock();
        if !state.active_user(user_id) {
            return Ok(false);
        }
        let Some(integration) = state.integrations.get_mut(&user_id) else {
            return Ok(false);
        };
        if !integration.active {
            return Ok(false);
        }
        integration.record_tracks = enabled;
        Ok(true)
    }

    async fn insert_recording(
        &self,
        recording: NewTrackRecording,
    ) -> Result<RecordingOutcome, RecordingError> {
        recording.validate()?;
        let mut state = self.lock();
        if !state.active_user(recording.user_id) || state.recordings.contains_key(&recording.id) {
            return Ok(RecordingOutcome::Ignored);
        }
        let NewTrackRecording {
            id,
            user_id,
            station_id,
            raw_title,
            artist,
            title,
            storage_mode,
            source_codec,
            output_format,
            bitrate_bps,
            started_at,
            ended_at,
            duration_ms,
            byte_size,
            sha256,
            relative_path,
        } = recording;
        state.recordings.insert(
            id,
            TrackRecording {
                id,
                user_id,
                station_id,
                raw_title,
                artist,
                title,
                storage_mode,
                source_codec,
                output_format,
                bitrate_bps,
                started_at,
                ended_at,
                duration_ms,
                byte_size,
                sha256,
                relative_path,
                created_at: OffsetDateTime::now_utc(),
            },
        );
        Ok(RecordingOutcome::Inserted)
    }

    async fn list_recordings_for_user(
        &self,
        user_id: Uuid,
        station_id: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<TrackRecordingListItem>, RecordingError> {
        validate_recording_read_window(limit, offset)?;
        if let Some(station_id) = station_id {
            validate_station_id(station_id)?;
        }
        let state = self.lock();
        let mut rows: Vec<TrackRecordingListItem> = state
            .recordings
            .values()
            .filter(|recording| recording.user_id == user_id)
            .filter(|recording| station_id.is_none_or(|filter| recording.station_id == filter))
            .map(|recording| TrackRecordingListItem {
                id: recording.id,
                station_id: recording.station_id.clone(),
                station_name: state.station_names.get(&recording.station_id).cloned(),
                raw_title: recording.raw_title.clone(),
                artist: recording.artist.clone(),
                title: recording.title.clone(),
                storage_mode: recording.storage_mode,
                source_codec: recording.source_codec,
                output_format: recording.output_format,
                bitrate_bps: recording.bitrate_bps,
                started_at: recording.started_at,
                duration_ms: recording.duration_ms,
                byte_size: recording.byte_size,
                relative_path: recording.relative_path.clone(),
            })
            .collect();
        rows.sort_by(|left, right| {
            right
                .started_at
                .cmp(&left.started_at)
                .then_with(|| right.id.cmp(&left.id))
        });
        Ok(rows.into_iter().skip(offset).take(limit).collect())
    }
}
