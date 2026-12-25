//! Persistent catalog implementations and environment-driven backend selection.

mod account_postgres;
mod admin_postgres;
mod device_control_postgres;
mod embedding_version;
mod ha_bridge_postgres;
mod import_postgres;
mod listening_postgres;
mod personal_data_postgres;
mod postgres;
mod recording_postgres;
mod search_postgres;

use std::{env, io, sync::Arc};

pub use crate::account_cleanup::{
    CleanupAccount, CleanupActionResult, CleanupCounts, CleanupDependency, CleanupError,
    CleanupPreview,
};
pub use account_postgres::{AdminDeviceReadModel, EncryptedYandexHomeToken, PostgresAccountStore};
pub use admin_postgres::PostgresAdminStore;
pub use device_control_postgres::PostgresDeviceControlStore;
pub use embedding_version::{
    EMBEDDINGS_DIMENSION, EMBEDDINGS_MODEL, EMBEDDINGS_VERSION, EmbeddingVersionStore,
    MAX_BATCH_STATIONS, PendingStationEmbedding, WrittenStationEmbedding, embeddings_table_name,
    station_fields_hash,
};
pub use ha_bridge_postgres::PostgresHaBridgeStore;
pub use import_postgres::{OwnedCatalogReplacement, PostgresImportStore};
pub use listening_postgres::PostgresListeningStore;
pub use personal_data_postgres::PostgresPersonalDataStore;
pub use postgres::PostgresStationRepository;
pub use recording_postgres::PostgresRecordingStore;
pub use search_postgres::{ann_branch, executed_branches};

use crate::search::StationRepository;
use crate::search::taxonomy::{GenreRow, GenreTaxonomy, GenreTaxonomySource};
use async_trait::async_trait;

/// PostgreSQL source for the current controlled genre vocabulary.
pub struct PostgresGenreTaxonomySource {
    pool: sqlx::PgPool,
}

impl PostgresGenreTaxonomySource {
    /// Reuses a migrated PostgreSQL pool for request-time taxonomy reads.
    pub fn from_pool(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl GenreTaxonomySource for PostgresGenreTaxonomySource {
    async fn load(&self) -> Result<GenreTaxonomy, String> {
        load_genre_hierarchy(&self.pool)
            .await
            .map_err(|error| error.to_string())
    }
}

/// Environment variable that enables the PostgreSQL catalog backend.
pub const DATABASE_URL_ENV: &str = "DATABASE_URL";

/// Selects and initializes the catalog backend from the process environment.
///
/// PostgreSQL migrations and the pinned-catalog activation are applied before the backend is returned.
/// A missing database URL is a startup configuration error; the in-memory catalog is reserved for
/// isolated unit tests and is never selected by the service process.
pub async fn repository_from_env()
-> Result<Arc<dyn StationRepository + Send + Sync>, crate::search::RepositoryError> {
    match env::var(DATABASE_URL_ENV) {
        Ok(database_url) if !database_url.trim().is_empty() => {
            let repository = PostgresStationRepository::connect(&database_url).await?;
            tracing::info!(backend = "postgresql", "station repository selected");
            Ok(Arc::new(repository))
        }
        Ok(_) | Err(env::VarError::NotPresent) => Err(crate::search::RepositoryError::new(
            "configuration",
            io::Error::other("DATABASE_URL is required"),
        )),
        Err(error) => Err(crate::search::RepositoryError::new("configuration", error)),
    }
}

/// Loads the genre taxonomy from PostgreSQL, falling back to the compiled-in defaults on error.
pub async fn taxonomy_from_pool(pool: &sqlx::PgPool) -> GenreTaxonomy {
    match load_genre_hierarchy(pool).await {
        Ok(taxonomy) if taxonomy.is_usable() => {
            tracing::info!(
                source = "db",
                version = %taxonomy.version(),
                tags = taxonomy.canonical_tags().len(),
                prompt_tags = taxonomy.prompt_tags().len(),
                "genre taxonomy loaded from database"
            );
            taxonomy
        }
        other => {
            let fallback = GenreTaxonomy::builtin();
            tracing::warn!(
                source = "fallback",
                version = %fallback.version(),
                tags = fallback.canonical_tags().len(),
                prompt_tags = fallback.prompt_tags().len(),
                error = ?other.err(),
                "genre taxonomy unavailable; using builtin fallback"
            );
            fallback
        }
    }
}

async fn load_genre_hierarchy(pool: &sqlx::PgPool) -> Result<GenreTaxonomy, sqlx::Error> {
    let rows = sqlx::query_as::<_, GenreHierarchyRow>(
        "SELECT tag, parent_tag, is_canonical FROM genre_hierarchy ORDER BY tag LIMIT 2049",
    )
    .fetch_all(pool)
    .await?;

    if rows.len() > 2048 {
        return Err(sqlx::Error::Protocol(
            "genre taxonomy exceeds 2048 rows".into(),
        ));
    }

    let genre_rows: Vec<GenreRow> = rows
        .into_iter()
        .map(|r| GenreRow {
            tag: r.tag,
            parent_tag: r.parent_tag,
            is_canonical: r.is_canonical,
        })
        .collect();

    Ok(GenreTaxonomy::from_rows(genre_rows))
}

#[derive(sqlx::FromRow)]
struct GenreHierarchyRow {
    tag: String,
    parent_tag: Option<String>,
    is_canonical: bool,
}

/// Updates stream health for a batch of station streams after probe results.
pub async fn update_stream_health(
    pool: &sqlx::PgPool,
    stream_url: &str,
    healthy: bool,
    error_message: Option<&str>,
) -> Result<(), sqlx::Error> {
    let health = if healthy { "healthy" } else { "degraded" };
    sqlx::query(
        r#"
UPDATE station_streams
SET health = $1,
    last_probe_at = now(),
    last_probe_error = $2,
    updated_at = now()
WHERE stream_url = $3
"#,
    )
    .bind(health)
    .bind(error_message)
    .bind(stream_url)
    .execute(pool)
    .await?;
    Ok(())
}

/// Returns stream URLs that need probing, ordered by oldest probe first.
pub async fn streams_to_probe(pool: &sqlx::PgPool, limit: i64) -> Result<Vec<String>, sqlx::Error> {
    let rows = sqlx::query_scalar::<_, String>(
        "SELECT stream_url FROM station_streams ORDER BY last_probe_at NULLS FIRST, id LIMIT $1",
    )
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}
