//! Deterministic release metadata, report builders, artifact paths, and file I/O helpers.

use std::path::{Path, PathBuf};

use serde::Serialize;
use sha2::{Digest, Sha256};

use super::types::{EligibilityPolicy, MobileExportConfig, MobileExportError, MobileGapReport};

/// Deterministic JSON manifest that pins the exact SQLite artifact bytes.
#[derive(Serialize)]
pub(super) struct MobileManifest {
    pub(super) manifest_schema_version: u32,
    pub(super) catalog_version: String,
    pub(super) database_schema_version: u32,
    pub(super) file: String,
    pub(super) sha256: String,
    pub(super) station_count: usize,
}

/// Machine-readable eligibility report recorded for a complete release.
#[derive(Serialize)]
pub(super) struct MobileReleaseReport {
    report_schema_version: u32,
    catalog_version: String,
    eligible_station_count: usize,
    status: String,
    eligibility: EligibilityPolicy,
    excluded_server_only_fields: Vec<String>,
}

/// Builds the complete-release eligibility report for the exported station count.
pub(super) fn release_report(config: &MobileExportConfig, count: usize) -> MobileReleaseReport {
    MobileReleaseReport {
        report_schema_version: 1,
        catalog_version: config.catalog_version.clone(),
        eligible_station_count: count,
        status: "released_complete_active_playable_catalog".to_owned(),
        eligibility: EligibilityPolicy::strict(),
        excluded_server_only_fields: excluded_fields(),
    }
}

/// Builds the truthful gap report written when the catalog is below the release gate.
pub(super) fn gap_report(config: &MobileExportConfig, count: usize) -> MobileGapReport {
    MobileGapReport {
        report_schema_version: 1,
        catalog_version: config.catalog_version.clone(),
        eligible_station_count: count,
        required_minimum_station_count: config.minimum_station_count,
        status: "gap_insufficient_eligible_stations_no_sqlite_release_created".to_owned(),
        eligibility: EligibilityPolicy::strict(),
        excluded_server_only_fields: excluded_fields(),
    }
}

/// Lists server-only fields that are intentionally excluded from SQLite output.
fn excluded_fields() -> Vec<String> {
    [
        "station_streams.health",
        "station_streams.last_probe_at",
        "station_streams.last_probe_error",
        "station_embeddings",
        "import_runs",
        "last_import_run_id",
        "created_at",
        "updated_at",
        "credentials",
        "provider-private operational metadata",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

/// Returns the immutable SQLite database artifact path for the configured release.
pub(super) fn database_path(config: &MobileExportConfig) -> PathBuf {
    config.output_dir.join(format!(
        "rockmobile-extended-{}.sqlite",
        config.catalog_version
    ))
}

/// Returns the immutable manifest artifact path for the configured release.
pub(super) fn manifest_path(config: &MobileExportConfig) -> PathBuf {
    config.output_dir.join(format!(
        "rockmobile-extended-{}.manifest.json",
        config.catalog_version
    ))
}

/// Returns the immutable eligibility report path for the configured release.
pub(super) fn eligibility_report_path(config: &MobileExportConfig) -> PathBuf {
    config.output_dir.join(format!(
        "rockmobile-extended-{}.eligibility-report.json",
        config.catalog_version
    ))
}

/// Returns the replaceable gap report path for the configured release.
pub(super) fn gap_report_path(config: &MobileExportConfig) -> PathBuf {
    config.output_dir.join(format!(
        "rockmobile-extended-{}.gap-report.json",
        config.catalog_version
    ))
}

/// Computes the lowercase SHA-256 hex digest of the exact file bytes.
pub(super) fn file_sha256(path: &Path) -> Result<String, MobileExportError> {
    let bytes = std::fs::read(path).map_err(MobileExportError::Io)?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}

/// Serializes `value` as pretty JSON and writes it only when the artifact path is new.
pub(super) fn write_json_new(path: &Path, value: &impl Serialize) -> Result<(), MobileExportError> {
    if path.exists() {
        return Err(MobileExportError::ArtifactAlreadyExists(path.to_path_buf()));
    }
    let bytes = serde_json::to_vec_pretty(value).map_err(MobileExportError::Json)?;
    std::fs::write(path, bytes).map_err(MobileExportError::Io)
}

/// Writes a reproducible diagnostic report for the latest observed eligibility state.
pub(super) fn write_json_replace(
    path: &Path,
    value: &impl Serialize,
) -> Result<(), MobileExportError> {
    let bytes = serde_json::to_vec_pretty(value).map_err(MobileExportError::Json)?;
    std::fs::write(path, bytes).map_err(MobileExportError::Io)
}
