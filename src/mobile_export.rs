//! Deterministic, sanitized SQLite release export for RockMobile.
//!
//! The export deliberately contains only client discovery and playback fields. It never copies
//! health/probe data, embeddings, import-run metadata, credentials, or provider-private
//! operational data from PostgreSQL.

mod export;
mod report;
mod sqlite;
mod types;

pub use export::export_mobile_catalog;
pub use types::{
    DEFAULT_MIN_STATION_COUNT, EligibilityPolicy, MOBILE_SCHEMA_VERSION, MobileExportConfig,
    MobileExportError, MobileExportOutcome, MobileGapReport, MobileReleaseArtifacts,
};

#[cfg(test)]
mod tests;
