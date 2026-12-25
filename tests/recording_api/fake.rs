//! Deterministic resolver and storage fakes for recording HTTP tests.

#![allow(dead_code)]

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use rockserver::{
    auth::{BrowserSessionResolver, SecretHash},
    ha_bridge::{
        BridgePrincipal, BridgeStore, BridgeStoreError, IngestOutcome, OwnerHaRead, SensorBatch,
        WeatherBatch, credential_hash,
    },
    recording::{
        NewTrackRecording, RecordingError, RecordingOutcome, RecordingStore, TrackRecordingListItem,
    },
};
use uuid::Uuid;

use super::common::{
    COOKIE_A, COOKIE_B, CSRF_A, CSRF_B, HA_TOKEN_A, HA_TOKEN_B, OWNER_A, OWNER_B, hash,
};

#[derive(Default)]
pub struct FakeBrowserResolver {
    pub fail_reads: bool,
    pub fail_mutations: bool,
}

pub fn resolver() -> Arc<FakeBrowserResolver> {
    Arc::new(FakeBrowserResolver::default())
}

#[async_trait]
impl BrowserSessionResolver for FakeBrowserResolver {
    async fn resolve_browser_session_user(
        &self,
        session_token_hash: &SecretHash,
    ) -> Result<Option<Uuid>, ()> {
        if self.fail_reads {
            return Err(());
        }
        if session_token_hash == &hash(COOKIE_A) {
            Ok(Some(OWNER_A))
        } else if session_token_hash == &hash(COOKIE_B) {
            Ok(Some(OWNER_B))
        } else {
            Ok(None)
        }
    }

    async fn resolve_browser_mutation_user(
        &self,
        session_token_hash: &SecretHash,
        csrf_token_hash: &SecretHash,
    ) -> Result<Option<Uuid>, ()> {
        if self.fail_mutations {
            return Err(());
        }
        if session_token_hash == &hash(COOKIE_A) && csrf_token_hash == &hash(CSRF_A) {
            Ok(Some(OWNER_A))
        } else if session_token_hash == &hash(COOKIE_B) && csrf_token_hash == &hash(CSRF_B) {
            Ok(Some(OWNER_B))
        } else {
            Ok(None)
        }
    }
}

/// Failing recording store that maps every operation to the opaque domain failure.
pub struct FailingRecordingStore;

#[async_trait]
impl RecordingStore for FailingRecordingStore {
    async fn record_tracks_enabled(&self, _: Uuid) -> Result<bool, RecordingError> {
        Err(RecordingError::Database)
    }

    async fn set_record_tracks_enabled(&self, _: Uuid, _: bool) -> Result<bool, RecordingError> {
        Err(RecordingError::Database)
    }

    async fn insert_recording(
        &self,
        _: NewTrackRecording,
    ) -> Result<RecordingOutcome, RecordingError> {
        Err(RecordingError::Database)
    }

    async fn list_recordings_for_user(
        &self,
        _: Uuid,
        _: Option<&str>,
        _: usize,
        _: usize,
    ) -> Result<Vec<TrackRecordingListItem>, RecordingError> {
        Err(RecordingError::Database)
    }
}

/// Recording store whose setting read never completes, to exercise bounded overview reads.
pub struct HangingRecordingStore;

#[async_trait]
impl RecordingStore for HangingRecordingStore {
    async fn record_tracks_enabled(&self, _: Uuid) -> Result<bool, RecordingError> {
        std::future::pending().await
    }

    async fn set_record_tracks_enabled(&self, _: Uuid, _: bool) -> Result<bool, RecordingError> {
        Err(RecordingError::Database)
    }

    async fn insert_recording(
        &self,
        _: NewTrackRecording,
    ) -> Result<RecordingOutcome, RecordingError> {
        Err(RecordingError::Database)
    }

    async fn list_recordings_for_user(
        &self,
        _: Uuid,
        _: Option<&str>,
        _: usize,
        _: usize,
    ) -> Result<Vec<TrackRecordingListItem>, RecordingError> {
        Err(RecordingError::Database)
    }
}

struct Integration {
    user_id: Uuid,
    integration_id: Uuid,
    token_hash: [u8; 32],
    sensors: HashSet<String>,
    weather_entity: String,
    revoked: bool,
    epoch: Option<Uuid>,
    online: bool,
}

#[derive(Default)]
struct BridgeState {
    integrations: HashMap<Uuid, Integration>,
    tokens: HashMap<[u8; 32], Uuid>,
    fail_read: bool,
}

/// Deterministic [`BridgeStore`] fake with controllable connection state and read failures.
#[derive(Default)]
pub struct FakeBridgeStore {
    state: Mutex<BridgeState>,
}

impl FakeBridgeStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_owner(
        &self,
        user_id: Uuid,
        token: &str,
        sensors: &[&str],
        weather_entity: &str,
        online: bool,
    ) {
        let token_hash = credential_hash(token);
        let mut state = self.state.lock().unwrap();
        state.tokens.insert(token_hash, user_id);
        state.integrations.insert(
            user_id,
            Integration {
                user_id,
                integration_id: Uuid::new_v4(),
                token_hash,
                sensors: sensors.iter().map(|value| (*value).to_owned()).collect(),
                weather_entity: weather_entity.to_owned(),
                revoked: false,
                epoch: None,
                online,
            },
        );
    }

    pub fn set_online(&self, user_id: Uuid, online: bool) {
        if let Some(entry) = self.state.lock().unwrap().integrations.get_mut(&user_id) {
            entry.online = online;
        }
    }

    pub fn revoke_owner(&self, user_id: Uuid) {
        if let Some(entry) = self.state.lock().unwrap().integrations.get_mut(&user_id) {
            entry.revoked = true;
            entry.epoch = None;
            entry.online = false;
        }
    }

    pub fn set_fail_read(&self, fail: bool) {
        self.state.lock().unwrap().fail_read = fail;
    }

    fn active<'a>(state: &'a BridgeState, principal: &BridgePrincipal) -> Option<&'a Integration> {
        state.integrations.get(&principal.user_id).filter(|entry| {
            !entry.revoked
                && entry.integration_id == principal.integration_id
                && entry.token_hash == principal.credential_hash
        })
    }
}

/// Creates a bridge fake with active owner A/B integrations and distinct HA tokens.
pub fn active_bridge() -> Arc<FakeBridgeStore> {
    let bridge = Arc::new(FakeBridgeStore::new());
    bridge.add_owner(
        OWNER_A,
        HA_TOKEN_A,
        &["sensor.room_temperature"],
        "weather.home",
        true,
    );
    bridge.add_owner(
        OWNER_B,
        HA_TOKEN_B,
        &["sensor.room_temperature"],
        "weather.home",
        false,
    );
    bridge
}

#[async_trait]
impl BridgeStore for FakeBridgeStore {
    async fn provision(
        &self,
        _: Uuid,
        _: &[u8; 32],
        _: &[String],
        _: &str,
    ) -> Result<bool, BridgeStoreError> {
        Ok(false)
    }

    async fn read_owner(&self, user_id: Uuid) -> Result<OwnerHaRead, BridgeStoreError> {
        let state = self.state.lock().unwrap();
        if state.fail_read {
            return Err(BridgeStoreError);
        }
        let Some(entry) = state.integrations.get(&user_id) else {
            return Ok(OwnerHaRead::disconnected());
        };
        if entry.revoked {
            return Ok(OwnerHaRead::disconnected());
        }
        let mut allowed: Vec<String> = entry.sensors.iter().cloned().collect();
        allowed.sort();
        Ok(OwnerHaRead {
            connected: true,
            online: entry.online,
            allowed_sensors: allowed,
            weather_entity: Some(entry.weather_entity.clone()),
            sensors: Vec::new(),
            weather: None,
        })
    }

    async fn update_selection(
        &self,
        _: Uuid,
        _: &[String],
        _: &str,
    ) -> Result<bool, BridgeStoreError> {
        Ok(false)
    }

    async fn revoke(&self, user_id: Uuid) -> Result<(), BridgeStoreError> {
        self.revoke_owner(user_id);
        Ok(())
    }

    async fn authenticate(
        &self,
        token_hash: &[u8; 32],
    ) -> Result<Option<BridgePrincipal>, BridgeStoreError> {
        let state = self.state.lock().unwrap();
        let Some(owner) = state.tokens.get(token_hash) else {
            return Ok(None);
        };
        let Some(entry) = state.integrations.get(owner) else {
            return Ok(None);
        };
        if entry.revoked || entry.token_hash != *token_hash {
            return Ok(None);
        }
        Ok(Some(BridgePrincipal {
            user_id: entry.user_id,
            integration_id: entry.integration_id,
            credential_hash: *token_hash,
            sensors: entry.sensors.clone(),
            weather_entity: entry.weather_entity.clone(),
        }))
    }

    async fn begin(
        &self,
        principal: &BridgePrincipal,
        epoch: Uuid,
    ) -> Result<(), BridgeStoreError> {
        let mut state = self.state.lock().unwrap();
        let Some(entry) = state.integrations.get_mut(&principal.user_id) else {
            return Err(BridgeStoreError);
        };
        if entry.revoked
            || entry.integration_id != principal.integration_id
            || entry.token_hash != principal.credential_hash
        {
            return Err(BridgeStoreError);
        }
        entry.epoch = Some(epoch);
        Ok(())
    }

    async fn sensors(
        &self,
        principal: &BridgePrincipal,
        epoch: Uuid,
        _: SensorBatch,
        _: bool,
    ) -> Result<IngestOutcome, BridgeStoreError> {
        let state = self.state.lock().unwrap();
        Ok(
            if Self::active(&state, principal).is_some_and(|entry| entry.epoch == Some(epoch)) {
                IngestOutcome::Accepted
            } else {
                IngestOutcome::Stale
            },
        )
    }

    async fn weather(
        &self,
        principal: &BridgePrincipal,
        epoch: Uuid,
        _: WeatherBatch,
    ) -> Result<IngestOutcome, BridgeStoreError> {
        let state = self.state.lock().unwrap();
        Ok(
            if Self::active(&state, principal).is_some_and(|entry| entry.epoch == Some(epoch)) {
                IngestOutcome::Accepted
            } else {
                IngestOutcome::Stale
            },
        )
    }

    async fn heartbeat(
        &self,
        principal: &BridgePrincipal,
        epoch: Uuid,
    ) -> Result<bool, BridgeStoreError> {
        let state = self.state.lock().unwrap();
        Ok(Self::active(&state, principal).is_some_and(|entry| entry.epoch == Some(epoch)))
    }
}
