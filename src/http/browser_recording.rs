//! Owner-scoped browser read API for finalized track recordings.
//!
//! Authentication uses the same trusted-proxy plus first-party browser cookie boundary as
//! listening history. The owner is derived server-side and the response never exposes account,
//! device, session, cookie, token, or stream URL values; responses are always `no-store`.

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode, Uri},
    response::Response,
};
use serde::Serialize;
use serde_json::json;

use crate::recording::{
    DEFAULT_RECORDING_PAGE_LIMIT, MAX_RECORDING_PAGE_LIMIT, MAX_RECORDING_PAGE_OFFSET,
    TrackRecordingListItem, validate_station_id,
};

use super::{
    browser_listening::authenticate_browser_owner,
    browser_query::{PageQueryRules, format_rfc3339, malformed_request, parse_page_query},
    state::AppState,
    transport::{error_response, no_store_json_response, request_id},
};

/// Returns the signed-in owner's finalized recordings, newest first.
///
/// Accepts only `limit`, `offset`, and an optional `station_id` query parameter; unknown,
/// duplicate, malformed, invalidly percent-encoded, non-UTF-8, or out-of-range input is rejected
/// with `400 malformed_request`.
pub(super) async fn list(State(state): State<AppState>, uri: Uri, headers: HeaderMap) -> Response {
    let request_id = request_id(&headers);
    let owner = match authenticate_browser_owner(&state, &headers, &request_id).await {
        Ok(owner) => owner,
        Err(response) => return *response,
    };
    let rules = PageQueryRules {
        max_limit: MAX_RECORDING_PAGE_LIMIT,
        max_offset: MAX_RECORDING_PAGE_OFFSET,
        allow_station_id: true,
    };
    let (limit, offset, station_id) =
        match parse_page_query(&uri, rules, |value| validate_station_id(value).is_ok()) {
            Ok((limit, offset, station_id)) => (
                limit.unwrap_or(DEFAULT_RECORDING_PAGE_LIMIT),
                offset.unwrap_or(0),
                station_id,
            ),
            Err(()) => return malformed_request(&request_id),
        };
    let Some(store) = state.recording_store.as_ref() else {
        return unavailable(&request_id);
    };
    let rows = match store
        .list_recordings_for_user(owner, station_id.as_deref(), limit + 1, offset)
        .await
    {
        Ok(rows) => rows,
        Err(_) => {
            tracing::warn!(
                %request_id,
                endpoint = "browser_recordings",
                status = 503,
                "track recording storage is unavailable"
            );
            return unavailable(&request_id);
        }
    };
    let has_more = rows.len() > limit;
    let recordings = match rows
        .into_iter()
        .take(limit)
        .map(RecordingItemDto::try_from)
        .collect::<Result<Vec<_>, ()>>()
    {
        Ok(recordings) => recordings,
        Err(()) => {
            tracing::warn!(
                %request_id,
                endpoint = "browser_recordings",
                status = 503,
                reason = "invalid_timestamp",
                "track recording timestamp could not be formatted"
            );
            return unavailable(&request_id);
        }
    };
    tracing::debug!(
        %request_id,
        endpoint = "browser_recordings",
        status = 200,
        items = recordings.len(),
        has_more,
        "browser track recordings served"
    );
    no_store_json_response(
        RecordingsResponseDto {
            recordings,
            limit,
            offset,
            has_more,
        },
        &request_id,
    )
}

fn unavailable(request_id: &str) -> Response {
    error_response(
        StatusCode::SERVICE_UNAVAILABLE,
        "service_unavailable",
        "Track recordings are unavailable.",
        request_id,
        json!({}),
    )
}

#[derive(Serialize)]
struct RecordingsResponseDto {
    recordings: Vec<RecordingItemDto>,
    limit: usize,
    offset: usize,
    has_more: bool,
}

#[derive(Serialize)]
struct RecordingItemDto {
    id: String,
    station_id: String,
    station_name: Option<String>,
    raw_title: String,
    artist: Option<String>,
    title: Option<String>,
    storage_mode: &'static str,
    source_codec: &'static str,
    format: &'static str,
    mime: &'static str,
    bitrate_bps: i32,
    recorded_at: String,
    duration_ms: i32,
    byte_size: i64,
    relative_path: String,
}

impl TryFrom<TrackRecordingListItem> for RecordingItemDto {
    type Error = ();

    fn try_from(row: TrackRecordingListItem) -> Result<Self, Self::Error> {
        Ok(Self {
            id: row.id.to_string(),
            station_id: row.station_id,
            station_name: row.station_name,
            raw_title: row.raw_title,
            artist: row.artist,
            title: row.title,
            storage_mode: row.storage_mode.as_str(),
            source_codec: row.source_codec.as_str(),
            format: row.output_format.as_str(),
            mime: row.output_format.mime(),
            bitrate_bps: row.bitrate_bps,
            recorded_at: format_rfc3339(row.started_at)?,
            duration_ms: row.duration_ms,
            byte_size: row.byte_size,
            relative_path: row.relative_path,
        })
    }
}
