//! Final station search for legacy (non-device) voice sessions.

use axum::extract::ws::WebSocket;
use serde_json::json;

use crate::metrics::{Registry, VOICE_SEARCH_TIMEOUTS};
use crate::search::{QueryParserInput, SearchConstraints};

use super::super::{
    state::AppState,
    transport::{NormalizedQueryDto, StationResultDto},
};
use super::protocol::{
    ValidatedVoiceStreamStart, VoiceStreamErrorCode, VoiceStreamResultPayload,
    VoiceStreamServerEvent, send_stream_error, send_stream_event,
};

/// Resolves a final transcript into the ranked station list for one legacy
/// station-search voice session (device sessions frame their outcome through
/// [`super::device::dispatch_device_command`] instead).
///
/// Returns whether the terminal frame was a result (the caller measures the
/// `commit` → result latency only for that path).
pub(super) async fn finish_stream_search(
    socket: &mut WebSocket,
    state: &AppState,
    request_id: &str,
    start: &ValidatedVoiceStreamStart,
    transcript: String,
) -> bool {
    tracing::info!(
        %request_id,
        locale = %start.locale,
        limit = start.limit,
        audio_search = true,
        "voice transcript search started"
    );
    let constraints = SearchConstraints {
        limit: start.limit,
        offset: 0,
        excluded_station_ids: start.exclude_station_ids.clone(),
    };
    let search = state.search_service.interpret_and_search_private(
        QueryParserInput {
            query: transcript.clone(),
            locale: start.locale.clone(),
        },
        &constraints,
    );
    let outcome = match tokio::time::timeout(state.voice_command_timeout, search).await {
        Ok(Ok(outcome)) => outcome,
        Ok(Err(_)) => {
            tracing::error!(%request_id, "streaming voice search failed");
            let _ = send_stream_error(
                socket,
                request_id,
                VoiceStreamErrorCode::InternalError,
                "An unexpected server error occurred.",
                json!({}),
            )
            .await;
            return false;
        }
        Err(_) => {
            tracing::info!(
                event = "search_timeout",
                endpoint = "voice_stream",
                "search timed out"
            );
            Registry::global().record_counter(
                &VOICE_SEARCH_TIMEOUTS,
                &[("endpoint", "voice_stream")],
                1,
            );
            let _ = send_stream_error(
                socket,
                request_id,
                VoiceStreamErrorCode::SearchTimeout,
                "Voice command search timed out.",
                json!({"timeout_ms": state.voice_command_timeout.as_millis()}),
            )
            .await;
            return false;
        }
    };
    let stations = outcome
        .stations
        .iter()
        .map(StationResultDto::from)
        .collect::<Vec<_>>();
    tracing::info!(%request_id, stations = stations.len(), "voice transcript search completed");
    let selected_station = stations.first().cloned();
    send_stream_event(
        socket,
        &VoiceStreamServerEvent::Result {
            result: Box::new(VoiceStreamResultPayload {
                request_id: request_id.to_owned(),
                intent: None,
                transcript,
                normalized_query: NormalizedQueryDto::from(outcome.query),
                selected_station,
                stations,
            }),
        },
    )
    .await
    .is_ok()
}
