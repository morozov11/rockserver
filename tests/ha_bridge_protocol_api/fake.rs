//! Deterministic in-memory [`BridgeStore`] used by the HA bridge protocol tests.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use rockserver::ha_bridge::{
    BridgePrincipal, BridgeStore, BridgeStoreError, IngestOutcome, OwnerHaRead, SensorBatch,
    WeatherBatch, credential_hash,
};
use uuid::Uuid;

#[derive(Clone)]
struct Integration {
    user_id: Uuid,
    integration_id: Uuid,
    token_hash: [u8; 32],
    sensors: HashSet<String>,
    weather_entity: String,
    revoked: bool,
    epoch: Option<Uuid>,
    revision: i64,
}

#[derive(Default)]
struct BridgeState {
    integrations: HashMap<Uuid, Integration>,
    tokens: HashMap<[u8; 32], Uuid>,
}

/// Simulated heartbeat failure for verified-start error tests.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum HeartbeatFault {
    #[default]
    None,
    Error,
    Hang,
}

/// In-memory [`BridgeStore`] fake with deterministic epochs and revision tracking.
pub struct FakeBridgeStore {
    state: Mutex<BridgeState>,
    heartbeat_fault: Mutex<HeartbeatFault>,
}

impl FakeBridgeStore {
    /// Creates a store with one active integration and deterministic sensor selection.
    pub fn new(owner: Uuid, token: &str, sensors: &[&str], weather_entity: &str) -> Arc<Self> {
        let store = Arc::new(Self {
            state: Mutex::new(BridgeState::default()),
            heartbeat_fault: Mutex::new(HeartbeatFault::None),
        });
        store.add_owner(owner, token, sensors, weather_entity);
        store
    }

    /// Configures the next heartbeat calls to fail or hang.
    pub fn set_heartbeat_fault(&self, fault: HeartbeatFault) {
        *self.heartbeat_fault.lock().unwrap() = fault;
    }

    /// Adds another active owner integration to the same store.
    pub fn add_owner(&self, owner: Uuid, token: &str, sensors: &[&str], weather_entity: &str) {
        let mut state = self.state.lock().unwrap();
        let token_hash = credential_hash(token);
        state.tokens.insert(token_hash, owner);
        state.integrations.insert(
            owner,
            Integration {
                user_id: owner,
                integration_id: Uuid::new_v4(),
                token_hash,
                sensors: sensors.iter().map(|value| (*value).to_owned()).collect(),
                weather_entity: weather_entity.to_owned(),
                revoked: false,
                epoch: None,
                revision: 0,
            },
        );
    }

    /// Invalidates the current connection epoch without changing the credential.
    pub fn rotate_epoch(&self, owner: Uuid) {
        if let Some(integration) = self.state.lock().unwrap().integrations.get_mut(&owner) {
            integration.epoch = None;
        }
    }

    /// Marks the integration revoked and clears its epoch.
    pub fn revoke_owner(&self, owner: Uuid) {
        if let Some(integration) = self.state.lock().unwrap().integrations.get_mut(&owner) {
            integration.revoked = true;
            integration.epoch = None;
        }
    }

    fn principal_for(&self, entry: &Integration, token_hash: &[u8; 32]) -> BridgePrincipal {
        BridgePrincipal {
            user_id: entry.user_id,
            integration_id: entry.integration_id,
            credential_hash: *token_hash,
            sensors: entry.sensors.clone(),
            weather_entity: entry.weather_entity.clone(),
        }
    }

    fn active_entry<'a>(
        state: &'a mut BridgeState,
        principal: &BridgePrincipal,
        epoch: Uuid,
    ) -> Option<&'a mut Integration> {
        state
            .integrations
            .get_mut(&principal.user_id)
            .filter(|entry| {
                !entry.revoked
                    && entry.token_hash == principal.credential_hash
                    && entry.epoch == Some(epoch)
            })
    }
}

#[async_trait]
impl BridgeStore for FakeBridgeStore {
    async fn provision(
        &self,
        _user_id: Uuid,
        _token_hash: &[u8; 32],
        _sensors: &[String],
        _weather_entity: &str,
    ) -> Result<bool, BridgeStoreError> {
        Ok(false)
    }

    async fn read_owner(&self, _user_id: Uuid) -> Result<OwnerHaRead, BridgeStoreError> {
        Ok(OwnerHaRead::disconnected())
    }

    async fn update_selection(
        &self,
        _user_id: Uuid,
        _sensors: &[String],
        _weather_entity: &str,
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
        let Some(entry) = state
            .tokens
            .get(token_hash)
            .and_then(|owner| state.integrations.get(owner))
        else {
            return Ok(None);
        };
        if entry.revoked {
            return Ok(None);
        }
        Ok(Some(self.principal_for(entry, token_hash)))
    }

    async fn begin(
        &self,
        principal: &BridgePrincipal,
        epoch: Uuid,
    ) -> Result<(), BridgeStoreError> {
        let mut state = self.state.lock().unwrap();
        let entry = state
            .integrations
            .get_mut(&principal.user_id)
            .filter(|entry| {
                !entry.revoked
                    && entry.integration_id == principal.integration_id
                    && entry.token_hash == principal.credential_hash
            })
            .ok_or(BridgeStoreError)?;
        entry.epoch = Some(epoch);
        entry.revision = 0;
        Ok(())
    }

    async fn sensors(
        &self,
        principal: &BridgePrincipal,
        epoch: Uuid,
        batch: SensorBatch,
        full: bool,
    ) -> Result<IngestOutcome, BridgeStoreError> {
        let mut state = self.state.lock().unwrap();
        let Some(entry) = Self::active_entry(&mut state, principal, epoch) else {
            return Ok(IngestOutcome::Stale);
        };
        if full {
            if batch.revision != 1 {
                return Ok(IngestOutcome::Stale);
            }
            entry.revision = 1;
            return Ok(IngestOutcome::Accepted);
        }
        if batch.revision == entry.revision as u64 {
            return Ok(IngestOutcome::Replay);
        }
        if batch.revision != entry.revision as u64 + 1 {
            return Ok(IngestOutcome::Stale);
        }
        entry.revision = batch.revision as i64;
        Ok(IngestOutcome::Accepted)
    }

    async fn weather(
        &self,
        principal: &BridgePrincipal,
        epoch: Uuid,
        batch: WeatherBatch,
    ) -> Result<IngestOutcome, BridgeStoreError> {
        let mut state = self.state.lock().unwrap();
        let Some(entry) = Self::active_entry(&mut state, principal, epoch) else {
            return Ok(IngestOutcome::Stale);
        };
        if batch.revision == entry.revision as u64 {
            return Ok(IngestOutcome::Replay);
        }
        if batch.revision != entry.revision as u64 + 1 {
            return Ok(IngestOutcome::Stale);
        }
        entry.revision = batch.revision as i64;
        Ok(IngestOutcome::Accepted)
    }

    async fn heartbeat(
        &self,
        principal: &BridgePrincipal,
        epoch: Uuid,
    ) -> Result<bool, BridgeStoreError> {
        let fault = *self.heartbeat_fault.lock().unwrap();
        match fault {
            HeartbeatFault::Error => return Err(BridgeStoreError),
            HeartbeatFault::Hang => std::future::pending::<()>().await,
            HeartbeatFault::None => {}
        }
        let mut state = self.state.lock().unwrap();
        Ok(Self::active_entry(&mut state, principal, epoch).is_some())
    }
}
