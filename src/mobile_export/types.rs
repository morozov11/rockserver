//! Public configuration, report, outcome, and error types for mobile catalog exports.

use std::{fmt, path::PathBuf};

use serde::Serialize;

/// SQLite user-version and compatible RockMobile schema revision.
pub const MOBILE_SCHEMA_VERSION: u32 = 1;
/// Default minimum eligible row count required before a full mobile release is emitted.
pub const DEFAULT_MIN_STATION_COUNT: usize = 16_000;

/// Immutable settings for one explicit mobile export action.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MobileExportConfig {
    /// Separately versioned extended mobile release identifier.
    pub catalog_version: String,
    /// Directory in which immutable release artifacts are created.
    pub output_dir: PathBuf,
    /// Fixed guard against publishing a development-sized database as the complete catalog.
    ///
    /// This must equal [`DEFAULT_MIN_STATION_COUNT`]; it is explicit here so callers and tests
    /// cannot silently weaken the release policy.
    pub minimum_station_count: usize,
}

/// Outcome of checking an active PostgreSQL catalog for mobile-export eligibility.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MobileExportOutcome {
    /// A complete prebuilt SQLite release and its deterministic reports were written.
    Released(MobileReleaseArtifacts),
    /// The database is below the configured full-catalog gate; no SQLite artifact was created.
    Gap(MobileGapReport),
}

/// Paths and verified metadata for an immutable mobile release artifact.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MobileReleaseArtifacts {
    /// Android/Room-bundleable SQLite database.
    pub database_path: PathBuf,
    /// JSON manifest that hashes the exact SQLite bytes.
    pub manifest_path: PathBuf,
    /// Machine-readable eligibility and exclusion report.
    pub eligibility_report_path: PathBuf,
    /// Number of exported stations.
    pub station_count: usize,
    /// SHA-256 of the exact database file bytes.
    pub sha256: String,
}

/// Machine-readable evidence that no full release could truthfully be generated.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct MobileGapReport {
    /// Stable report schema revision.
    pub report_schema_version: u32,
    /// Requested extended release identifier.
    pub catalog_version: String,
    /// Actual active/playable station count in the queried PostgreSQL catalog.
    pub eligible_station_count: usize,
    /// Required count for a full release.
    pub required_minimum_station_count: usize,
    /// Explicit result that prevents a partial database from being mislabeled as complete.
    pub status: String,
    /// Deterministic SQL eligibility, primary-selection, and coexistence policy.
    pub eligibility: EligibilityPolicy,
    /// Server-only fields intentionally absent from any SQLite output.
    pub excluded_server_only_fields: Vec<String>,
}

/// Deterministic eligibility policy recorded with every result.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct EligibilityPolicy {
    /// Station must not be provider-scoped soft-retired.
    pub station_active: bool,
    /// Primary stream must not be provider-scoped soft-retired.
    pub primary_stream_active: bool,
    /// Exactly one explicit active primary stream is required.
    pub exactly_one_primary_stream: bool,
    /// Stream URL must be non-empty and use HTTP or HTTPS.
    pub http_stream_url: bool,
    /// Rows are ordered by immutable RockServer station ID.
    pub ordering: String,
    /// No name/URL cross-provider merge is performed.
    pub deduplication: String,
}

impl EligibilityPolicy {
    /// Returns the fixed strict policy shared by release and gap reports.
    pub(super) fn strict() -> Self {
        Self {
            station_active: true,
            primary_stream_active: true,
            exactly_one_primary_stream: true,
            http_stream_url: true,
            ordering: "stations.id ASC".to_owned(),
            deduplication: "one row per stable stations.id; no cross-provider name or URL merge"
                .to_owned(),
        }
    }
}

/// Errors that are safe to display from the explicit export command.
#[derive(Debug)]
pub enum MobileExportError {
    /// PostgreSQL could not be queried.
    PostgreSql(sqlx::Error),
    /// SQLite could not be created or verified.
    Sqlite(sqlx::Error),
    /// Artifact directory or manifest could not be written.
    Io(std::io::Error),
    /// JSON serialization of deterministic metadata failed.
    Json(serde_json::Error),
    /// Export settings could create ambiguous or unsafe artifact paths.
    InvalidConfig(&'static str),
    /// The selected immutable artifact path already exists.
    ArtifactAlreadyExists(PathBuf),
    /// SQLite verification found an invariant violation.
    Verification(&'static str),
}

impl fmt::Display for MobileExportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PostgreSql(_) => formatter.write_str("PostgreSQL mobile-export query failed"),
            Self::Sqlite(_) => formatter.write_str("SQLite mobile-export write failed"),
            Self::Io(_) => formatter.write_str("mobile-export artifact I/O failed"),
            Self::Json(_) => formatter.write_str("mobile-export metadata serialization failed"),
            Self::InvalidConfig(message) => {
                write!(formatter, "mobile-export configuration invalid: {message}")
            }
            Self::ArtifactAlreadyExists(path) => write!(
                formatter,
                "mobile-export artifact already exists: {}",
                path.display()
            ),
            Self::Verification(message) => {
                write!(formatter, "mobile-export verification failed: {message}")
            }
        }
    }
}

impl std::error::Error for MobileExportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::PostgreSql(error) | Self::Sqlite(error) => Some(error),
            Self::Io(error) => Some(error),
            Self::Json(error) => Some(error),
            Self::InvalidConfig(_) | Self::ArtifactAlreadyExists(_) | Self::Verification(_) => None,
        }
    }
}
