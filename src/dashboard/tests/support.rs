//! Shared deterministic fixtures and trait fakes for dashboard tests.

use std::collections::HashMap;

use async_trait::async_trait;
use serde_json::{Value, json};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

use crate::dashboard::config::default_pc_cards;
use crate::ha_bridge::{
    BridgePrincipal, BridgeStore, BridgeStoreError, ForecastDay, IngestOutcome, OwnerHaRead,
    OwnerSensor, ReadingQuality, SensorBatch, StoredWeather, WeatherBatch, WeatherReading,
};
use crate::integration_reads::{YandexHomeSource, YandexReadError};
use crate::providers::yandex_home::{YandexHomeDevice, YandexSensorProperty};

pub(super) const FIXED_NOW: &str = "2026-11-12T13:00:00Z";
pub(super) const OBSERVED: &str = "2026-11-12T12:55:00Z";
pub(super) const WEATHER_ENTITY: &str = "weather.forecast_home_assistant";
pub(super) const HOME_SENSOR: &str = "sensor.living_room_temperature";
pub(super) const HOME_PUBLIC: &str =
    "home_assistant.00000000000000000000000000000001.aaaaaaaaaaaaaaaa";

pub(super) fn fixed_now() -> OffsetDateTime {
    OffsetDateTime::parse(FIXED_NOW, &Rfc3339).unwrap()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sensor(
    native: &str,
    public: &str,
    label: &str,
    value: Option<f64>,
    unit: Option<&str>,
    device_class: Option<&str>,
    quality: ReadingQuality,
    status: &'static str,
    observed: &str,
) -> OwnerSensor {
    OwnerSensor {
        native_id: native.to_owned(),
        entity_id: public.to_owned(),
        display_name: label.to_owned(),
        value,
        unit: unit.map(str::to_owned),
        device_class: device_class.map(str::to_owned),
        quality,
        observed_at: observed.to_owned(),
        received_at: observed.to_owned(),
        status,
    }
}

pub(super) fn pc_defaults(status: &'static str) -> Vec<OwnerSensor> {
    let values = [17.4, 45.2, 46.0, 12.5, 54.3, 61.2];
    default_pc_cards()
        .into_iter()
        .enumerate()
        .map(|(index, card)| {
            let unit = if card.unit == "%" { "%" } else { "°C" };
            let class = if unit == "%" {
                None
            } else {
                Some("temperature")
            };
            sensor(
                &card.entity_id,
                &format!("home_assistant.00000000000000000000000000000001.{index:016x}"),
                &card.label,
                Some(values[index]),
                Some(unit),
                class,
                ReadingQuality::Ok,
                status,
                if status == "stale" {
                    "2026-11-12T11:00:00Z"
                } else {
                    OBSERVED
                },
            )
        })
        .collect()
}

pub(super) fn fresh_weather() -> StoredWeather {
    StoredWeather {
        reading: WeatherReading {
            entity_id: "home_assistant.00000000000000000000000000000001.weather".to_owned(),
            condition: Some("cloudy".to_owned()),
            temperature: Some(1.9),
            temperature_unit: Some("°C".to_owned()),
            humidity: Some(95.0),
            wind_speed: Some(20.2),
            wind_speed_unit: Some("km/h".to_owned()),
            precipitation_unit: Some("mm".to_owned()),
            quality: ReadingQuality::Ok,
            observed_at: OBSERVED.to_owned(),
            forecast_observed_at: Some("2026-11-12T12:10:00Z".to_owned()),
            forecast: vec![ForecastDay {
                datetime: "2026-11-13T00:00:00Z".to_owned(),
                condition: Some("rainy".to_owned()),
                temperature: Some(2.5),
                templow: Some(-0.5),
                precipitation: Some(3.25),
            }],
        },
        received_at: "2026-11-12T12:55:01Z".to_owned(),
        status: "fresh",
        forecast_status: "fresh",
        online: true,
    }
}

pub(super) fn fresh_ha() -> OwnerHaRead {
    let mut sensors = pc_defaults("fresh");
    sensors.push(sensor(
        HOME_SENSOR,
        HOME_PUBLIC,
        "Living room temperature",
        Some(21.5),
        Some("°C"),
        Some("temperature"),
        ReadingQuality::Ok,
        "fresh",
        OBSERVED,
    ));
    let mut allowed: Vec<String> = default_pc_cards()
        .into_iter()
        .map(|card| card.entity_id)
        .collect();
    allowed.push(HOME_SENSOR.to_owned());
    OwnerHaRead {
        connected: true,
        online: true,
        allowed_sensors: allowed,
        weather_entity: Some(WEATHER_ENTITY.to_owned()),
        sensors,
        weather: Some(fresh_weather()),
    }
}

pub(super) fn yandex_property(
    instance: &str,
    name: &str,
    value: f64,
    unit: &str,
    updated_at: Option<&str>,
) -> YandexSensorProperty {
    YandexSensorProperty {
        property_type: "devices.properties.float".to_owned(),
        instance: instance.to_owned(),
        name: name.to_owned(),
        value: json!(value),
        unit: Some(unit.to_owned()),
        formatted_value: format!("{value} {unit}"),
        updated_at: updated_at.map(str::to_owned),
    }
}

pub(super) fn yandex_fresh_device() -> YandexHomeDevice {
    YandexHomeDevice {
        id: "dev-1".to_owned(),
        name: "Климат".to_owned(),
        device_type: Some("devices.types.sensor.climate".to_owned()),
        room_name: Some("Спальня".to_owned()),
        properties: vec![yandex_property(
            "temperature",
            "Температура",
            21.2,
            "°C",
            Some(OBSERVED),
        )],
    }
}

pub(super) fn fixture(name: &str) -> Value {
    let text = match name {
        "fresh.json" => include_str!("../../../tests/fixtures/dashboard/v1/fresh.json"),
        "unavailable.json" => {
            include_str!("../../../tests/fixtures/dashboard/v1/unavailable.json")
        }
        _ => panic!("unknown fixture"),
    };
    serde_json::from_str(text).unwrap()
}

pub(super) struct FakeBridgeStore {
    pub(super) owners: HashMap<Uuid, OwnerHaRead>,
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

pub(super) struct FakeYandex {
    pub(super) owners: HashMap<Uuid, Result<Vec<YandexHomeDevice>, YandexReadError>>,
}

#[async_trait]
impl YandexHomeSource for FakeYandex {
    async fn read_devices(&self, user_id: Uuid) -> Result<Vec<YandexHomeDevice>, YandexReadError> {
        match self.owners.get(&user_id) {
            Some(Ok(devices)) => Ok(devices.clone()),
            Some(Err(error)) => Err(*error),
            None => Err(YandexReadError::NotConnected),
        }
    }
}
