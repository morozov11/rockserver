//! Transcript-only voice command endpoint (the second voice input form).
//!
//! The client already recognized the text itself and only asks for the ranked
//! stations; rockserver treats the transcript as client-claimed data.

use axum::{
    Json,
    body::Body,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};

use crate::search::{QueryParserInput, SearchConstraints};

use super::super::{
    state::AppState,
    transport::{
        NormalizedQueryDto, StationResultDto, VoiceCommandResponseDto, error_response,
        parse_json_request, with_request_id,
    },
};
use super::protocol::{ValidatedVoiceCommandRequest, VoiceCommandRequestDto};

/// Source label recorded for every transcript handled by this endpoint.
///
/// The client's claim that the text came from speech cannot be proven, so the
/// label names the claim instead of asserting a recognition source.
const TRANSCRIPT_SOURCE_LABEL: &str = "client_claimed";

/// Runs the transcript search shared by the authenticated and anonymous routes.
///
/// `max_limit` is the caller's result cap (50 authenticated, 10 anonymous). The
/// transcript is validated and searched but never logged.
pub(super) async fn voice_command_impl(
    state: AppState,
    headers: HeaderMap,
    body: Body,
    request_id: String,
    max_limit: u8,
) -> Response {
    let request =
        match parse_json_request::<VoiceCommandRequestDto>(&headers, body, &request_id).await {
            Ok(request) => request,
            Err(response) => return *response,
        };
    let validated = match ValidatedVoiceCommandRequest::try_from(request) {
        Ok(request) => request,
        Err(details) => {
            return error_response(
                StatusCode::UNPROCESSABLE_ENTITY,
                "validation_failed",
                "Request validation failed.",
                &request_id,
                Value::Object(details),
            );
        }
    };
    if validated.limit > usize::from(max_limit) {
        return error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
            "Request validation failed.",
            &request_id,
            json!({"limit": format!("must be between 1 and {max_limit}")}),
        );
    }
    let constraints = SearchConstraints {
        limit: validated.limit,
        offset: 0,
        excluded_station_ids: validated.exclude_station_ids,
    };
    let outcome = match tokio::time::timeout(
        state.voice_command_timeout,
        state.search_service.interpret_and_search_private(
            QueryParserInput {
                query: validated.transcript.clone(),
                locale: validated.locale,
            },
            &constraints,
        ),
    )
    .await
    {
        Ok(Ok(outcome)) => outcome,
        Ok(Err(_error)) => {
            tracing::warn!(%request_id, endpoint = "voice_command", "public-safe voice command failure");
            return error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal_error",
                "An unexpected server error occurred.",
                &request_id,
                json!({}),
            );
        }
        Err(_) => {
            tracing::info!(
                event = "search_timeout",
                endpoint = "voice_command",
                "search timed out"
            );
            crate::metrics::Registry::global().record_counter(
                &crate::metrics::VOICE_SEARCH_TIMEOUTS,
                &[("endpoint", "voice_command")],
                1,
            );
            return error_response(
                StatusCode::GATEWAY_TIMEOUT,
                "search_timeout",
                "Voice command search timed out.",
                &request_id,
                json!({"timeout_ms": state.voice_command_timeout.as_millis()}),
            );
        }
    };

    let stations = outcome
        .stations
        .iter()
        .map(StationResultDto::from)
        .collect::<Vec<_>>();
    let selected_station = stations.first().cloned();
    tracing::info!(
        %request_id,
        endpoint = "voice_command",
        status = 200,
        stations = stations.len(),
        transcript_source = TRANSCRIPT_SOURCE_LABEL,
        "public request completed"
    );
    // The transcript is client-claimed: the source label marks the claim, not
    // a proven recognition origin (owner decision 8, second input form).
    crate::metrics::Registry::global().record_counter(
        &crate::metrics::RECOGNITION_SOURCES,
        &[
            ("origin", TRANSCRIPT_SOURCE_LABEL),
            ("provider", "claimed"),
            ("model", "claimed"),
            ("fallback", "false"),
        ],
        1,
    );
    with_request_id(
        Json(VoiceCommandResponseDto {
            request_id: request_id.clone(),
            transcript: validated.transcript,
            normalized_query: NormalizedQueryDto::from(outcome.query),
            selected_station,
            stations,
        })
        .into_response(),
        &request_id,
    )
}
