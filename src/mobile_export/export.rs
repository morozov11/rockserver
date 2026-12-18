//! Export orchestration over PostgreSQL and immutable SQLite release artifacts.

use sqlx::{FromRow, PgPool};

use super::{
    report::{
        MobileManifest, database_path, eligibility_report_path, file_sha256, gap_report,
        gap_report_path, manifest_path, release_report, write_json_new, write_json_replace,
    },
    sqlite::{verify_sqlite_database, write_sqlite_database},
    types::{
        DEFAULT_MIN_STATION_COUNT, MOBILE_SCHEMA_VERSION, MobileExportConfig, MobileExportError,
        MobileExportOutcome, MobileReleaseArtifacts,
    },
};

/// Raw station row fetched from PostgreSQL before SQLite normalization.
#[derive(Debug, FromRow)]
pub(super) struct PostgresMobileStation {
    pub(super) station_id: String,
    pub(super) source: String,
    pub(super) source_station_id: String,
    pub(super) name: String,
    pub(super) tags: Vec<String>,
    pub(super) country_code: Option<String>,
    pub(super) language: Option<String>,
    pub(super) homepage_url: Option<String>,
    pub(super) stream_url: String,
    pub(super) codec: Option<String>,
    pub(super) bitrate_kbps: Option<i32>,
}

// Eligibility is decided in SQL so only active, playable, uniquely-primary stations are exported.
const ELIGIBLE_STATIONS_SQL: &str = r#"
SELECT
    s.id AS station_id,
    s.source,
    s.source_station_id,
    s.name,
    s.tags,
    s.country_code,
    s.language,
    s.homepage_url,
    ss.stream_url,
    ss.codec,
    ss.bitrate_kbps
FROM stations AS s
JOIN station_streams AS ss ON ss.station_id = s.id
WHERE s.retired_at IS NULL
  AND ss.retired_at IS NULL
  AND ss.is_primary
  AND btrim(ss.stream_url) <> ''
  AND lower(ss.stream_url) ~ '^https?://'
  AND 1 = (
      SELECT COUNT(*)
      FROM station_streams AS candidate
      WHERE candidate.station_id = s.id
        AND candidate.retired_at IS NULL
        AND candidate.is_primary
  )
ORDER BY s.id ASC
"#;

/// Exports a complete active/playable PostgreSQL catalog or writes a truthful deterministic gap report.
pub async fn export_mobile_catalog(
    pool: &PgPool,
    config: &MobileExportConfig,
) -> Result<MobileExportOutcome, MobileExportError> {
    validate_config(config)?;
    let stations = fetch_eligible_stations(pool).await?;
    if stations.len() < config.minimum_station_count {
        let report = gap_report(config, stations.len());
        let report_path = gap_report_path(config);
        // A gap report describes the current database, so reruns replace it rather than making
        // the release command fail on stale diagnostic evidence. Complete release artifacts stay
        // immutable below.
        write_json_replace(&report_path, &report)?;
        return Ok(MobileExportOutcome::Gap(report));
    }

    let database_path = database_path(config);
    let manifest_path = manifest_path(config);
    let report_path = eligibility_report_path(config);
    for path in [&database_path, &manifest_path, &report_path] {
        if path.exists() {
            return Err(MobileExportError::ArtifactAlreadyExists(path.clone()));
        }
    }
    write_sqlite_database(&database_path, &config.catalog_version, &stations).await?;
    let sha256 = file_sha256(&database_path)?;
    verify_sqlite_database(&database_path, stations.len(), &config.catalog_version).await?;
    let manifest = MobileManifest {
        manifest_schema_version: 1,
        catalog_version: config.catalog_version.clone(),
        database_schema_version: MOBILE_SCHEMA_VERSION,
        file: database_path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        sha256: sha256.clone(),
        station_count: stations.len(),
    };
    write_json_new(&manifest_path, &manifest)?;
    let report = release_report(config, stations.len());
    write_json_new(&report_path, &report)?;
    Ok(MobileExportOutcome::Released(MobileReleaseArtifacts {
        database_path,
        manifest_path,
        eligibility_report_path: report_path,
        station_count: stations.len(),
        sha256,
    }))
}

/// Fetches all active, playable stations with exactly one live primary stream.
async fn fetch_eligible_stations(
    pool: &PgPool,
) -> Result<Vec<PostgresMobileStation>, MobileExportError> {
    sqlx::query_as(ELIGIBLE_STATIONS_SQL)
        .fetch_all(pool)
        .await
        .map_err(MobileExportError::PostgreSql)
}

/// Validates the release identifier and fixed gate, then ensures the output directory exists.
pub(super) fn validate_config(config: &MobileExportConfig) -> Result<(), MobileExportError> {
    if config.catalog_version.is_empty()
        || config.catalog_version.len() > 80
        || !config
            .catalog_version
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
    {
        return Err(MobileExportError::InvalidConfig(
            "catalog version must be a safe release identifier",
        ));
    }
    if config.minimum_station_count != DEFAULT_MIN_STATION_COUNT {
        return Err(MobileExportError::InvalidConfig(
            "minimum station count must equal the fixed complete-catalog release gate",
        ));
    }
    std::fs::create_dir_all(&config.output_dir).map_err(MobileExportError::Io)
}
