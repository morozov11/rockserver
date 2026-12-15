//! PostgreSQL station search: four ranked candidate branches fused by reciprocal
//! rank fusion inside SQL. Every returned score is recomputed in Rust from the
//! branch ranks by the shared fusion function, so both repositories publish one
//! score definition and the SQL-side threshold and ordering equal the Rust ones.

use std::time::Instant;

use sqlx::{FromRow, PgPool, Postgres, postgres::PgArguments};

use super::embedding_version::{EMBEDDINGS_DIMENSION, EMBEDDINGS_MODEL};
use super::postgres::RowConversionError;
use crate::search::{
    BranchRanks, BranchSet, Embedding, MIN_RELEVANCE_SCORE, RankedCandidate, RankedStation,
    RepositoryError, SearchConstraints, SearchQuery, Station, StationHealth, candidate_budget,
};

mod sql;

use sql::SEARCH_SQL;
/// Re-exports the ANN branch shape for evaluators (EXPLAIN and recall measurements).
pub use sql::ann_branch;

/// Branches a search executes for this query: the tags branch when tags are
/// requested, text and name similarity when terms exist, plus the vector branch
/// for the pinned E5/384 query embedding (the only one with station vectors).
/// A query without tags and terms executes nothing.
pub fn executed_branches(query: &SearchQuery, embedding: Option<&Embedding>) -> BranchSet {
    BranchSet::for_query(
        !query.tags.is_empty(),
        !query.term_groups.is_empty(),
        ann_embedding(embedding).is_some(),
    )
}

/// The query embedding that may enter the ANN branch.
fn ann_embedding(embedding: Option<&Embedding>) -> Option<&Embedding> {
    embedding.filter(|value| {
        let provenance = value.provenance();
        provenance.model == EMBEDDINGS_MODEL && provenance.dimension == EMBEDDINGS_DIMENSION
    })
}

/// Runs the fused search and returns the requested page of ranked stations.
pub(super) async fn search(
    pool: &PgPool,
    query: &SearchQuery,
    constraints: &SearchConstraints,
    embedding: Option<&Embedding>,
) -> Result<Vec<RankedStation>, RepositoryError> {
    let executed = executed_branches(query, embedding);
    if executed == BranchSet::EMPTY {
        return Ok(Vec::new());
    }
    let parameters = SearchParameters::page(query, constraints, embedding)
        .map_err(|error| RepositoryError::new("parameter conversion", error))?;
    fetch(pool, &parameters)
        .await?
        .into_iter()
        .map(|row| {
            let total_matches = row.total_matches();
            row.into_candidate(executed)?
                .into_ranked(total_matches)
                .ok_or(RowConversionError::BelowThreshold)
        })
        .collect::<Result<Vec<_>, RowConversionError>>()
        .map_err(|error| RepositoryError::new("row conversion", error))
}

/// Unthresholded fused candidates in search order: the same branch budgets as the
/// page search, four budgets of rows, every candidate above zero.
pub(super) async fn candidates(
    pool: &PgPool,
    query: &SearchQuery,
    constraints: &SearchConstraints,
    embedding: Option<&Embedding>,
) -> Result<Vec<RankedCandidate>, RepositoryError> {
    let executed = executed_branches(query, embedding);
    if executed == BranchSet::EMPTY {
        return Ok(Vec::new());
    }
    let parameters = SearchParameters::candidates(query, constraints, embedding)
        .map_err(|error| RepositoryError::new("parameter conversion", error))?;
    fetch(pool, &parameters)
        .await?
        .into_iter()
        .map(|row| row.into_candidate(executed))
        .collect::<Result<Vec<_>, RowConversionError>>()
        .map_err(|error| RepositoryError::new("row conversion", error))
}

/// Executes the search statement once with the given parameters.
async fn fetch(
    pool: &PgPool,
    parameters: &SearchParameters,
) -> Result<Vec<SearchRow>, RepositoryError> {
    let started_at = Instant::now();
    let rows = statement(&SEARCH_SQL, parameters)
        .fetch_all(pool)
        .await
        .map_err(|error| RepositoryError::new("search", error))?;
    tracing::debug!(
        elapsed_ms = started_at.elapsed().as_millis(),
        result_count = rows.len(),
        "PostgreSQL station search completed"
    );
    Ok(rows)
}

/// Binds the sixteen search parameters in statement order.
macro_rules! bind_parameters {
    ($query:expr, $p:expr) => {
        $query
            .bind(&$p.term_variants)
            .bind(&$p.group_index)
            .bind(&$p.tags)
            .bind(&$p.language)
            .bind(&$p.country_code)
            .bind(&$p.excluded_station_ids)
            .bind($p.core_term_count)
            .bind($p.prefer_station_name)
            .bind(&$p.station_name_hint_queries)
            .bind(&$p.ann_embedding)
            .bind($p.executed_branches)
            .bind($p.min_score)
            .bind($p.budget)
            .bind($p.limit)
            .bind($p.offset)
            .bind(&$p.any_term_query)
    };
}

/// The search statement with its parameters bound.
fn statement<'q>(
    sql: &'q str,
    p: &'q SearchParameters,
) -> sqlx::query::QueryAs<'q, Postgres, SearchRow, PgArguments> {
    bind_parameters!(sqlx::query_as::<_, SearchRow>(sql), p)
}

/// Runs `EXPLAIN` of the production search statement for one page request and
/// returns the plan lines. With `analyze`, the statement executes and the plan
/// carries timings; evaluators use it as latency and index evidence.
pub(super) async fn explain(
    pool: &PgPool,
    query: &SearchQuery,
    constraints: &SearchConstraints,
    embedding: Option<&Embedding>,
    analyze: bool,
) -> Result<Vec<String>, RepositoryError> {
    let parameters = SearchParameters::page(query, constraints, embedding)
        .map_err(|error| RepositoryError::new("parameter conversion", error))?;
    let options = if analyze { "ANALYZE, BUFFERS" } else { "COSTS" };
    let sql = format!("EXPLAIN ({options}) {}", SEARCH_SQL.as_str());
    bind_parameters!(sqlx::query_scalar::<_, String>(&sql), &parameters)
        .fetch_all(pool)
        .await
        .map_err(|error| RepositoryError::new("search explain", error))
}

/// Formats already-validated finite values as a pgvector input literal.
fn vector_literal(embedding: &Embedding) -> String {
    let values = embedding
        .values()
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",");
    format!("[{values}]")
}

#[derive(Debug, FromRow)]
pub(super) struct SearchRow {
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
    tag_rank: Option<i32>,
    text_rank: Option<i32>,
    trigram_rank: Option<i32>,
    vector_rank: Option<i32>,
    total_matches: Option<i64>,
}

impl SearchRow {
    /// Pre-pagination count carried by every row of a non-empty page.
    fn total_matches(&self) -> Option<usize> {
        self.total_matches
            .and_then(|total| usize::try_from(total).ok())
    }

    /// Rebuilds the candidate: station columns plus the fused score recomputed from
    /// the branch ranks by the shared function.
    fn into_candidate(self, executed: BranchSet) -> Result<RankedCandidate, RowConversionError> {
        let ranks = BranchRanks {
            tags: branch_rank(self.tag_rank)?,
            text: branch_rank(self.text_rank)?,
            trigram: branch_rank(self.trigram_rank)?,
            vector: branch_rank(self.vector_rank)?,
        };
        let station = self.station()?;
        RankedCandidate::new(station, ranks, executed).ok_or(RowConversionError::NoBranch)
    }

    fn station(self) -> Result<Station, RowConversionError> {
        let bitrate_kbps = self
            .bitrate_kbps
            .map(u32::try_from)
            .transpose()
            .map_err(|_| RowConversionError::InvalidBitrate)?;
        let health = match self.health.as_str() {
            "healthy" => StationHealth::Healthy,
            "degraded" => StationHealth::Degraded,
            "unknown" => StationHealth::Unknown,
            _ => return Err(RowConversionError::InvalidHealth(self.health)),
        };
        let favicon_url = self
            .favicon_ready
            .then(|| format!("/api/v1/stations/{}/icon", self.id));

        Ok(Station {
            id: self.id,
            name: self.name,
            stream_url: self.stream_url,
            homepage_url: self.homepage_url,
            favicon_url,
            tags: self.tags,
            language: self.language,
            country_code: self.country_code,
            codec: self.codec,
            bitrate_kbps,
            health,
        })
    }
}

/// Converts a `NULL`-able SQL rank; SQL ranks are positive `ROW_NUMBER` values.
fn branch_rank(value: Option<i32>) -> Result<Option<u32>, RowConversionError> {
    value
        .map(|rank| u32::try_from(rank).map_err(|_| RowConversionError::InvalidRank))
        .transpose()
}

#[derive(Debug, PartialEq)]
pub(super) struct SearchParameters {
    term_variants: Vec<String>,
    group_index: Vec<i32>,
    tags: Vec<String>,
    language: Option<String>,
    country_code: Option<String>,
    excluded_station_ids: Vec<String>,
    core_term_count: i32,
    prefer_station_name: bool,
    station_name_hint_queries: Vec<String>,
    ann_embedding: Option<String>,
    executed_branches: f64,
    min_score: f64,
    budget: i64,
    limit: i64,
    offset: i64,
    /// `tsquery` text matching any term variant; `None` without terms.
    any_term_query: Option<String>,
}

impl SearchParameters {
    /// The requested page: the relevance threshold, the page limit and offset.
    fn page(
        query: &SearchQuery,
        constraints: &SearchConstraints,
        embedding: Option<&Embedding>,
    ) -> Result<Self, ParameterConversionError> {
        let limit =
            i64::try_from(constraints.limit).map_err(|_| ParameterConversionError::Limit)?;
        let offset =
            i64::try_from(constraints.offset).map_err(|_| ParameterConversionError::Offset)?;
        Self::build(
            query,
            constraints,
            embedding,
            MIN_RELEVANCE_SCORE,
            limit,
            offset,
        )
    }

    /// Every candidate: threshold zero, the same branch budgets as the page search,
    /// up to four budgets of rows from offset zero.
    fn candidates(
        query: &SearchQuery,
        constraints: &SearchConstraints,
        embedding: Option<&Embedding>,
    ) -> Result<Self, ParameterConversionError> {
        let budget = i64::try_from(candidate_budget(constraints))
            .map_err(|_| ParameterConversionError::Budget)?;
        Self::build(
            query,
            constraints,
            embedding,
            0.0,
            budget.saturating_mul(4),
            0,
        )
    }

    fn build(
        query: &SearchQuery,
        constraints: &SearchConstraints,
        embedding: Option<&Embedding>,
        min_score: f64,
        limit: i64,
        offset: i64,
    ) -> Result<Self, ParameterConversionError> {
        let mut term_variants = Vec::new();
        let mut group_index = Vec::new();
        for (group, variants) in query.term_groups.iter().enumerate() {
            let group = i32::try_from(group).map_err(|_| ParameterConversionError::Groups)?;
            for variant in variants {
                term_variants.push(variant.clone());
                group_index.push(group);
            }
        }
        Ok(Self {
            any_term_query: sql::any_term_query(&term_variants),
            term_variants,
            group_index,
            tags: query.tags.clone(),
            language: query.language.clone(),
            country_code: query.country_code.clone(),
            excluded_station_ids: constraints.excluded_station_ids.iter().cloned().collect(),
            core_term_count: i32::try_from(query.core_term_count)
                .map_err(|_| ParameterConversionError::CoreTermCount)?,
            prefer_station_name: query.prefer_station_name,
            station_name_hint_queries: query.station_name_hint_queries.clone(),
            ann_embedding: ann_embedding(embedding).map(vector_literal),
            executed_branches: f64::from(executed_branches(query, embedding).len()),
            min_score,
            budget: i64::try_from(candidate_budget(constraints))
                .map_err(|_| ParameterConversionError::Budget)?,
            limit,
            offset,
        })
    }
}

#[derive(Debug)]
enum ParameterConversionError {
    Limit,
    Offset,
    Budget,
    Groups,
    CoreTermCount,
}

impl std::fmt::Display for ParameterConversionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Limit => "search limit cannot fit in PostgreSQL bigint",
            Self::Offset => "search offset cannot fit in PostgreSQL bigint",
            Self::Budget => "candidate budget cannot fit in PostgreSQL bigint",
            Self::Groups => "too many query term groups",
            Self::CoreTermCount => "query term count cannot fit in PostgreSQL integer",
        })
    }
}

impl std::error::Error for ParameterConversionError {}

#[cfg(test)]
mod tests;
