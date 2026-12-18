//! Yandex Smart Home OAuth and read-only temperature sensor client.
//!
//! The module separates public sensor/error models (`types`), deterministic
//! response parsing (`parsing`), and OAuth plus HTTP reads (`client`).

mod client;
mod parsing;
mod types;

#[cfg(test)]
mod tests;

pub use client::{CLIENT_ID_ENV, CLIENT_SECRET_ENV, YandexHomeClient};
pub use parsing::parse_home_devices;
pub use types::{YandexHomeDevice, YandexHomeError, YandexSensorProperty, YandexTemperatureSensor};
