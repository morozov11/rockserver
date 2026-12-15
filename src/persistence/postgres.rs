//! PostgreSQL implementation of the station repository boundary: connection
//! lifecycle, catalog listings, and the delegation to the fused station search.

use async_trait::async_trait;
use sqlx::{FromRow, PgPool, postgres::PgPoolOptions};

use super::search_postgres;
use crate::search::{
    Embedding, RankedCandidate, RankedStation, RepositoryError, SearchConstraints, SearchQuery,
    Station, StationHealth, StationRepository,
};

static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!();

/// PostgreSQL-backed station catalog with startup migrations and seeded development data.
#[derive(Clone, Debug)]
pub struct PostgresStationRepository {
    pool: PgPool,
}

impl PostgresStationRepository {
    /// Connects to PostgreSQL and applies all pending versioned migrations.
    pub async fn connect(database_url: &str) -> Result<Self, RepositoryError> {
        let pool = PgPoolOptions::new()
            .max_connections(10)
            .connect(database_url)
            .await
            .map_err(|error| RepositoryError::new("connection", error))?;

        if let Err(error) = MIGRATOR.run(&pool).await {
            pool.close().await;
            return Err(RepositoryError::new("migration", error));
        }

        let has_active_stations = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM stations WHERE retired_at IS NULL)",
        )
        .fetch_one(&pool)
        .await
        .map_err(|error| RepositoryError::new("catalog presence check", error))?;
        if !has_active_stations {
            let catalog = crate::catalog::PinnedSharedCatalog::load()
                .map_err(|error| RepositoryError::new("shared catalog preflight", error))?;
            super::PostgresImportStore::from_pool(pool.clone())
                .activate_shared_catalog(&catalog)
                .await
                .map_err(|error| RepositoryError::new("shared catalog activation", error))?;
        }

        Ok(Self { pool })
    }

    /// Closes this repository's shared connection pool after in-flight work completes.
    pub async fn close(&self) {
        self.pool.close().await;
    }

    /// Unthresholded fused candidates in search order: every candidate of the
    /// branch budgets the page search would use, ordered exactly as [`Self::search`].
    ///
    /// Evaluators use it to sweep relevance thresholds offline in one pass.
    pub async fn search_candidates(
        &self,
        query: &SearchQuery,
        constraints: &SearchConstraints,
        embedding: Option<&Embedding>,
    ) -> Result<Vec<RankedCandidate>, RepositoryError> {
        search_postgres::candidates(&self.pool, query, constraints, embedding).await
    }

    /// Plan of the production search statement for one page request; with
    /// `analyze` the statement executes and the plan carries timings.
    pub async fn explain_search(
        &self,
        query: &SearchQuery,
        constraints: &SearchConstraints,
        embedding: Option<&Embedding>,
        analyze: bool,
    ) -> Result<Vec<String>, RepositoryError> {
        search_postgres::explain(&self.pool, query, constraints, embedding, analyze).await
    }
}

#[async_trait]
impl StationRepository for PostgresStationRepository {
    /// Runs the fused search: candidates are ranked per branch and fused in SQL,
    /// and each returned score is recomputed in Rust from the branch ranks.
    async fn search(
        &self,
        query: &SearchQuery,
        constraints: &SearchConstraints,
        embedding: Option<&Embedding>,
    ) -> Result<Vec<RankedStation>, RepositoryError> {
        search_postgres::search(&self.pool, query, constraints, embedding).await
    }

    async fn check_readiness(&self) -> Result<(), RepositoryError> {
        sqlx::query_scalar::<_, i32>("SELECT 1")
            .fetch_one(&self.pool)
            .await
            .map(|_| ())
            .map_err(|error| RepositoryError::new("readiness check", error))
    }

    async fn list_public(
        &self,
        after_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Station>, RepositoryError> {
        sqlx::query_as::<_, PublicStationRow>("SELECT s.id, s.name, ss.stream_url, s.homepage_url, COALESCE(i.status = 'ready', false) AS favicon_ready, s.tags, s.language, s.country_code, ss.codec, ss.bitrate_kbps, ss.health FROM stations s JOIN station_streams ss ON ss.station_id = s.id AND ss.is_primary LEFT JOIN station_icons i ON i.station_id = s.id WHERE ($1::text IS NULL OR s.id > $1) ORDER BY s.id LIMIT $2")
            .bind(after_id).bind(i64::try_from(limit).unwrap_or(50)).fetch_all(&self.pool).await
            .map_err(|error| RepositoryError::new("public catalog listing", error))?
            .into_iter().map(Station::try_from).collect::<Result<Vec<_>, _>>().map_err(|error| RepositoryError::new("public catalog row conversion", error))
    }

    async fn list_admin(
        &self,
        query: Option<&str>,
        after_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Station>, RepositoryError> {
        sqlx::query_as::<_, PublicStationRow>(
            "SELECT s.id, s.name, ss.stream_url, s.homepage_url, COALESCE(i.status = 'ready', false) AS favicon_ready, s.tags, s.language, s.country_code, ss.codec, ss.bitrate_kbps, ss.health \
             FROM stations s JOIN station_streams ss ON ss.station_id = s.id AND ss.is_primary \
             LEFT JOIN station_icons i ON i.station_id = s.id \
             WHERE s.retired_at IS NULL AND ($1::text IS NULL OR lower(s.name) LIKE '%' || lower($1) || '%' OR EXISTS (SELECT 1 FROM unnest(s.tags) AS tag WHERE lower(tag) LIKE '%' || lower($1) || '%')) \
             AND ($2::text IS NULL OR s.id > $2) ORDER BY s.id LIMIT $3",
        )
        .bind(query)
        .bind(after_id)
        .bind(i64::try_from(limit).unwrap_or(50))
        .fetch_all(&self.pool)
        .await
        .map_err(|error| RepositoryError::new("administrator catalog listing", error))?
        .into_iter()
        .map(Station::try_from)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| RepositoryError::new("administrator catalog row conversion", error))
    }

    async fn get_public(&self, id: &str) -> Result<Option<Station>, RepositoryError> {
        sqlx::query_as::<_, PublicStationRow>("SELECT s.id, s.name, ss.stream_url, s.homepage_url, COALESCE(i.status = 'ready', false) AS favicon_ready, s.tags, s.language, s.country_code, ss.codec, ss.bitrate_kbps, ss.health FROM stations s JOIN station_streams ss ON ss.station_id = s.id AND ss.is_primary AND ss.retired_at IS NULL LEFT JOIN station_icons i ON i.station_id = s.id WHERE s.id = $1 AND s.retired_at IS NULL")
            .bind(id).fetch_optional(&self.pool).await.map_err(|error| RepositoryError::new("public catalog get", error))?
            .map(Station::try_from).transpose().map_err(|error| RepositoryError::new("public catalog row conversion", error))
    }
}

#[derive(Debug, FromRow)]
struct PublicStationRow {
    id: String,
    name: String,
    stream_url: String,
    homepage_url: Option<String>,
    favicon_ready: bool,
    tags: Vec<String>,
    language: Option<String>,
    country_code: Option<String>,
    codec: Option<String>,
    bitrate_kbps: Option<i32>,
    health: String,
}

impl TryFrom<PublicStationRow> for Station {
    type Error = RowConversionError;
    fn try_from(row: PublicStationRow) -> Result<Self, Self::Error> {
        let health = match row.health.as_str() {
            "healthy" => StationHealth::Healthy,
            "degraded" => StationHealth::Degraded,
            "unknown" => StationHealth::Unknown,
            _ => return Err(RowConversionError::InvalidHealth(row.health)),
        };
        let favicon_url = row
            .favicon_ready
            .then(|| format!("/api/v1/stations/{}/icon", row.id));
        Ok(Station {
            id: row.id,
            name: row.name,
            stream_url: row.stream_url,
            homepage_url: row.homepage_url,
            favicon_url,
            tags: row.tags,
            language: row.language,
            country_code: row.country_code,
            codec: row.codec,
            bitrate_kbps: row
                .bitrate_kbps
                .map(|value| u32::try_from(value).map_err(|_| RowConversionError::InvalidBitrate))
                .transpose()?,
            health,
        })
    }
}

/// A station row whose catalog columns cannot be represented in the domain.
#[derive(Debug)]
pub(super) enum RowConversionError {
    InvalidBitrate,
    InvalidHealth(String),
    InvalidRank,
    NoBranch,
    BelowThreshold,
}

impl std::fmt::Display for RowConversionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidBitrate => formatter.write_str("database bitrate cannot fit in u32"),
            Self::InvalidHealth(value) => {
                write!(formatter, "unknown database health value {value:?}")
            }
            Self::InvalidRank => formatter.write_str("database branch rank is not a positive int"),
            Self::NoBranch => formatter.write_str("database search row belongs to no branch"),
            Self::BelowThreshold => {
                formatter.write_str("database search row is below the relevance threshold")
            }
        }
    }
}

impl std::error::Error for RowConversionError {}
