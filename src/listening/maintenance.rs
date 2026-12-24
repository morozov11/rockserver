//! Periodic maintenance sweeper for stuck listening sessions.

use std::{sync::Arc, time::Duration};

use time::OffsetDateTime;
use tokio::task::JoinHandle;

use super::domain::{ListeningStore, SESSION_IDLE_TIMEOUT_SECONDS};

/// Interval between interrupted-session sweeps.
pub const SWEEP_INTERVAL: Duration = Duration::from_secs(60);

/// Result counts of one maintenance cycle, safe to log.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct MaintenanceReport {
    /// Active sessions closed as `server_interrupted`.
    pub interrupted_sessions: u64,
    /// Open title observations closed by the interrupted-session sweep.
    pub closed_observations: u64,
}

/// Runs one stuck-session sweep at `now`; listening history is never purged automatically.
pub async fn run_maintenance_once(
    store: &dyn ListeningStore,
    now: OffsetDateTime,
) -> MaintenanceReport {
    let mut report = MaintenanceReport::default();
    let stale_before = now - time::Duration::seconds(SESSION_IDLE_TIMEOUT_SECONDS);
    match store.close_stale_sessions(stale_before).await {
        Ok(sweep) => {
            report.interrupted_sessions = sweep.sessions;
            report.closed_observations = sweep.observations;
        }
        Err(_) => {
            tracing::warn!("listening history stale-session sweep failed");
        }
    }
    if report != MaintenanceReport::default() {
        tracing::info!(
            interrupted_sessions = report.interrupted_sessions,
            closed_observations = report.closed_observations,
            "listening history maintenance sweep completed"
        );
    }
    report
}

/// Spawns the startup-and-periodic stuck-session maintenance loop for the configured store.
///
/// The first cycle runs immediately, then every minute. Retention/purge is intentionally absent:
/// rows remain until their owning account is deleted (cascade) or an operator removes them.
pub fn spawn_maintenance(store: Arc<dyn ListeningStore>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(SWEEP_INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            let now = OffsetDateTime::now_utc();
            let _ = run_maintenance_once(store.as_ref(), now).await;
        }
    })
}
