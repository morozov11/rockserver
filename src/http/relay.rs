//! Authenticated, bounded station stream relay and latest ICY title snapshot.

#[path = "relay/icy.rs"]
mod icy;
#[path = "relay/listening.rs"]
mod listening;
#[path = "relay/metadata.rs"]
mod metadata;
#[path = "relay/security.rs"]
mod security;
#[path = "relay/upstream.rs"]
mod upstream;

pub(super) use metadata::{events, now_playing};

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{
    body::Body,
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use reqwest::Url;
use serde_json::json;
use tokio::{
    sync::{Semaphore, broadcast, mpsc},
    time::timeout,
};
use tokio_stream::wrappers::ReceiverStream;

use crate::listening::ListenerIdentity;

use super::{
    control_auth::authenticate_control_ingress,
    state::AppState,
    transport::{
        cookie_value, error_response, request_id, retry_after, token_hash,
        trusted_proxy_header_matches, with_request_id,
    },
};

const MAX_CONNECTIONS: usize = 64;
const MAX_REDIRECTS: usize = 3;
const MAX_HEADERS: usize = 16 * 1024;
const MAX_METAINT: usize = 1024 * 1024;
const STREAM_LIFETIME: Duration = Duration::from_secs(60 * 60);

/// Latest bounded title observed from an active relay connection.
#[derive(Clone)]
pub(crate) struct TitleSnapshot {
    pub(crate) raw_title: String,
    pub(crate) observed_at: Instant,
    pub(crate) updated_at: String,
}

/// Process-local relay capacity and best-effort title snapshots and notifications.
#[derive(Clone)]
pub(crate) struct RelayState {
    slots: Arc<Semaphore>,
    titles: Arc<Mutex<HashMap<String, TitleSnapshot>>>,
    subscribers: Arc<Semaphore>,
    changes: broadcast::Sender<(String, TitleSnapshot)>,
    pub(crate) allow_loopback: bool,
    pub(crate) stream_lifetime: Duration,
    pub(crate) title_stale: Duration,
}

impl Default for RelayState {
    fn default() -> Self {
        let (changes, _) = broadcast::channel(64);
        Self {
            slots: Arc::new(Semaphore::new(MAX_CONNECTIONS)),
            titles: Arc::new(Mutex::new(HashMap::new())),
            subscribers: Arc::new(Semaphore::new(64)),
            changes,
            allow_loopback: false,
            stream_lifetime: STREAM_LIFETIME,
            title_stale: Duration::from_secs(120),
        }
    }
}

fn failure(status: StatusCode, code: &str, message: &str, id: &str) -> Response {
    error_response(status, code, message, id, json!({}))
}

/// Relays a catalog station to a current browser or native device session.
pub(super) async fn stream(
    State(state): State<AppState>,
    Path(station_id): Path<String>,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let id = request_id(&headers);
    let grant = match stream_access(&state, &station_id, &uri, &headers, &id).await {
        Ok(grant) => grant,
        Err(response) => return *response,
    };
    let Ok(url) = Url::parse(&grant.stream_url) else {
        return failure(
            StatusCode::BAD_GATEWAY,
            "invalid_upstream",
            "Station upstream is invalid.",
            &id,
        );
    };
    let Ok(permit) = Arc::clone(&state.relay.slots).try_acquire_owned() else {
        return retry_after(
            failure(
                StatusCode::TOO_MANY_REQUESTS,
                "relay_capacity",
                "Relay is at capacity.",
                &id,
            ),
            5,
        );
    };
    let upstream = match open_upstream(url, state.relay.allow_loopback).await {
        Ok(upstream) => upstream,
        Err(_) => {
            return failure(
                StatusCode::BAD_GATEWAY,
                "upstream_unavailable",
                "Station upstream is unavailable.",
                &id,
            );
        }
    };
    let wants_icy = headers
        .get("icy-metadata")
        .is_some_and(|value| value == "1");
    let metaint = upstream
        .0
        .get("icy-metaint")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|value| (1..=MAX_METAINT).contains(value));
    let content_type = upstream
        .0
        .get(header::CONTENT_TYPE)
        .cloned()
        .unwrap_or_else(|| HeaderValue::from_static("application/octet-stream"));
    let (sender, receiver) = mpsc::channel::<Result<axum::body::Bytes, std::io::Error>>(2);
    let relay = state.relay.clone();
    let recorder = state.listening.clone();
    let lifetime = relay.stream_lifetime;
    let identity = grant.identity;
    let recording = state
        .recording_tap
        .open_session(identity.user_id, station_id.clone());
    tokio::spawn(async move {
        let _permit = permit;
        listening::run_connection(
            upstream.1, metaint, wants_icy, station_id, relay, sender, identity, recorder,
            lifetime, recording,
        )
        .await;
    });
    let mut response = with_request_id(
        Body::from_stream(ReceiverStream::new(receiver)).into_response(),
        &id,
    );
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, content_type);
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    if wants_icy && let Some(metaint) = metaint {
        response.headers_mut().insert(
            "icy-metaint",
            HeaderValue::from_str(&metaint.to_string()).expect("bounded decimal metaint"),
        );
    }
    response
}

/// Verified deriver for one audio relay request: catalog stream URL plus listener identity.
struct StreamGrant {
    stream_url: String,
    identity: ListenerIdentity,
}

fn validate_station_request(station_id: &str, uri: &Uri, id: &str) -> Result<(), Box<Response>> {
    if uri.query().is_some() {
        return Err(Box::new(failure(
            StatusCode::BAD_REQUEST,
            "invalid_query",
            "Query parameters are not accepted.",
            id,
        )));
    }
    if station_id.is_empty() || station_id.len() > 128 {
        return Err(Box::new(failure(
            StatusCode::BAD_REQUEST,
            "invalid_station_id",
            "Station identifier is invalid.",
            id,
        )));
    }
    Ok(())
}

// Shared gate: neither metadata endpoint nor audio opens an upstream before session/catalog checks.
// The error is boxed to keep the Result small (clippy 1.100 result_large_err).
async fn authorize_listener(
    state: &AppState,
    headers: &HeaderMap,
    id: &str,
) -> Result<ListenerIdentity, Box<Response>> {
    // A bearer takes precedence; a malformed bearer cannot silently fall back to a cookie.
    if headers.contains_key(header::AUTHORIZATION) {
        let Some(resolver) = state.control_session_resolver.as_ref() else {
            return Err(unauthorized(id));
        };
        return match authenticate_control_ingress(headers, resolver.as_ref()).await {
            Ok(principal) => Ok(ListenerIdentity {
                user_id: principal.user_id,
                device_id: Some(principal.device_id),
            }),
            Err(_) => Err(unauthorized(id)),
        };
    }
    let Some(cookie) = cookie_value(headers, "rockserver_browser") else {
        return Err(unauthorized(id));
    };
    if !trusted_proxy_header_matches(headers, state.trusted_proxy_token.as_deref()) {
        return Err(unauthorized(id));
    }
    let hashed = token_hash(cookie);
    let user_id = if let Some(resolver) = state.browser_session_resolver.as_ref() {
        resolver
            .resolve_browser_session_user(&hashed)
            .await
            .ok()
            .flatten()
    } else if let Some(store) = state.account_store.as_ref() {
        store.browser_session_user(&hashed).await.ok().flatten()
    } else {
        None
    };
    match user_id {
        Some(user_id) => Ok(ListenerIdentity {
            user_id,
            device_id: None,
        }),
        None => Err(unauthorized(id)),
    }
}

fn unauthorized(id: &str) -> Box<Response> {
    Box::new(failure(
        StatusCode::UNAUTHORIZED,
        "authentication_required",
        "A current user or device session is required.",
        id,
    ))
}

async fn station_stream_url(
    state: &AppState,
    station_id: &str,
    id: &str,
) -> Result<String, Box<Response>> {
    match state.search_service.public_station(station_id).await {
        Ok(Some(station)) => Ok(station.stream_url),
        Ok(None) => Err(Box::new(failure(
            StatusCode::NOT_FOUND,
            "station_not_found",
            "Station is unavailable.",
            id,
        ))),
        Err(_) => Err(Box::new(failure(
            StatusCode::SERVICE_UNAVAILABLE,
            "catalog_unavailable",
            "Catalog is unavailable.",
            id,
        ))),
    }
}

async fn station_access(
    state: &AppState,
    station_id: &str,
    uri: &Uri,
    headers: &HeaderMap,
    id: &str,
) -> Result<String, Box<Response>> {
    validate_station_request(station_id, uri, id)?;
    authorize_listener(state, headers, id).await?;
    station_stream_url(state, station_id, id).await
}

async fn stream_access(
    state: &AppState,
    station_id: &str,
    uri: &Uri,
    headers: &HeaderMap,
    id: &str,
) -> Result<StreamGrant, Box<Response>> {
    validate_station_request(station_id, uri, id)?;
    let identity = authorize_listener(state, headers, id).await?;
    let stream_url = station_stream_url(state, station_id, id).await?;
    Ok(StreamGrant {
        stream_url,
        identity,
    })
}

// Each hop gets a fresh pinned client; a redirect never inherits trust from its parent.
async fn open_upstream(mut url: Url, allow_loopback: bool) -> Result<(HeaderMap, icy::Reader), ()> {
    for hop in 0..=MAX_REDIRECTS {
        let client = security::pinned_client(&url, allow_loopback).await?;
        let response = timeout(
            Duration::from_secs(10),
            client.get(url.clone()).header("Icy-MetaData", "1").send(),
        )
        .await
        .map_err(|_| ())?;
        let response = match response {
            Ok(response) => response,
            Err(_) => return upstream::open_icy(&url, allow_loopback).await,
        };
        if response.status().is_redirection() {
            if hop == MAX_REDIRECTS {
                return Err(());
            }
            let location = response
                .headers()
                .get(header::LOCATION)
                .and_then(|value| value.to_str().ok())
                .ok_or(())?;
            url = url.join(location).map_err(|_| ())?;
            continue;
        }
        if !response.status().is_success()
            || response
                .headers()
                .iter()
                .map(|(k, v)| k.as_str().len() + v.as_bytes().len())
                .sum::<usize>()
                > MAX_HEADERS
        {
            return Err(());
        }
        return Ok((response.headers().clone(), icy::Reader::new(response)));
    }
    Err(())
}

#[cfg(test)]
#[path = "relay/tests.rs"]
mod tests;
