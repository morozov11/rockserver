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
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

use crate::listening::{
    DEFAULT_LISTENING_PAGE_LIMIT, ListeningSongObservation, ListeningStationSummary,
    MAX_LISTENING_PAGE_LIMIT, MAX_LISTENING_PAGE_OFFSET, validate_station_id,
};

use super::{
    state::AppState,
    transport::{
        cookie_value, error_response, no_store_json_response, request_id, token_hash,
        trusted_proxy_header_matches,
    },
};

type ParsedQuery = (Option<usize>, Option<usize>, Option<String>);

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
    let (limit, offset) = match parse_paging_query(&uri, false) {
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
    let items: Vec<ListeningStationDto> = rows
        .into_iter()
        .take(limit)
        .map(ListeningStationDto::from)
        .collect();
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
    let (limit, offset, station_id) = match parse_paging_query(&uri, true) {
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
    let items: Vec<ListeningSongDto> = rows
        .into_iter()
        .take(limit)
        .map(ListeningSongDto::from)
        .collect();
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
async fn authenticate_browser_owner(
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

/// Parses and validates paging parameters, rejecting unknown, duplicate, or out-of-range input.
fn parse_paging_query(uri: &Uri, allow_station: bool) -> Result<ParsedQuery, ()> {
    let mut limit = None;
    let mut offset = None;
    let mut station_id = None;
    if let Some(query) = uri.query() {
        for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
            match key.as_ref() {
                "limit" => {
                    if limit.is_some() {
                        return Err(());
                    }
                    limit = Some(parse_bounded_integer(&value, 1, MAX_LISTENING_PAGE_LIMIT)?);
                }
                "offset" => {
                    if offset.is_some() {
                        return Err(());
                    }
                    offset = Some(parse_bounded_integer(&value, 0, MAX_LISTENING_PAGE_OFFSET)?);
                }
                "station_id" if allow_station => {
                    if station_id.is_some() || validate_station_id(&value).is_err() {
                        return Err(());
                    }
                    station_id = Some(value.into_owned());
                }
                _ => return Err(()),
            }
        }
    }
    Ok((limit, offset, station_id))
}

/// Parses a decimal query integer with a strict digit-only syntax and inclusive bounds.
fn parse_bounded_integer(value: &str, minimum: usize, maximum: usize) -> Result<usize, ()> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(());
    }
    let parsed = value.parse::<usize>().map_err(|_| ())?;
    (minimum..=maximum)
        .contains(&parsed)
        .then_some(parsed)
        .ok_or(())
}

fn malformed_request(request_id: &str) -> Response {
    error_response(
        StatusCode::BAD_REQUEST,
        "malformed_request",
        "Query parameters are invalid.",
        request_id,
        json!({}),
    )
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

fn rfc3339(instant: OffsetDateTime) -> String {
    instant
        .format(&Rfc3339)
        .expect("listening timestamps are representable as RFC 3339")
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

impl From<ListeningStationSummary> for ListeningStationDto {
    fn from(row: ListeningStationSummary) -> Self {
        Self {
            station_id: row.station_id,
            station_name: row.station_name,
            last_observed_at: rfc3339(row.last_observed_at),
        }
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

impl From<ListeningSongObservation> for ListeningSongDto {
    fn from(row: ListeningSongObservation) -> Self {
        Self {
            id: row.id.to_string(),
            station_id: row.station_id,
            station_name: row.station_name,
            raw_title: row.raw_title,
            artist: row.artist,
            title: row.title,
            observed_from: rfc3339(row.observed_from),
            observed_until: row.observed_until.map(rfc3339),
        }
    }
}
