//! Shared owner-scoped server reads for Home Assistant and Yandex Smart Home sources.
//!
//! Browser projections and dashboard snapshots call these functions so authorization,
//! allowlist enforcement and revocation behavior live in one place.

use async_trait::async_trait;
use std::sync::Arc;
use uuid::Uuid;

use crate::ha_bridge::{BridgeStore, BridgeStoreError, OwnerHaRead};
use crate::persistence::PostgresAccountStore;
use crate::providers::yandex_home::{YandexHomeClient, YandexHomeDevice, YandexHomeError};

/// Safe outcomes for reading one owner's linked Yandex Smart Home devices.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum YandexReadError {
    /// The account has no active Yandex Smart Home connection.
    NotConnected,
    /// The stored authorization was rejected and has been revoked; reconnection is required.
    ReconnectRequired,
    /// The account or connection store could not be read.
    StorageUnavailable,
    /// Yandex Smart Home is temporarily unreachable or returned an unusable payload.
    UpstreamUnavailable,
}

/// Owner-scoped Yandex Smart Home device source, implemented by production and test fakes.
#[async_trait]
pub trait YandexHomeSource: Send + Sync {
    /// Reads only the requested owner's linked devices and normalized numeric properties.
    async fn read_devices(&self, user_id: Uuid) -> Result<Vec<YandexHomeDevice>, YandexReadError>;
}

/// Production Yandex source backed by the account store and the configured OAuth client.
#[derive(Clone)]
pub struct OwnerYandexHomeSource {
    store: PostgresAccountStore,
    client: Arc<YandexHomeClient>,
}

impl OwnerYandexHomeSource {
    /// Binds the encrypted owner connection store to the configured read-only Yandex client.
    pub fn new(store: PostgresAccountStore, client: Arc<YandexHomeClient>) -> Self {
        Self { store, client }
    }
}

#[async_trait]
impl YandexHomeSource for OwnerYandexHomeSource {
    async fn read_devices(&self, user_id: Uuid) -> Result<Vec<YandexHomeDevice>, YandexReadError> {
        let connection = self
            .store
            .yandex_home_connection(user_id)
            .await
            .map_err(|_| YandexReadError::StorageUnavailable)?;
        let Some(connection) = connection else {
            return Err(YandexReadError::NotConnected);
        };
        match self
            .client
            .home_devices(&connection.ciphertext, &connection.nonce)
            .await
        {
            Ok(devices) => Ok(devices),
            Err(YandexHomeError::AuthorizationRejected | YandexHomeError::StoredTokenInvalid) => {
                let _ = self.store.revoke_yandex_home_connection(user_id).await;
                Err(YandexReadError::ReconnectRequired)
            }
            Err(_) => Err(YandexReadError::UpstreamUnavailable),
        }
    }
}

/// Reads the owner's shared HA projection, enforcing the server-side owner boundary in storage.
pub async fn read_ha_owner(
    store: &dyn BridgeStore,
    user_id: Uuid,
) -> Result<OwnerHaRead, BridgeStoreError> {
    store.read_owner(user_id).await
}

/// Reads only the owner's linked Yandex Smart Home devices through the shared source contract.
pub async fn read_yandex_devices(
    source: &dyn YandexHomeSource,
    user_id: Uuid,
) -> Result<Vec<YandexHomeDevice>, YandexReadError> {
    source.read_devices(user_id).await
}
