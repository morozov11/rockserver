//! Owner-scoped dashboard subscription over the authenticated device-control socket.
//!
//! A registered device subscribes with [`dashboard::subscribe`], optionally supplying the
//! ETag of its last accepted snapshot. Snapshot assembly runs off the socket loop with at
//! most one in-flight task per connection and a bounded timeout; frames are emitted only
//! as a full `dashboard.snapshot` when content changes or a small `dashboard.unchanged`
//! acknowledgement when the revision already matches.

use std::time::Duration;

use axum::extract::ws::WebSocket;
use serde_json::Value;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::dashboard::DeviceDashboardSnapshot;

use super::super::{dashboard::current_device_snapshot, state::AppState};
use super::protocol::{
    DashboardSubscribePayload, DashboardUnchangedPayload, send_envelope, send_protocol_error,
};

const MAX_IF_NONE_MATCH_LEN: usize = 128;
const MIN_SUBSCRIBE_INTERVAL: Duration = Duration::from_secs(1);

/// Result of one background snapshot assembly; `None` means the sync timed out.
pub(super) struct DashboardSyncCompletion {
    snapshot: Option<DeviceDashboardSnapshot>,
}

/// Creates the bounded channel for off-loop dashboard sync completions.
pub(super) fn completion_channel() -> (
    mpsc::Sender<DashboardSyncCompletion>,
    mpsc::Receiver<DashboardSyncCompletion>,
) {
    mpsc::channel(1)
}

/// Per-connection dashboard subscription state and ETag baseline.
pub(super) struct DashboardSession {
    refresh_interval: Duration,
    sync_timeout: Duration,
    active: bool,
    in_flight: bool,
    etag: Option<String>,
    deadline: Option<tokio::time::Instant>,
    last_subscribe: Option<tokio::time::Instant>,
    sender: mpsc::Sender<DashboardSyncCompletion>,
}

impl DashboardSession {
    /// Creates an inactive subscription session bound to one control connection's channel.
    pub(super) fn new(
        refresh_interval: Duration,
        sync_timeout: Duration,
        sender: mpsc::Sender<DashboardSyncCompletion>,
    ) -> Self {
        Self {
            refresh_interval,
            sync_timeout,
            active: false,
            in_flight: false,
            etag: None,
            deadline: None,
            last_subscribe: None,
            sender,
        }
    }

    /// Returns the next periodic resync deadline while a subscription is active.
    pub(super) fn next_deadline(&self) -> Option<tokio::time::Instant> {
        self.active.then_some(self.deadline).flatten()
    }

    /// Validates and applies one `dashboard.subscribe` frame, starting an immediate sync.
    pub(super) async fn subscribe(
        &mut self,
        socket: &mut WebSocket,
        payload: Value,
        state: &AppState,
        owner: Uuid,
    ) {
        let Ok(payload) = serde_json::from_value::<DashboardSubscribePayload>(payload) else {
            let _ = send_protocol_error(
                socket,
                "invalid_payload",
                "Device dashboard subscription is invalid.",
            )
            .await;
            return;
        };
        if !valid_if_none_match(payload.if_none_match.as_deref()) {
            let _ = send_protocol_error(
                socket,
                "invalid_payload",
                "Device dashboard subscription is invalid.",
            )
            .await;
            return;
        }
        let now = tokio::time::Instant::now();
        if self
            .last_subscribe
            .is_some_and(|last| now.duration_since(last) < MIN_SUBSCRIBE_INTERVAL)
        {
            let _ = send_protocol_error(
                socket,
                "rate_limited",
                "Device dashboard subscription rate limit exceeded.",
            )
            .await;
            return;
        }
        self.last_subscribe = Some(now);
        self.active = true;
        self.etag = payload.if_none_match;
        if !self.in_flight {
            self.spawn_sync(state.clone(), owner);
        } else {
            self.deadline = Some(now + self.refresh_interval);
        }
    }

    /// Schedules the next periodic resync, spawning one sync unless one is already running.
    pub(super) fn refresh(&mut self, state: &AppState, owner: Uuid) {
        if !self.active {
            return;
        }
        if self.in_flight {
            self.deadline = Some(tokio::time::Instant::now() + self.refresh_interval);
            return;
        }
        self.spawn_sync(state.clone(), owner);
    }

    /// Applies one completed background sync and emits only the appropriate wire frame.
    pub(super) async fn complete(
        &mut self,
        socket: &mut WebSocket,
        completion: DashboardSyncCompletion,
    ) -> Result<(), ()> {
        self.in_flight = false;
        let Some(current) = completion.snapshot else {
            return Ok(());
        };
        if !self.active {
            return Ok(());
        }
        if self.etag.as_deref() == Some(current.etag.as_str()) {
            return send_envelope(
                socket,
                "dashboard.unchanged",
                DashboardUnchangedPayload {
                    revision: current.revision,
                    etag: current.etag,
                },
            )
            .await;
        }
        self.etag = Some(current.etag.clone());
        send_envelope(socket, "dashboard.snapshot", current).await
    }

    fn spawn_sync(&mut self, state: AppState, owner: Uuid) {
        self.in_flight = true;
        self.deadline = Some(tokio::time::Instant::now() + self.refresh_interval);
        let sender = self.sender.clone();
        let timeout = self.sync_timeout;
        tokio::spawn(async move {
            let snapshot = tokio::time::timeout(timeout, current_device_snapshot(&state, owner))
                .await
                .ok();
            let _ = sender.send(DashboardSyncCompletion { snapshot }).await;
        });
    }
}

fn valid_if_none_match(value: Option<&str>) -> bool {
    value.is_none_or(|value| {
        !value.is_empty()
            && value.len() <= MAX_IF_NONE_MATCH_LEN
            && value.bytes().all(|byte| byte.is_ascii_graphic())
    })
}

/// Waits for an optional dashboard resync deadline; pending forever when inactive.
pub(super) async fn sleep_until(deadline: Option<tokio::time::Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline).await,
        None => std::future::pending::<()>().await,
    }
}
