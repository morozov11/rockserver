//! Owner-scoped dashboard read service composing shared HA and Yandex reads.

use std::sync::Arc;

use time::OffsetDateTime;
use uuid::Uuid;

use crate::dashboard::builder::{HaReadState, YandexReadState, build_snapshot};
use crate::dashboard::config::DashboardConfig;
use crate::dashboard::model::DashboardSnapshot;
use crate::ha_bridge::BridgeStore;
use crate::integration_reads::{YandexHomeSource, read_ha_owner, read_yandex_devices};

/// Composes the shared owner-scoped reads and normalizes one bounded dashboard snapshot.
#[derive(Clone)]
pub struct DashboardService {
    ha_bridge: Option<Arc<dyn BridgeStore>>,
    yandex: Option<Arc<dyn YandexHomeSource>>,
    config: DashboardConfig,
}

impl DashboardService {
    /// Creates a service over optional production dependencies and server configuration.
    pub fn new(
        ha_bridge: Option<Arc<dyn BridgeStore>>,
        yandex: Option<Arc<dyn YandexHomeSource>>,
        config: DashboardConfig,
    ) -> Self {
        Self {
            ha_bridge,
            yandex,
            config,
        }
    }

    /// Builds a snapshot for the owner using the current server clock.
    pub async fn snapshot(&self, owner: Uuid) -> DashboardSnapshot {
        self.snapshot_at(owner, OffsetDateTime::now_utc()).await
    }

    /// Builds a snapshot for the owner with a fixed clock for deterministic tests.
    pub async fn snapshot_at(&self, owner: Uuid, now: OffsetDateTime) -> DashboardSnapshot {
        let ha = match &self.ha_bridge {
            Some(store) => match read_ha_owner(store.as_ref(), owner).await {
                Ok(read) => HaReadState::Read(Box::new(read)),
                Err(_) => HaReadState::Unavailable,
            },
            None => HaReadState::Unavailable,
        };
        let yandex = match &self.yandex {
            Some(source) => match read_yandex_devices(source.as_ref(), owner).await {
                Ok(devices) => YandexReadState::Devices(devices),
                Err(error) => YandexReadState::from(error),
            },
            None => YandexReadState::NotConfigured,
        };
        build_snapshot(ha, yandex, &self.config, now)
    }
}
