//! Owner-scoped read-only browser endpoints for relay listening history.
//!
//! Both endpoints authenticate only a first-party browser cookie arriving through the trusted
//! proxy and derive the owner server-side. They never expose account/device/session identifiers,
//! cookies, tokens, or upstream URLs, and responses are always `no-store`.

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode, Uri},
    response::Response,
};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::listening::{
    DEFAULT_LISTENING_PAGE_LIMIT, ListeningSongObservation, ListeningStationSummary,
    MAX_LISTENING_PAGE_LIMIT, MAX_LISTENING_PAGE_OFFSET, validate_station_id,
};

use super::{
    browser_query::{PageQueryRules, format_rfc3339, malformed_request, parse_page_query},
    state::AppState,
    transport::{
        cookie_value, error_response, no_store_json_response, request_id, token_hash,
        trusted_proxy_header_matches,
    },
};

/// Returns the signed-in owner's stations with observed song titles, newest first.
pub(super) async fn stations(
    State(state): State<AppState>,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let request_id = request_id(&headers);
    let owner = match authenticate_browser_owner(&state, &headers, &request_id).await {
        Ok(owner) => owner,
        Err(response) => return *response,
    };
    let rules = PageQueryRules {
        max_limit: MAX_LISTENING_PAGE_LIMIT,
        max_offset: MAX_LISTENING_PAGE_OFFSET,
        allow_station_id: false,
    };
    let (limit, offset) =
        match parse_page_query(&uri, rules, |value| validate_station_id(value).is_ok()) {
            Ok((limit, offset, _station_id)) => (
                limit.unwrap_or(DEFAULT_LISTENING_PAGE_LIMIT),
                offset.unwrap_or(0),
            ),
            Err(()) => return malformed_request(&request_id),
        };
    let Some(store) = state.listening_store.as_ref() else {
        return listening_unavailable(&request_id);
    };
    let rows = match store.list_stations_for_user(owner, limit + 1, offset).await {
        Ok(rows) => rows,
        Err(_) => return listening_unavailable(&request_id),
    };
    let has_more = rows.len() > limit;
    let items = match rows
        .into_iter()
        .take(limit)
        .map(ListeningStationDto::try_from)
        .collect::<Result<Vec<_>, ()>>()
    {
        Ok(items) => items,
        Err(()) => return timestamp_unavailable(&request_id, "browser_listening_stations"),
    };
    tracing::debug!(
        %request_id,
        endpoint = "browser_listening_stations",
        status = 200,
        items = items.len(),
        has_more,
        "browser listening stations served"
    );
    no_store_json_response(
        ListeningStationsResponseDto {
            items,
            limit,
            offset,
            has_more,
        },
        &request_id,
    )
}

/// Returns the signed-in owner's observed song intervals, optionally filtered by station.
pub(super) async fn songs(State(state): State<AppState>, uri: Uri, headers: HeaderMap) -> Response {
    let request_id = request_id(&headers);
    let owner = match authenticate_browser_owner(&state, &headers, &request_id).await {
        Ok(owner) => owner,
        Err(response) => return *response,
    };
    let rules = PageQueryRules {
        max_limit: MAX_LISTENING_PAGE_LIMIT,
        max_offset: MAX_LISTENING_PAGE_OFFSET,
        allow_station_id: true,
    };
    let (limit, offset, station_id) =
        match parse_page_query(&uri, rules, |value| validate_station_id(value).is_ok()) {
            Ok((limit, offset, station_id)) => (
                limit.unwrap_or(DEFAULT_LISTENING_PAGE_LIMIT),
                offset.unwrap_or(0),
                station_id,
            ),
            Err(()) => return malformed_request(&request_id),
        };
    let Some(store) = state.listening_store.as_ref() else {
        return listening_unavailable(&request_id);
    };
    let rows = match store
        .list_songs_for_user(owner, station_id.as_deref(), limit + 1, offset)
        .await
    {
        Ok(rows) => rows,
        Err(_) => return listening_unavailable(&request_id),
    };
    let has_more = rows.len() > limit;
    let items = match rows
        .into_iter()
        .take(limit)
        .map(ListeningSongDto::try_from)
        .collect::<Result<Vec<_>, ()>>()
    {
        Ok(items) => items,
        Err(()) => return timestamp_unavailable(&request_id, "browser_listening_songs"),
    };
    tracing::debug!(
        %request_id,
        endpoint = "browser_listening_songs",
        status = 200,
        items = items.len(),
        has_more,
        "browser listening songs served"
    );
    no_store_json_response(
        ListeningSongsResponseDto {
            items,
            limit,
            offset,
            has_more,
        },
        &request_id,
    )
}

/// Authenticates a first-party browser request and returns the owner without exposing identity.
///
/// Shared with other owner-scoped browser read endpoints; the trusted proxy and cookie checks
/// stay identical.
pub(super) async fn authenticate_browser_owner(
    state: &AppState,
    headers: &HeaderMap,
    request_id: &str,
) -> Result<Uuid, Box<Response>> {
    if !trusted_proxy_header_matches(headers, state.trusted_proxy_token.as_deref()) {
        return Err(Box::new(error_response(
            StatusCode::FORBIDDEN,
            "untrusted_request",
            "Trusted proxy is required.",
            request_id,
            json!({}),
        )));
    }
    let Some(cookie) = cookie_value(headers, "rockserver_browser") else {
        return Err(Box::new(error_response(
            StatusCode::UNAUTHORIZED,
            "authentication_required",
            "A browser session is required.",
            request_id,
            json!({}),
        )));
    };
    let hashed = token_hash(cookie);
    let owner = if let Some(resolver) = state.browser_session_resolver.as_ref() {
        resolver.resolve_browser_session_user(&hashed).await
    } else if let Some(store) = state.account_store.as_ref() {
        store.browser_session_user(&hashed).await.map_err(|_| ())
    } else {
        return Err(Box::new(error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "auth_unavailable",
            "Account service is unavailable.",
            request_id,
            json!({}),
        )));
    };
    match owner {
        Ok(Some(owner)) => Ok(owner),
        Ok(None) => Err(Box::new(error_response(
            StatusCode::UNAUTHORIZED,
            "authentication_required",
            "A browser session is required.",
            request_id,
            json!({}),
        ))),
        Err(_) => Err(Box::new(error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "auth_unavailable",
            "Account service is unavailable.",
            request_id,
            json!({}),
        ))),
    }
}

fn listening_unavailable(request_id: &str) -> Response {
    error_response(
        StatusCode::SERVICE_UNAVAILABLE,
        "service_unavailable",
        "Listening history is unavailable.",
        request_id,
        json!({}),
    )
}

fn timestamp_unavailable(request_id: &str, endpoint: &'static str) -> Response {
    tracing::warn!(
        %request_id,
        endpoint,
        status = 503,
        reason = "invalid_timestamp",
        "listening timestamp could not be formatted"
    );
    listening_unavailable(request_id)
}

#[derive(Serialize)]
struct ListeningStationsResponseDto {
    items: Vec<ListeningStationDto>,
    limit: usize,
    offset: usize,
    has_more: bool,
}

#[derive(Serialize)]
struct ListeningStationDto {
    station_id: String,
    station_name: Option<String>,
    last_observed_at: String,
}

impl TryFrom<ListeningStationSummary> for ListeningStationDto {
    type Error = ();

    fn try_from(row: ListeningStationSummary) -> Result<Self, Self::Error> {
        Ok(Self {
            station_id: row.station_id,
            station_name: row.station_name,
            last_observed_at: format_rfc3339(row.last_observed_at)?,
        })
    }
}

#[derive(Serialize)]
struct ListeningSongsResponseDto {
    items: Vec<ListeningSongDto>,
    limit: usize,
    offset: usize,
    has_more: bool,
}

#[derive(Serialize)]
struct ListeningSongDto {
    id: String,
    station_id: String,
    station_name: Option<String>,
    raw_title: String,
    artist: Option<String>,
    title: Option<String>,
    observed_from: String,
    observed_until: Option<String>,
}

impl TryFrom<ListeningSongObservation> for ListeningSongDto {
    type Error = ();

    fn try_from(row: ListeningSongObservation) -> Result<Self, Self::Error> {
        Ok(Self {
            id: row.id.to_string(),
            station_id: row.station_id,
            station_name: row.station_name,
            raw_title: row.raw_title,
            artist: row.artist,
            title: row.title,
            observed_from: format_rfc3339(row.observed_from)?,
            observed_until: row.observed_until.map(format_rfc3339).transpose()?,
        })
    }
}
