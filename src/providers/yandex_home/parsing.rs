//! Deterministic parsing and Russian localization of Yandex Smart Home sensor values.

use std::collections::HashMap;

use serde_json::Value;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use super::types::{YandexHomeDevice, YandexSensorProperty};

/// Parses devices and their sensor properties from Yandex Smart Home user/info response.
pub fn parse_home_devices(value: &Value) -> Vec<YandexHomeDevice> {
    let rooms = parse_rooms(value);
    let mut devices = value
        .get("devices")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|device| parse_device(device, &rooms))
        .collect::<Vec<_>>();
    devices.sort_by(|left, right| {
        left.room_name
            .cmp(&right.room_name)
            .then_with(|| left.name.cmp(&right.name))
    });
    devices
}

// Builds the room-id to display-name lookup used for device cards.
fn parse_rooms(value: &Value) -> HashMap<&str, &str> {
    value
        .get("rooms")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|room| Some((room.get("id")?.as_str()?, room.get("name")?.as_str()?)))
        .collect()
}

// Parses one device, dropping it unless at least one readable sensor property exists.
fn parse_device(device: &Value, rooms: &HashMap<&str, &str>) -> Option<YandexHomeDevice> {
    let device_id = device.get("id").and_then(Value::as_str)?;
    let device_name = device.get("name").and_then(Value::as_str)?;
    let device_type = device
        .get("type")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let room_name = device
        .get("room")
        .and_then(Value::as_str)
        .and_then(|room| rooms.get(room).copied())
        .map(str::to_owned);

    let mut properties = device
        .get("properties")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(parse_sensor_property)
        .collect::<Vec<_>>();
    properties.sort_by_key(|property| property_priority(&property.instance));
    if properties.is_empty() {
        return None;
    }

    Some(YandexHomeDevice {
        id: device_id.to_owned(),
        name: device_name.to_owned(),
        device_type,
        room_name,
        properties,
    })
}

// Converts one upstream property with a non-null state into a localized sensor reading.
fn parse_sensor_property(property: &Value) -> Option<YandexSensorProperty> {
    let state_val = property.pointer("/state/value")?;
    if state_val.is_null() {
        return None;
    }
    let property_type = property
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_owned();
    let instance = property
        .pointer("/parameters/instance")
        .or_else(|| property.pointer("/state/instance"))
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_owned();
    let raw_unit = property.pointer("/parameters/unit").and_then(Value::as_str);
    let unit = format_unit(raw_unit);
    let name = format_property_name(&instance);
    let formatted_value = format_value(state_val, unit.as_deref());
    let updated_at = parse_updated_at(property);

    Some(YandexSensorProperty {
        property_type,
        instance,
        name,
        value: state_val.clone(),
        unit,
        formatted_value,
        updated_at,
    })
}

// Picks the newest positive Unix timestamp and renders it as RFC 3339 UTC.
fn parse_updated_at(property: &Value) -> Option<String> {
    let seconds = property
        .get("last_updated")
        .or_else(|| property.get("state_changed_at"))
        .and_then(Value::as_f64)
        .filter(|&secs| secs > 0.0)?;
    let time = OffsetDateTime::from_unix_timestamp(seconds as i64).ok()?;
    time.format(&Rfc3339).ok()
}

// Maps Yandex unit identifiers to compact display symbols, keeping unknown suffixes.
fn format_unit(raw_unit: Option<&str>) -> Option<String> {
    match raw_unit? {
        "unit.temperature.celsius" => Some("°C".to_owned()),
        "unit.temperature.kelvin" => Some("K".to_owned()),
        "unit.percent" => Some("%".to_owned()),
        "unit.volt" => Some("В".to_owned()),
        "unit.watt" => Some("Вт".to_owned()),
        "unit.ampere" => Some("А".to_owned()),
        "unit.pressure.mmhg" => Some("мм рт. ст.".to_owned()),
        "unit.pressure.pascal" => Some("Па".to_owned()),
        "unit.pressure.bar" => Some("бар".to_owned()),
        "unit.ppm" => Some("ppm".to_owned()),
        "unit.density.mcg_m3" => Some("мкг/м³".to_owned()),
        "unit.illumination.lux" => Some("лк".to_owned()),
        "unit.meter.cubic_meter" => Some("м³".to_owned()),
        "unit.meter.kilowatt_hour" => Some("кВт·ч".to_owned()),
        other => Some(other.strip_prefix("unit.").unwrap_or(other).to_owned()),
    }
}

// Maps Yandex property instances to user-visible Russian labels.
fn format_property_name(instance: &str) -> String {
    match instance {
        "temperature" => "Температура".to_owned(),
        "humidity" => "Влажность".to_owned(),
        "battery_level" => "Заряд батареи".to_owned(),
        "co2_level" => "Уровень CO₂".to_owned(),
        "pressure" => "Давление".to_owned(),
        "voltage" => "Напряжение".to_owned(),
        "power" => "Мощность".to_owned(),
        "amperage" => "Сила тока".to_owned(),
        "pm1_density" => "PM1".to_owned(),
        "pm2.5_density" => "PM2.5".to_owned(),
        "pm10_density" => "PM10".to_owned(),
        "tvoc" => "ЛОВ (TVOC)".to_owned(),
        "water_level" => "Уровень воды".to_owned(),
        "illumination" => "Освещённость".to_owned(),
        "gas_concentration" => "Концентрация газа".to_owned(),
        "smoke_concentration" => "Концентрация дыма".to_owned(),
        "meter" => "Счётчик".to_owned(),
        "vibration" => "Вибрация".to_owned(),
        "open" => "Открытие".to_owned(),
        "motion" => "Движение".to_owned(),
        "leak" => "Протечка".to_owned(),
        "button" => "Кнопка".to_owned(),
        "voice_activity" => "Голосовая активность".to_owned(),
        "signal_level" => "Уровень сигнала".to_owned(),
        other => other.replace('_', " "),
    }
}

// Formats a state value with at most two decimal places and an optional unit suffix.
pub(super) fn format_value(value: &Value, unit: Option<&str>) -> String {
    let base = match value {
        Value::Number(num) if num.is_i64() || num.is_u64() => num.to_string(),
        Value::Number(num) => num.as_f64().map_or_else(
            || num.to_string(),
            |number| {
                let rounded = format!("{number:.2}");
                let concise = rounded.trim_end_matches('0').trim_end_matches('.');
                if concise == "-0" {
                    "0".to_owned()
                } else {
                    concise.to_owned()
                }
            },
        ),
        Value::String(s) => match s.as_str() {
            "opened" => "Открыто".to_owned(),
            "closed" => "Закрыто".to_owned(),
            "detected" => "Обнаружено".to_owned(),
            "not_detected" => "Не обнаружено".to_owned(),
            "click" => "Нажатие".to_owned(),
            "double_click" => "Двойное нажатие".to_owned(),
            "long_press" => "Удержание".to_owned(),
            "leak" => "Протечка".to_owned(),
            "dry" => "Сухо".to_owned(),
            "vibration" => "Вибрация".to_owned(),
            other => other.to_owned(),
        },
        Value::Bool(b) => {
            if *b {
                "Да".to_owned()
            } else {
                "Нет".to_owned()
            }
        }
        other => other.to_string(),
    };
    if let Some(unit) = unit {
        format!("{base} {unit}")
    } else {
        base
    }
}

// Orders the most useful climate readings before secondary diagnostics.
fn property_priority(instance: &str) -> u32 {
    match instance {
        "temperature" => 1,
        "humidity" => 2,
        "pressure" => 3,
        "co2_level" => 4,
        "pm2.5_density" => 5,
        "pm10_density" => 6,
        "pm1_density" => 7,
        "tvoc" => 8,
        "battery_level" => 9,
        "voltage" => 10,
        "power" => 11,
        "amperage" => 12,
        "water_level" => 13,
        "illumination" => 14,
        _ => 50,
    }
}
