//! Shared dashboard service composition for browser, device HTTP, and control-socket reads.

use std::sync::Arc;

use uuid::Uuid;

use crate::{
    dashboard::{DashboardService, DeviceDashboardSnapshot, snapshot_etag},
    integration_reads::{OwnerYandexHomeSource, YandexHomeSource},
};

use super::super::state::AppState;

/// Composes the shared owner-scoped dashboard service from configured integrations.
pub(super) fn dashboard_service(state: &AppState) -> DashboardService {
    let yandex = state
        .yandex_home
        .as_ref()
        .zip(state.account_store.as_ref())
        .map(|(client, accounts)| {
            Arc::new(OwnerYandexHomeSource::new(
                accounts.clone(),
                Arc::clone(client),
            )) as Arc<dyn YandexHomeSource>
        });
    DashboardService::new(
        state.ha_bridge.clone(),
        yandex,
        state.dashboard_config.clone(),
    )
}

/// Builds one owner's revisioned and ETag-tagged device snapshot from shared reads.
pub(in crate::http) async fn current_device_snapshot(
    state: &AppState,
    owner: Uuid,
) -> DeviceDashboardSnapshot {
    let snapshot = dashboard_service(state).snapshot(owner).await;
    let etag = snapshot_etag(&snapshot);
    let revision = state.dashboard_revisions.observe(owner, &etag);
    DeviceDashboardSnapshot {
        revision,
        etag,
        snapshot,
    }
}
