//! Public Yandex Smart Home sensor models and sanitized error types.

use std::fmt;

use serde_json::Value;

/// A safe sensor property with its value, unit, and timestamp.
#[derive(Clone, Debug, PartialEq)]
pub struct YandexSensorProperty {
    /// Internal property type, e.g. "devices.properties.float" or "devices.properties.event".
    pub property_type: String,
    /// Property instance identifier, e.g. "temperature", "humidity", "battery_level".
    pub instance: String,
    /// Human-friendly localized name, e.g. "Температура", "Влажность", "Заряд батареи".
    pub name: String,
    /// Numeric or string sensor value.
    pub value: Value,
    /// Human-friendly unit symbol, e.g. "°C", "%", "В", "Вт", "А".
    pub unit: Option<String>,
    /// Pre-formatted string value with unit, e.g. "14.1 °C", "69 %", "90 %", "220 В".
    pub formatted_value: String,
    /// Last update in RFC 3339 format if available.
    pub updated_at: Option<String>,
}

/// A device in the user's Yandex Smart Home with its collected sensor properties.
#[derive(Clone, Debug, PartialEq)]
pub struct YandexHomeDevice {
    /// Device identifier assigned by Yandex.
    pub id: String,
    /// User-assigned device name, e.g. "Климат", "Температура", "Увлажнитель".
    pub name: String,
    /// Yandex device type, e.g. "devices.types.sensor.climate", "devices.types.humidifier".
    pub device_type: Option<String>,
    /// User-visible room name when assigned to a room.
    pub room_name: Option<String>,
    /// All sensor properties with available readings.
    pub properties: Vec<YandexSensorProperty>,
}

/// A safe temperature reading returned to a signed-in Rock account.
#[derive(Clone, Debug, PartialEq)]
pub struct YandexTemperatureSensor {
    /// User-visible device name supplied by Yandex Smart Home.
    pub device_name: String,
    /// User-visible room name when the device belongs to a room.
    pub room_name: Option<String>,
    /// Current numeric temperature in the unit reported by Yandex.
    pub temperature: f64,
    /// Source unit restricted to Celsius or Kelvin.
    pub unit: &'static str,
    /// Last source update in RFC 3339 UTC form when supplied by Yandex.
    pub updated_at: Option<String>,
}

/// Safe failures that never contain OAuth credentials or provider response bodies.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum YandexHomeError {
    /// The configuration is absent or only partially supplied.
    Unavailable,
    /// The OAuth callback did not contain a usable authorization code.
    InvalidAuthorizationCode,
    /// OAuth rejected the code or the saved token no longer grants access.
    AuthorizationRejected,
    /// The upstream service failed or returned an unusable payload.
    UpstreamUnavailable,
    /// Stored ciphertext could not be authenticated with the configured application secret.
    StoredTokenInvalid,
}

impl fmt::Display for YandexHomeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Unavailable => "Yandex Smart Home is unavailable",
            Self::InvalidAuthorizationCode => "Yandex OAuth callback is invalid",
            Self::AuthorizationRejected => "Yandex authorization was rejected",
            Self::UpstreamUnavailable => "Yandex Smart Home is temporarily unavailable",
            Self::StoredTokenInvalid => "stored Yandex authorization is invalid",
        })
    }
}

impl std::error::Error for YandexHomeError {}
