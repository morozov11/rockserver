//! Service-wide recording tap wiring and per-connection worker spawning.

use std::{sync::Arc, time::Duration};

use tokio::sync::mpsc;
use uuid::Uuid;

use crate::{ha_bridge::BridgeStore, metrics::Registry, recording::RecordingStore};

use super::super::{RecordingBridgeHub, RecordingCapabilities};
use super::{
    types::{DEFAULT_TAP_QUEUE_CAPACITY, RecordingTap, TapShared},
    worker::RecordingWorker,
};

/// Default bounded interval for re-reading the owner's `record_tracks` setting on a live
/// relay connection. This avoids per-chunk/per-title database reads.
pub(crate) const DEFAULT_SETTINGS_POLL_INTERVAL: Duration = Duration::from_secs(2);

/// Shared service dependencies for the process-configured recording tap.
pub(super) struct ServiceDeps {
    pub(super) bridge_store: Arc<dyn BridgeStore>,
    pub(super) recording_store: Arc<dyn RecordingStore>,
    pub(super) hub: RecordingBridgeHub,
    pub(super) metrics: Arc<Registry>,
    pub(super) poll_interval: Duration,
    pub(super) tap_capacity: usize,
}

impl ServiceDeps {
    /// Reads the owner's effective recording state: bridge online, setting enabled, and
    /// current active capabilities. Returns `None` when recording must stay inactive.
    pub(super) async fn effective_capabilities(
        &self,
        user_id: Uuid,
    ) -> Option<RecordingCapabilities> {
        if !self.hub.is_online(user_id) {
            return None;
        }
        let enabled = match tokio::time::timeout(
            self.hub.timeouts().settings_read,
            self.recording_store.record_tracks_enabled(user_id),
        )
        .await
        {
            Ok(Ok(enabled)) => enabled,
            Ok(Err(_)) => {
                super::telemetry::settings_error(&self.metrics, "store_error");
                false
            }
            Err(_) => {
                super::telemetry::settings_error(&self.metrics, "timeout");
                false
            }
        };
        if !enabled {
            return None;
        }
        self.hub.active_capabilities(user_id)
    }
}

/// Cloneable application service that opens a bounded recording tap for eligible relay sessions.
#[derive(Clone)]
pub(crate) struct RecordingService {
    deps: Option<Arc<ServiceDeps>>,
}

impl RecordingService {
    /// Builds the service when both durable stores are configured; otherwise it is a no-op.
    pub(crate) fn new(
        bridge_store: Option<Arc<dyn BridgeStore>>,
        recording_store: Option<Arc<dyn RecordingStore>>,
        hub: RecordingBridgeHub,
        metrics: Arc<Registry>,
        poll_interval: Duration,
    ) -> Self {
        let deps = match (bridge_store, recording_store) {
            (Some(bridge_store), Some(recording_store)) => Some(Arc::new(ServiceDeps {
                bridge_store,
                recording_store,
                hub,
                metrics,
                poll_interval: if poll_interval.is_zero() {
                    DEFAULT_SETTINGS_POLL_INTERVAL
                } else {
                    poll_interval
                },
                tap_capacity: DEFAULT_TAP_QUEUE_CAPACITY,
            })),
            _ => None,
        };
        Self { deps }
    }

    /// Spawns one bounded recording worker/tap for an authenticated relay session.
    ///
    /// The tap starts in an optimistic active state only when the owner's bridge is already
    /// online; the worker confirms the persisted setting before creating any recorder. When
    /// no recording infrastructure is wired, returns `None` and relay behavior is unchanged.
    pub(crate) fn open_session(&self, user_id: Uuid, station_id: String) -> Option<RecordingTap> {
        let deps = Arc::clone(self.deps.as_ref()?);
        let initially_online = deps.hub.is_online(user_id);
        let shared = Arc::new(TapShared::new(initially_online));
        let (sender, receiver) = mpsc::channel(deps.tap_capacity.max(1));
        let tap = RecordingTap::new(sender, Arc::clone(&shared));
        let worker = RecordingWorker::new(
            Arc::clone(&deps),
            user_id,
            station_id,
            Arc::clone(&shared),
            receiver,
        );
        tokio::spawn(worker.run());
        Some(tap)
    }
}
