//! Unit tests for Yandex Smart Home parsing, formatting, and OAuth configuration.

use serde_json::json;

use super::parsing::format_value;
use super::{YandexHomeClient, YandexHomeError, parse_home_devices};

#[test]
fn numeric_properties_show_at_most_two_decimal_places() {
    assert_eq!(
        format_value(&json!(8.700000000000001), Some("Вт")),
        "8.7 Вт"
    );
    assert_eq!(format_value(&json!(0.066), Some("А")), "0.07 А");
    assert_eq!(format_value(&json!(220), Some("В")), "220 В");
    assert_eq!(format_value(&json!("opened"), None), "Открыто");
}

#[test]
fn parses_home_devices_and_properties() {
    let devices = parse_home_devices(&json!({
        "rooms": [{"id": "room-1", "name": "Спальня"}],
        "devices": [
            {
                "id": "dev-1",
                "name": "Климат",
                "type": "devices.types.sensor.climate",
                "room": "room-1",
                "properties": [
                    {
                        "type": "devices.properties.float",
                        "reportable": true,
                        "retrievable": false,
                        "parameters": {"instance": "battery_level", "unit": "unit.percent"},
                        "state": {"instance": "battery_level", "value": 90},
                        "last_updated": 1700000000
                    },
                    {
                        "type": "devices.properties.float",
                        "reportable": true,
                        "retrievable": false,
                        "parameters": {"instance": "temperature", "unit": "unit.temperature.celsius"},
                        "state": {"instance": "temperature", "value": 14.1},
                        "last_updated": 1700000000
                    },
                    {
                        "type": "devices.properties.float",
                        "reportable": true,
                        "retrievable": false,
                        "parameters": {"instance": "humidity", "unit": "unit.percent"},
                        "state": {"instance": "humidity", "value": 69},
                        "last_updated": 1700000000
                    },
                    {
                        "type": "devices.properties.float",
                        "parameters": {"instance": "signal_level"},
                        "state": null
                    }
                ]
            },
            {
                "id": "dev-empty",
                "name": "Лампочка",
                "type": "devices.types.light",
                "properties": []
            }
        ]
    }));
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].name, "Климат");
    assert_eq!(devices[0].room_name.as_deref(), Some("Спальня"));
    assert_eq!(devices[0].properties.len(), 3);
    assert_eq!(devices[0].properties[0].instance, "temperature");
    assert_eq!(devices[0].properties[0].name, "Температура");
    assert_eq!(devices[0].properties[0].formatted_value, "14.1 °C");
    assert_eq!(devices[0].properties[1].instance, "humidity");
    assert_eq!(devices[0].properties[1].name, "Влажность");
    assert_eq!(devices[0].properties[1].formatted_value, "69 %");
    assert_eq!(devices[0].properties[2].instance, "battery_level");
    assert_eq!(devices[0].properties[2].name, "Заряд батареи");
    assert_eq!(devices[0].properties[2].formatted_value, "90 %");
}

#[test]
fn requires_both_oauth_environment_values() {
    assert!(YandexHomeClient::from_lookup(|_| None).unwrap().is_none());
    assert!(matches!(
        YandexHomeClient::from_lookup(
            |name| (name == super::CLIENT_ID_ENV).then_some("id".to_owned())
        ),
        Err(YandexHomeError::Unavailable)
    ));
}
