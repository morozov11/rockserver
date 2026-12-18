//! Shared router fixtures, fake session resolvers, and request helpers for the
//! device-session catalog API integration tests.

use std::sync::Arc;
use std::time::Duration;

use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tower::ServiceExt;
use uuid::Uuid;

use rockserver::auth::{
    ActiveSession, NativeSessionLookupError, NativeSessionResolver, SecretHash,
};
use rockserver::http::router_with_search_service_and_native_session_resolver;
use rockserver::search::{
    Embedding, InMemoryStationRepository, RankedStation, RepositoryError, SearchConstraints,
    SearchQuery, SearchService, Station, StationHealth, StationRepository,
};

/// Browse route under test.
pub(super) const BROWSE_PATH: &str = "/api/v1/device-control/catalog/stations";
/// Search route under test.
pub(super) const SEARCH_PATH: &str = "/api/v1/device-control/catalog/search";
/// Native bearer token of the primary fixture device.
pub(super) const FIRST_DEVICE_TOKEN: &str = "first-device-native-session";
/// Native bearer token of the secondary fixture device.
pub(super) const SECOND_DEVICE_TOKEN: &str = "second-device-native-session";

/// Deterministic native-session resolver keyed by SHA-256 of the raw bearer value.
pub(super) struct FakeResolver {
    pub(super) sessions: Vec<(SecretHash, ActiveSession)>,
    unavailable: bool,
}

impl FakeResolver {
    /// Creates a resolver that authenticates `token` as the given device.
    pub(super) fn for_device(token: &str, device_id: Uuid) -> Self {
        Self {
            sessions: vec![(
                hash_of(token),
                ActiveSession {
                    session_id: Uuid::new_v4(),
                    user_id: Uuid::new_v4(),
                    device_id,
                },
            )],
            unavailable: false,
        }
    }

    /// Creates a resolver that answers every lookup with "no active session".
    pub(super) fn rejecting() -> Self {
        Self {
            sessions: Vec::new(),
            unavailable: false,
        }
    }

    /// Creates a resolver whose session storage cannot be consulted.
    pub(super) fn unavailable() -> Self {
        Self {
            sessions: Vec::new(),
            unavailable: true,
        }
    }
}

/// Hashes a raw bearer token into the lookup key used by [`FakeResolver`].
pub(super) fn hash_of(token: &str) -> SecretHash {
    let mut digest = [0_u8; 32];
    digest.copy_from_slice(&Sha256::digest(token.as_bytes()));
    SecretHash::new(digest)
}

#[async_trait::async_trait]
impl NativeSessionResolver for FakeResolver {
    async fn resolve_active_native_session(
        &self,
        access_hash: &SecretHash,
    ) -> Result<Option<ActiveSession>, NativeSessionLookupError> {
        if self.unavailable {
            return Err(NativeSessionLookupError);
        }
        Ok(self
            .sessions
            .iter()
            .find(|(hash, _)| hash == access_hash)
            .map(|(_, session)| *session))
    }
}

/// Repository fixture whose stations deliberately carry unusable stream URLs.
///
/// Device-facing pages must still return the station metadata: playback is resolved
/// server-side and never reads a catalog URL from the device.
pub(super) struct FixedStreamRepository {
    pub(super) stations: Vec<Station>,
    pub(super) search_delay: Option<Duration>,
}

#[async_trait::async_trait]
impl StationRepository for FixedStreamRepository {
    async fn search(
        &self,
        query: &SearchQuery,
        constraints: &SearchConstraints,
        _embedding: Option<&Embedding>,
    ) -> Result<Vec<RankedStation>, RepositoryError> {
        if let Some(delay) = self.search_delay {
            tokio::time::sleep(delay).await;
        }
        Ok(self
            .stations
            .iter()
            .filter(|station| {
                query
                    .terms
                    .iter()
                    .any(|term| station.name.to_lowercase().contains(term))
                    || station
                        .tags
                        .iter()
                        .any(|tag| query.tags.iter().any(|wanted| wanted == tag))
            })
            .take(constraints.limit)
            .map(|station| RankedStation {
                station: station.clone(),
                score: 1.0,
                reason: "fixture match".to_owned(),
                total_matches: None,
            })
            .collect())
    }

    async fn check_readiness(&self) -> Result<(), RepositoryError> {
        Ok(())
    }

    async fn list_public(
        &self,
        after_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Station>, RepositoryError> {
        Ok(self
            .stations
            .iter()
            .filter(|station| after_id.is_none_or(|after| station.id.as_str() > after))
            .take(limit)
            .cloned()
            .collect())
    }
}

/// Builds a deterministic station fixture with the shared catalog metadata.
pub(super) fn station(id: &str, name: &str, stream_url: &str, tags: &[&str]) -> Station {
    Station {
        id: id.to_owned(),
        name: name.to_owned(),
        stream_url: stream_url.to_owned(),
        homepage_url: None,
        favicon_url: None,
        tags: tags.iter().map(|tag| tag.to_string()).collect(),
        language: Some("en".to_owned()),
        country_code: Some("GB".to_owned()),
        codec: Some("MP3".to_owned()),
        bitrate_kbps: Some(128),
        health: StationHealth::Healthy,
    }
}

/// Builds the full router backed by the in-memory built-in station catalog.
pub(super) fn app_with_built_in_catalog(resolver: Arc<FakeResolver>) -> Router {
    router_with_search_service_and_native_session_resolver(
        SearchService::new(Arc::new(
            InMemoryStationRepository::with_builtin_catalog().expect("builtin catalog must load"),
        )),
        Duration::from_secs(5),
        resolver,
    )
}

/// Builds the full router backed by two stations whose stream URLs are unusable.
pub(super) fn app_with_fixed_streams(resolver: Arc<FakeResolver>, timeout: Duration) -> Router {
    router_with_search_service_and_native_session_resolver(
        SearchService::new(Arc::new(FixedStreamRepository {
            stations: vec![
                station(
                    "station-broken-001",
                    "Broken URL Rock",
                    "not a valid url",
                    &["rock"],
                ),
                station(
                    "station-legacy-002",
                    "Legacy Scheme Jazz",
                    "ftp://legacy.example/stream",
                    &["jazz"],
                ),
            ],
            search_delay: None,
        })),
        timeout,
        resolver,
    )
}

/// Sends one GET request with an optional bearer token and decodes its JSON body.
pub(super) async fn get(
    app: Router,
    uri: &str,
    token: Option<&str>,
) -> (StatusCode, HeaderMap, Value) {
    let mut request = Request::get(uri);
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let response = app
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let body =
        serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes()).unwrap();
    (status, headers, body)
}

/// Extracts the ordered station identifiers from a device-facing page body.
pub(super) fn station_ids(page: &Value) -> Vec<&str> {
    page["stations"]
        .as_array()
        .expect("device pages must list stations")
        .iter()
        .map(|station| station["id"].as_str().expect("station ids must be strings"))
        .collect()
}
