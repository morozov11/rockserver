//! Fixtures for control-socket dashboard subscription tests.

use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Duration,
};

use async_trait::async_trait;
use uuid::Uuid;

use crate::{
    auth::ActiveSession,
    dashboard::{DashboardConfig, PcCardSpec},
    device_control_presence::ConnectionRegistry,
    device_control_state::StateHub,
    ha_bridge::{
        BridgePrincipal, BridgeStore, BridgeStoreError, ForecastDay, IngestOutcome, OwnerHaRead,
        OwnerSensor, ReadingQuality, SensorBatch, StoredWeather, WeatherBatch, WeatherReading,
    },
    http::endpoints::{RouterBuilder, state::ControlTiming},
    search::{InMemoryStationRepository, SearchService},
};

use super::support::{resolver, server};

pub(super) const NATIVE_PC_ID: &str = "sensor.control_private_cpu";
pub(super) const NATIVE_HOME_ID: &str = "sensor.control_private_room";
pub(super) const NATIVE_WEATHER_ID: &str = "weather.control_private_forecast";

/// Mutable owner-scoped bridge fake observed by background dashboard sync tasks.
pub(super) struct FakeBridgeStore {
    owners: Mutex<HashMap<Uuid, OwnerHaRead>>,
}

impl FakeBridgeStore {
    pub(super) fn with_owner(owner: Uuid, read: OwnerHaRead) -> Self {
        Self {
            owners: Mutex::new(HashMap::from([(owner, read)])),
        }
    }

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

/// Builds one fresh projection with CPU value `cpu_percent` and private native IDs.
pub(super) fn owner_read(cpu_percent: f64) -> OwnerHaRead {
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
                display_name: "Control room".to_owned(),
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

/// Starts a control server with custom dashboard resync timing and a fake HA bridge.
pub(super) async fn start_dashboard_server(
    principal: ActiveSession,
    bridge: Arc<FakeBridgeStore>,
    resync: Duration,
    timeout: Duration,
) -> (SocketAddr, tokio::task::JoinHandle<()>) {
    let search_service = SearchService::new(Arc::new(
        InMemoryStationRepository::with_builtin_catalog().unwrap(),
    ));
    let config = DashboardConfig::new(vec![PcCardSpec {
        public_id: "pc.cpu_usage".to_owned(),
        label: "CPU".to_owned(),
        entity_id: NATIVE_PC_ID.to_owned(),
        unit: "%".to_owned(),
    }]);
    let app = RouterBuilder::default()
        .with_search_service(search_service)
        .with_api_bearer_token("unrelated")
        .with_control_registry(ConnectionRegistry::default())
        .with_control_state_hub(StateHub::default())
        .with_control_session_resolver(resolver("native", principal))
        .with_control_timing(ControlTiming {
            registration_deadline: Duration::from_millis(100),
            offline_ttl: Duration::from_secs(5),
            dashboard_resync: resync,
            dashboard_sync_timeout: timeout,
        })
        .with_ha_bridge(bridge)
        .with_dashboard_config(config)
        .build();
    server(app).await
}
