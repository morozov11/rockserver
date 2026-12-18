//! SQLite artifact schema, row writing, normalization, and post-write verification.

use std::{collections::BTreeSet, path::Path};

use sqlx::{
    Connection,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqliteSynchronous},
};

use super::{
    export::PostgresMobileStation,
    types::{MOBILE_SCHEMA_VERSION, MobileExportError},
};

const SQLITE_PRAGMA_SQL: &str =
    "PRAGMA page_size = 4096; PRAGMA application_id = 1381124436; PRAGMA user_version = 1;";

const SQLITE_SCHEMA_SQL: &str = r#"
CREATE TABLE catalog_metadata (
    catalog_version TEXT NOT NULL,
    schema_version INTEGER NOT NULL,
    station_count INTEGER NOT NULL CHECK (station_count >= 0)
) STRICT;
CREATE TABLE stations (
    station_id TEXT PRIMARY KEY,
    source TEXT NOT NULL,
    source_station_id TEXT NOT NULL,
    name TEXT NOT NULL,
    normalized_name TEXT NOT NULL,
    tags_json TEXT NOT NULL,
    normalized_tags TEXT NOT NULL,
    country_code TEXT,
    language TEXT,
    homepage_url TEXT,
    favicon_url TEXT,
    stream_url TEXT NOT NULL,
    codec TEXT,
    bitrate_kbps INTEGER
) STRICT;
CREATE UNIQUE INDEX stations_source_identity_idx ON stations(source, source_station_id);
CREATE INDEX stations_normalized_name_idx ON stations(normalized_name, station_id);
CREATE INDEX stations_normalized_tags_idx ON stations(normalized_tags, station_id);
CREATE VIRTUAL TABLE station_search USING fts5(
    station_id UNINDEXED,
    normalized_name,
    normalized_tags,
    tokenize = 'unicode61 remove_diacritics 2'
);
"#;

/// Creates the complete SQLite artifact with metadata, stations, and FTS search rows.
pub(super) async fn write_sqlite_database(
    path: &Path,
    catalog_version: &str,
    stations: &[PostgresMobileStation],
) -> Result<(), MobileExportError> {
    let mut connection = open_writable_sqlite(path).await?;
    initialize_sqlite_schema(&mut connection).await?;
    let mut transaction = connection
        .begin()
        .await
        .map_err(MobileExportError::Sqlite)?;
    insert_catalog_metadata(&mut transaction, catalog_version, stations.len()).await?;
    for station in stations {
        insert_station(&mut transaction, station).await?;
    }
    transaction
        .commit()
        .await
        .map_err(MobileExportError::Sqlite)?;
    sqlx::query("VACUUM")
        .execute(&mut connection)
        .await
        .map_err(MobileExportError::Sqlite)?;
    connection.close().await.map_err(MobileExportError::Sqlite)
}

/// Opens a fresh writable SQLite connection with deterministic durability settings.
async fn open_writable_sqlite(path: &Path) -> Result<sqlx::SqliteConnection, MobileExportError> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Delete)
        .synchronous(SqliteSynchronous::Full)
        .foreign_keys(true);
    sqlx::SqliteConnection::connect_with(&options)
        .await
        .map_err(MobileExportError::Sqlite)
}

/// Applies page/application pragmas and creates the strict schema plus FTS index.
async fn initialize_sqlite_schema(
    connection: &mut sqlx::SqliteConnection,
) -> Result<(), MobileExportError> {
    sqlx::query(SQLITE_PRAGMA_SQL)
        .execute(&mut *connection)
        .await
        .map_err(MobileExportError::Sqlite)?;
    sqlx::query(SQLITE_SCHEMA_SQL)
        .execute(&mut *connection)
        .await
        .map_err(MobileExportError::Sqlite)?;
    Ok(())
}

/// Inserts the singleton catalog metadata row for this release.
async fn insert_catalog_metadata(
    connection: &mut sqlx::SqliteConnection,
    catalog_version: &str,
    station_count: usize,
) -> Result<(), MobileExportError> {
    sqlx::query(
        "INSERT INTO catalog_metadata (catalog_version, schema_version, station_count) VALUES (?, ?, ?)",
    )
    .bind(catalog_version)
    .bind(MOBILE_SCHEMA_VERSION as i64)
    .bind(station_count as i64)
    .execute(&mut *connection)
    .await
    .map_err(MobileExportError::Sqlite)?;
    Ok(())
}

/// Inserts one station row and its corresponding FTS search row.
async fn insert_station(
    connection: &mut sqlx::SqliteConnection,
    station: &PostgresMobileStation,
) -> Result<(), MobileExportError> {
    let normalized_name = normalize_name(&station.name);
    let tags = normalize_tags(&station.tags);
    let tags_json = serde_json::to_string(&tags).map_err(MobileExportError::Json)?;
    let normalized_tags = tags.join(" ");
    sqlx::query(
        "INSERT INTO stations (station_id, source, source_station_id, name, normalized_name, tags_json, normalized_tags, country_code, language, homepage_url, favicon_url, stream_url, codec, bitrate_kbps) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NULL, ?, ?, ?)",
    )
    .bind(&station.station_id).bind(&station.source).bind(&station.source_station_id)
    .bind(&station.name).bind(&normalized_name).bind(&tags_json).bind(&normalized_tags)
    .bind(&station.country_code).bind(&station.language).bind(&station.homepage_url)
    .bind(&station.stream_url).bind(&station.codec).bind(station.bitrate_kbps)
    .execute(&mut *connection).await.map_err(MobileExportError::Sqlite)?;
    sqlx::query(
        "INSERT INTO station_search (station_id, normalized_name, normalized_tags) VALUES (?, ?, ?)",
    )
    .bind(&station.station_id)
    .bind(&normalized_name)
    .bind(&normalized_tags)
    .execute(&mut *connection)
    .await
    .map_err(MobileExportError::Sqlite)?;
    Ok(())
}

/// Reopens the written artifact read-only and checks integrity, metadata, and FTS counts.
pub(super) async fn verify_sqlite_database(
    path: &Path,
    expected_count: usize,
    expected_version: &str,
) -> Result<(), MobileExportError> {
    let options = SqliteConnectOptions::new().filename(path).read_only(true);
    let mut connection = sqlx::SqliteConnection::connect_with(&options)
        .await
        .map_err(MobileExportError::Sqlite)?;
    let integrity = sqlx::query_scalar::<_, String>("PRAGMA integrity_check")
        .fetch_one(&mut connection)
        .await
        .map_err(MobileExportError::Sqlite)?;
    if integrity != "ok" {
        return Err(MobileExportError::Verification(
            "PRAGMA integrity_check did not return ok",
        ));
    }
    let version = sqlx::query_scalar::<_, i64>("PRAGMA user_version")
        .fetch_one(&mut connection)
        .await
        .map_err(MobileExportError::Sqlite)?;
    if version != MOBILE_SCHEMA_VERSION as i64 {
        return Err(MobileExportError::Verification(
            "SQLite user_version mismatched",
        ));
    }
    let count = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM stations")
        .fetch_one(&mut connection)
        .await
        .map_err(MobileExportError::Sqlite)?;
    let metadata = sqlx::query_as::<_, (String, i64)>(
        "SELECT catalog_version, station_count FROM catalog_metadata",
    )
    .fetch_one(&mut connection)
    .await
    .map_err(MobileExportError::Sqlite)?;
    if count != expected_count as i64
        || metadata.0 != expected_version
        || metadata.1 != expected_count as i64
    {
        return Err(MobileExportError::Verification(
            "SQLite metadata or station count mismatched",
        ));
    }
    let fts_count = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM station_search")
        .fetch_one(&mut connection)
        .await
        .map_err(MobileExportError::Sqlite)?;
    if fts_count != count {
        return Err(MobileExportError::Verification(
            "SQLite FTS index row count mismatched",
        ));
    }
    connection.close().await.map_err(MobileExportError::Sqlite)
}

/// Collapses whitespace and lowercases text for deterministic mobile search keys.
pub(super) fn normalize_name(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Normalizes, drops empty values, sorts, and deduplicates tags.
pub(super) fn normalize_tags(values: &[String]) -> Vec<String> {
    values
        .iter()
        .map(|value| normalize_name(value))
        .filter(|value| !value.is_empty())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}
