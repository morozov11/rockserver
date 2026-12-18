//! Shared deterministic router fixture and request helpers for device dashboard API tests.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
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
use rockserver::dashboard::{DashboardConfig, PcCardSpec};
use rockserver::ha_bridge::{
    BridgePrincipal, BridgeStore, BridgeStoreError, ForecastDay, IngestOutcome, OwnerHaRead,
    OwnerSensor, ReadingQuality, SensorBatch, StoredWeather, WeatherBatch, WeatherReading,
};
use rockserver::http::RouterBuilder;

/// Device dashboard route under test.
pub(super) const DASHBOARD_PATH: &str = "/api/v1/device-control/dashboard";
/// Native bearer token of the primary owner's device.
pub(super) const PRIMARY_TOKEN: &str = "primary-dashboard-device-session";
/// Native bearer token of the second owner's device.
pub(super) const SECONDARY_TOKEN: &str = "secondary-dashboard-device-session";
/// Private HA native IDs that must never appear in payloads or logs.
pub(super) const NATIVE_PC_ID: &str = "sensor.private_pc_cpu";
/// Private HA home sensor native ID.
pub(super) const NATIVE_HOME_ID: &str = "sensor.private_home_room";
/// Private HA weather native entity ID.
pub(super) const NATIVE_WEATHER_ID: &str = "weather.private_forecast";

/// Deterministic native-session resolver keyed by SHA-256 of the raw bearer value.
pub(super) struct FakeResolver {
    sessions: Vec<(SecretHash, ActiveSession)>,
    unavailable: bool,
}

impl FakeResolver {
    /// Builds a resolver authenticating the supplied `(token, user, device)` entries.
    pub(super) fn new(entries: &[(&str, Uuid, Uuid)]) -> Self {
        Self {
            sessions: entries
                .iter()
                .map(|(token, user_id, device_id)| {
                    (
                        hash_of(token),
                        ActiveSession {
                            session_id: Uuid::new_v4(),
                            user_id: *user_id,
                            device_id: *device_id,
                        },
                    )
                })
                .collect(),
            unavailable: false,
        }
    }

    /// Builds a resolver whose session store cannot be consulted.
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

#[async_trait]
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

/// Mutable owner-scoped HA bridge fake for deterministic snapshot changes.
pub(super) struct FakeBridgeStore {
    owners: Mutex<HashMap<Uuid, OwnerHaRead>>,
}

impl FakeBridgeStore {
    /// Creates a bridge store with initial owner projections.
    pub(super) fn new(entries: Vec<(Uuid, OwnerHaRead)>) -> Self {
        Self {
            owners: Mutex::new(entries.into_iter().collect()),
        }
    }

    /// Replaces one owner's projection to simulate a changed allowed section.
    pub(super) fn set_owner(&self, owner: Uuid, read: OwnerHaRead) {
        self.owners.lock().unwrap().insert(owner, read);
    }
}

#[async_trait]
impl BridgeStore for FakeBridgeStore {
    async fn provision(
        &self,
        _user_id: Uuid,
        _token_hash: &[u8; 32],
        _sensors: &[String],
        _weather_entity: &str,
    ) -> Result<bool, BridgeStoreError> {
        Err(BridgeStoreError)
    }

    async fn read_owner(&self, user_id: Uuid) -> Result<OwnerHaRead, BridgeStoreError> {
        Ok(self
            .owners
            .lock()
            .unwrap()
            .get(&user_id)
            .cloned()
            .unwrap_or_else(OwnerHaRead::disconnected))
    }

    async fn update_selection(
        &self,
        _user_id: Uuid,
        _sensors: &[String],
        _weather_entity: &str,
    ) -> Result<bool, BridgeStoreError> {
        Err(BridgeStoreError)
    }

    async fn revoke(&self, _user_id: Uuid) -> Result<(), BridgeStoreError> {
        Err(BridgeStoreError)
    }

    async fn authenticate(
        &self,
        _token_hash: &[u8; 32],
    ) -> Result<Option<BridgePrincipal>, BridgeStoreError> {
        Err(BridgeStoreError)
    }

    async fn begin(
        &self,
        _principal: &BridgePrincipal,
        _epoch: Uuid,
    ) -> Result<(), BridgeStoreError> {
        Err(BridgeStoreError)
    }

    async fn sensors(
        &self,
        _principal: &BridgePrincipal,
        _epoch: Uuid,
        _batch: SensorBatch,
        _full: bool,
    ) -> Result<IngestOutcome, BridgeStoreError> {
        Err(BridgeStoreError)
    }

    async fn weather(
        &self,
        _principal: &BridgePrincipal,
        _epoch: Uuid,
        _batch: WeatherBatch,
    ) -> Result<IngestOutcome, BridgeStoreError> {
        Err(BridgeStoreError)
    }

    async fn heartbeat(
        &self,
        _principal: &BridgePrincipal,
        _epoch: Uuid,
    ) -> Result<bool, BridgeStoreError> {
        Err(BridgeStoreError)
    }
}

/// One-card PC mapping keeps the device contract fixture compact and deterministic.
pub(super) fn dashboard_config() -> DashboardConfig {
    DashboardConfig::new(vec![PcCardSpec {
        public_id: "pc.cpu_usage".to_owned(),
        label: "CPU".to_owned(),
        entity_id: NATIVE_PC_ID.to_owned(),
        unit: "%".to_owned(),
    }])
}

/// Builds one fresh owner projection with private native IDs that must stay server-side.
pub(super) fn owner_read(label: &str, cpu_percent: f64) -> OwnerHaRead {
    let observed = "2026-12-18T11:55:00Z";
    OwnerHaRead {
        connected: true,
        online: true,
        allowed_sensors: vec![NATIVE_PC_ID.to_owned(), NATIVE_HOME_ID.to_owned()],
        weather_entity: Some(NATIVE_WEATHER_ID.to_owned()),
        sensors: vec![
            OwnerSensor {
                native_id: NATIVE_PC_ID.to_owned(),
                entity_id: "home_assistant.00000000000000000000000000000001.cccccccccccccccc"
                    .to_owned(),
                display_name: "CPU".to_owned(),
                value: Some(cpu_percent),
                unit: Some("%".to_owned()),
                device_class: None,
                quality: ReadingQuality::Ok,
                observed_at: observed.to_owned(),
                received_at: observed.to_owned(),
                status: "fresh",
            },
            OwnerSensor {
                native_id: NATIVE_HOME_ID.to_owned(),
                entity_id: "home_assistant.00000000000000000000000000000001.aaaaaaaaaaaaaaaa"
                    .to_owned(),
                display_name: label.to_owned(),
                value: Some(21.5),
                unit: Some("°C".to_owned()),
                device_class: Some("temperature".to_owned()),
                quality: ReadingQuality::Ok,
                observed_at: observed.to_owned(),
                received_at: observed.to_owned(),
                status: "fresh",
            },
        ],
        weather: Some(StoredWeather {
            reading: WeatherReading {
                entity_id: NATIVE_WEATHER_ID.to_owned(),
                condition: Some("cloudy".to_owned()),
                temperature: Some(1.9),
                temperature_unit: Some("°C".to_owned()),
                humidity: Some(95.0),
                wind_speed: Some(20.2),
                wind_speed_unit: Some("km/h".to_owned()),
                precipitation_unit: Some("mm".to_owned()),
                quality: ReadingQuality::Ok,
                observed_at: observed.to_owned(),
                forecast_observed_at: Some(observed.to_owned()),
                forecast: vec![ForecastDay {
                    datetime: "2026-12-19T00:00:00Z".to_owned(),
                    condition: Some("rainy".to_owned()),
                    temperature: Some(2.5),
                    templow: Some(-0.5),
                    precipitation: Some(3.25),
                }],
            },
            received_at: observed.to_owned(),
            status: "fresh",
            forecast_status: "fresh",
            online: true,
        }),
    }
}

/// Builds the full router over the supplied session resolver and HA bridge fake.
pub(super) fn build_router(resolver: Arc<FakeResolver>, bridge: Arc<FakeBridgeStore>) -> Router {
    RouterBuilder::default()
        .with_control_session_resolver(resolver)
        .with_ha_bridge(bridge)
        .with_dashboard_config(dashboard_config())
        .build()
}

/// Sends one conditional GET and returns status, headers, and raw body bytes.
pub(super) async fn request(
    app: Router,
    uri: &str,
    token: Option<&str>,
    if_none_match: Option<&str>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut builder = Request::get(uri);
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    if let Some(etag) = if_none_match {
        builder = builder.header(header::IF_NONE_MATCH, etag);
    }
    let response = app
        .oneshot(builder.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let body = response
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec();
    (status, headers, body)
}

/// Sends one GET and decodes the JSON body; a 304 body is expected to be empty.
pub(super) async fn get(
    app: Router,
    uri: &str,
    token: Option<&str>,
    if_none_match: Option<&str>,
) -> (StatusCode, HeaderMap, Value) {
    let (status, headers, body) = request(app, uri, token, if_none_match).await;
    let value = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body).expect("response body must be JSON")
    };
    (status, headers, value)
}
