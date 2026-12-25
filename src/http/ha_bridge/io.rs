//! Bounded socket I/O, admission and acknowledgement helpers for the bridge loop.

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use axum::extract::ws::{CloseFrame, Message, WebSocket};
use serde_json::json;
use uuid::Uuid;

use crate::{
    ha_bridge::{BridgeStoreError, IngestOutcome},
    recording::RecordingStore,
};

use super::{
    protocol::MAX_FRAMES_PER_MINUTE,
    registry::{BridgeOutboundFrame, RecordingBridgeHub},
};

const CLOSE_SEND_TIMEOUT: Duration = Duration::from_secs(2);

use super::super::state::PublicLimitState;

/// Reads the owner's `record_tracks` setting within the hub's bounded timeout.
///
/// Returns `Some(value)` on success; a missing store, timeout or storage error is `None` so
/// callers can distinguish unavailable storage from a real `false`. The initial welcome maps
/// `None` to `false`, while post-registration reconciliation skips its push on `None`.
pub(super) async fn read_recording_enabled(
    store: Option<&dyn RecordingStore>,
    user_id: Uuid,
    hub: &RecordingBridgeHub,
) -> Option<bool> {
    let store = store?;
    match tokio::time::timeout(
        hub.timeouts().settings_read,
        store.record_tracks_enabled(user_id),
    )
    .await
    {
        Ok(Ok(enabled)) => Some(enabled),
        _ => None,
    }
}

/// Applies the per-integration text-frame rate limit.
pub(super) fn admitted(limits: &Mutex<PublicLimitState>, integration_id: Uuid) -> bool {
    let now = Instant::now();
    let mut limits = limits.lock().expect("bridge admission mutex");
    let recent = limits
        .device_requests
        .entry(format!("ha:{integration_id}"))
        .or_default();
    recent.retain(|old| now.duration_since(*old) < Duration::from_secs(60));
    if recent.len() >= MAX_FRAMES_PER_MINUTE {
        return false;
    }
    recent.push(now);
    true
}

/// Verifies ordered sensor/weather revisions and sends the acknowledgement or closes stale.
pub(super) async fn ack_outcome(
    socket: &mut WebSocket,
    outcome: Result<IngestOutcome, BridgeStoreError>,
    next: u64,
    revision: &mut u64,
    timeout: Duration,
) -> bool {
    match outcome {
        Ok(IngestOutcome::Accepted) if next == *revision + 1 => {
            *revision = next;
        }
        Ok(IngestOutcome::Replay) if next == *revision => {}
        _ => {
            close(socket, 1008, "resync_required").await;
            return false;
        }
    }
    send_json(
        socket,
        json!({"type": "integration.ack", "revision": *revision}),
        timeout,
    )
    .await
    .is_ok()
}

/// Sends one outbound text or binary frame with a bounded write timeout.
pub(super) async fn send_outbound(
    socket: &mut WebSocket,
    frame: BridgeOutboundFrame,
    timeout: Duration,
) -> Result<(), ()> {
    match frame {
        BridgeOutboundFrame::Text(text) => {
            send_message(socket, Message::Text(text.into()), timeout).await
        }
        BridgeOutboundFrame::Binary(bytes) => {
            send_message(socket, Message::Binary(bytes.into()), timeout).await
        }
    }
}

/// Serializes and sends one bounded JSON text frame.
pub(super) async fn send_json(
    socket: &mut WebSocket,
    value: serde_json::Value,
    timeout: Duration,
) -> Result<(), ()> {
    send_message(socket, Message::Text(value.to_string().into()), timeout).await
}

/// Sends one WebSocket message while bounding a stalled peer write.
pub(super) async fn send_message(
    socket: &mut WebSocket,
    message: Message,
    timeout: Duration,
) -> Result<(), ()> {
    match tokio::time::timeout(timeout, socket.send(message)).await {
        Ok(Ok(())) => Ok(()),
        _ => Err(()),
    }
}

/// Best-effort bounded close frame with a static sanitized reason.
pub(super) async fn close(socket: &mut WebSocket, code: u16, reason: &'static str) {
    let _ = tokio::time::timeout(
        CLOSE_SEND_TIMEOUT,
        socket.send(Message::Close(Some(CloseFrame {
            code,
            reason: reason.into(),
        }))),
    )
    .await;
}
