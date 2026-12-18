//! Owner-scoped dashboard read model for Weather, PC and Home sections.
//!
//! The module separates the bounded JSON contract ([`model`]), server-configurable PC
//! mapping ([`config`]), deterministic normalization ([`builder`]), and owner-scoped
//! orchestration over the shared HA/Yandex reads ([`service`]).

/// Deterministic input normalization and dashboard snapshot construction.
pub mod builder;
/// Server-configurable PC card selection mapped to private HA entity IDs.
pub mod config;
/// Versioned bounded dashboard snapshot DTOs and contract limits.
pub mod model;
/// Content ETags and monotonic owner-scoped snapshot revisions.
pub mod revision;
/// Owner-scoped dashboard read service.
pub mod service;

pub use builder::{HaReadState, YandexReadState, build_snapshot};
pub use config::{DashboardConfig, PC_SENSORS_ENV, PcCardSpec, default_pc_cards};
pub use model::{
    DASHBOARD_VERSION, DashboardSnapshot, DeviceDashboardSnapshot, ForecastPeriod,
    MAX_CONDITION_CHARS, MAX_FORECAST_PERIODS, MAX_REASON_CHARS, MAX_SECTION_ITEMS, MAX_TEXT_CHARS,
    MAX_UNIT_CHARS, SectionStatus, SensorCard, SensorFreshness, SensorQuality, SensorSection,
    SensorSource, WeatherCurrent, WeatherSection, WeatherUnits,
};
pub use revision::{DashboardRevisions, snapshot_etag};
pub use service::DashboardService;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
