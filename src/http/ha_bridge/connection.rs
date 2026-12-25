//! Authenticated Home Assistant bridge WebSocket ingress and select loop.

use std::sync::Arc;

use axum::{
    extract::{
        State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{HeaderMap, StatusCode},
    response::Response,
};
use serde_json::json;
use uuid::Uuid;

use crate::ha_bridge::credential_hash;

use super::super::{
    state::AppState,
    transport::{error_response, request_id, unauthorized_response, with_request_id},
};
use super::{
    handlers::{ConnectionContext, SessionState, handle_message},
    io::{admitted, close, send_message, send_outbound},
    protocol::{Incoming, MAX_FRAME_BYTES},
};

/// Authenticates an integration-specific bearer before upgrading the socket.
pub(crate) async fn connect(
    State(state): State<AppState>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    let id = request_id(&headers);
    let Some(store) = state.ha_bridge.clone() else {
        return error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "integration_unavailable",
            "Integration storage is unavailable.",
            &id,
            json!({}),
        );
    };
    let Some(token) = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .filter(|v| v.starts_with("ha1.") && (40..=128).contains(&v.len()))
    else {
        return unauthorized_response(&id);
    };
    let principal = match store.authenticate(&credential_hash(token)).await {
        Ok(Some(principal)) => principal,
        Ok(None) => return unauthorized_response(&id),
        Err(_) => {
            return error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "integration_unavailable",
                "Integration storage is unavailable.",
                &id,
                json!({}),
            );
        }
    };
    let epoch = Uuid::new_v4();
    let limits = Arc::clone(&state.public_limits);
    if store.begin(&principal, epoch).await.is_err() {
        return error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "integration_unavailable",
            "Integration storage is unavailable.",
            &id,
            json!({}),
        );
    }
    let context = ConnectionContext {
        store,
        principal,
        epoch,
        limits,
        recording_store: state.recording_store.clone(),
        hub: state.recording_bridge.clone(),
        connection_id: Uuid::new_v4(),
    };
    with_request_id(
        upgrade
            .max_message_size(MAX_FRAME_BYTES + 1)
            .on_upgrade(move |socket| run(socket, context)),
        &id,
    )
}

/// Drives one authenticated bridge socket until close, error or replacement.
///
/// Invariants:
/// - v1 sessions never register an identity in the hub and only touch sensor/weather state.
/// - v2 registration happens after the welcome frame is sent; the same `BridgeIdentity`
///   (user, integration, epoch, connection id) gates heartbeat updates and stale cleanup.
/// - Replacement/revocation closes the signal channel or outbound receiver and wakes the
///   loop with 1008 `stale_session`; the final `unregister` only removes the exact generation.
async fn run(mut socket: WebSocket, context: ConnectionContext) {
    let outbound_send = context.hub.timeouts().outbound_send;
    let (outbound_tx, mut outbound_rx, signal_tx, mut signal_rx) =
        context.hub.connection_channels();
    let mut state = SessionState {
        outbound: Some(outbound_tx),
        signal: Some(signal_tx),
        ..SessionState::default()
    };

    loop {
        tokio::select! {
            // Close/revoke/replacement must always win over queued outbound frames.
            biased;
            signal = signal_rx.recv(), if state.identity.is_some() => {
                let _ = signal;
                close(&mut socket, 1008, "stale_session").await;
                break;
            }
            outbound = outbound_rx.recv(), if state.identity.is_some() => {
                let Some(frame) = outbound else {
                    close(&mut socket, 1008, "stale_session").await;
                    break;
                };
                // Re-check after select readiness so a signal arriving before the write
                // still suppresses queued recording chunks/start/finish/commit frames.
                if closing_signal(&mut signal_rx) {
                    close(&mut socket, 1008, "stale_session").await;
                    break;
                }
                if send_outbound(&mut socket, frame, outbound_send).await.is_err() {
                    break;
                }
            }
            message = socket.recv() => {
                let Some(result) = message else { break; };
                let text = match result {
                    Ok(Message::Text(text)) => text,
                    Ok(Message::Ping(payload)) => {
                        if send_message(&mut socket, Message::Pong(payload), outbound_send).await.is_err() {
                            break;
                        }
                        continue;
                    }
                    Ok(Message::Pong(_)) => continue,
                    Ok(Message::Close(_)) => break,
                    Ok(Message::Binary(_)) => {
                        close(&mut socket, 1003, "unsupported_data").await;
                        break;
                    }
                    Err(_) => break,
                };
                if text.len() > MAX_FRAME_BYTES {
                    close(&mut socket, 1009, "frame_too_large").await;
                    break;
                }
                if !admitted(&context.limits, context.principal.integration_id) {
                    close(&mut socket, 1008, "rate_limited").await;
                    break;
                }
                let Ok(message) = serde_json::from_str::<Incoming>(&text) else {
                    close(&mut socket, 1007, "invalid_message").await;
                    break;
                };
                if !handle_message(&mut socket, &context, &mut state, message).await {
                    break;
                }
            }
        }
    }
    if let Some(identity) = state.identity {
        context.hub.unregister(identity);
    }
}

/// Returns true when a close/replacement signal is queued or the sender was dropped.
fn closing_signal(signal_rx: &mut tokio::sync::mpsc::Receiver<()>) -> bool {
    matches!(
        signal_rx.try_recv(),
        Ok(()) | Err(tokio::sync::mpsc::error::TryRecvError::Disconnected)
    )
}
