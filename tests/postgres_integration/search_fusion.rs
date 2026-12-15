//! Identity checks of the fused search (roadmap E9, audit 3): the SQL fusion
//! expression is bit-identical to the Rust one, and both station repositories
//! rank one catalog to the same identifiers, scores, explanations, and totals.

use std::collections::BTreeSet;

use rockserver::persistence::PostgresStationRepository;
use rockserver::search::{
    Branch, BranchRanks, BranchSet, InMemoryStationRepository, RankedStation, SearchConstraints,
    SearchQuery, Station, StationHealth, StationRepository, normalize_query, rrf_expression,
};
use sqlx::PgPool;

/// One fixture station: identifier, name, tags, language, country.
struct Fixture(
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);

/// Stations with a healthy stream; identifiers share one style so the
/// PostgreSQL collation and the Rust byte order sort them alike.
const PLAYABLE: &[Fixture] = &[
    Fixture("aa-rock", "Rock Radio", "rock", "en", "US"),
    Fixture("bb-mix", "Classic Rock Mix", "classic rock", "en", "GB"),
    Fixture("cc-sundown", "Sundown Blues", "blues", "en", "US"),
    Fixture("dd-roks", "Radio ROKS", "rock", "ru", "RU"),
    Fixture("ee-jazz", "Jazz Night", "jazz", "en", "US"),
    Fixture("ff-cyrillic", "Радио Рокс", "rock", "ru", "RU"),
    Fixture("gg-generic", "Radio", "rock", "en", "US"),
];

/// One row of the rank generator: the four branch ranks and the SQL fusion.
type RankRow = (Option<i32>, Option<i32>, Option<i32>, Option<i32>, f64);

/// Its only stream is degraded, so PostgreSQL drops it before every branch;
/// the in-memory catalog, which keeps no health, simply omits it.
const DEGRADED: Fixture = Fixture("hh-antenna", "Rock Antenna", "rock", "de", "DE");

/// The SQL fusion and the Rust fusion produce the same bits over thousands of
/// rank combinations, for every set of executed branches.
#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing to an isolated disposable PostgreSQL database"]
async fn sql_fusion_is_bit_identical_to_the_rust_fusion() {
    let pool = setup_pool().await;
    for executed in [
        BranchSet::single(Branch::Tags),
        BranchSet::for_query(false, true, false),
        BranchSet::for_query(true, true, false),
        BranchSet::for_query(true, true, true),
    ] {
        // A branch that did not execute leaves no rank, exactly like the
        // production statement, whose candidates only carry executed branches.
        let rank = |branch: Branch, expression: &str| {
            if executed.contains(branch) {
                expression.to_owned()
            } else {
                "NULL::int".to_owned()
            }
        };
        let sql = format!(
            "SELECT tag_rank, text_rank, trigram_rank, vector_rank, {} AS score FROM (
                SELECT
                    {} AS tag_rank,
                    {} AS text_rank,
                    {} AS trigram_rank,
                    {} AS vector_rank
                FROM generate_series(1, 5000) AS i
            ) AS ranks",
            rrf_expression("$1"),
            rank(
                Branch::Tags,
                "CASE WHEN i % 11 = 0 THEN NULL ELSE 1 + (i * 37) % 400 END::int",
            ),
            rank(
                Branch::Text,
                "CASE WHEN i % 7 = 0 THEN NULL ELSE 1 + (i * 53) % 1500 END::int",
            ),
            rank(
                Branch::Trigram,
                "CASE WHEN i % 5 = 0 THEN NULL ELSE 1 + (i * 29) % 3000 END::int",
            ),
            rank(
                Branch::Vector,
                "CASE WHEN i % 13 = 0 THEN NULL ELSE 1 + (i * 17) % 200 END::int",
            ),
        );
        let rows: Vec<RankRow> = sqlx::query_as(&sql)
            .bind(f64::from(executed.len()))
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(rows.len(), 5000);
        for (tags, text, trigram, vector, score) in rows {
            let ranks = BranchRanks {
                tags: tags.map(|rank| rank as u32),
                text: text.map(|rank| rank as u32),
                trigram: trigram.map(|rank| rank as u32),
                vector: vector.map(|rank| rank as u32),
            };
            match ranks.score(executed) {
                // The same doubles in the same operation order: identical bits.
                Some(rust) => assert_eq!(rust.to_bits(), score.to_bits(), "{ranks:?}"),
                // Not a candidate of any executed branch: SQL adds zero votes.
                None => assert_eq!(score, 0.0, "{ranks:?}"),
            }
        }
        let first: f64 = sqlx::query_scalar(&format!(
            "SELECT {} FROM (SELECT {} AS tag_rank, {} AS text_rank, {} AS trigram_rank, {} AS vector_rank) AS first",
            rrf_expression("$1"),
            rank(Branch::Tags, "1::int"),
            rank(Branch::Text, "1::int"),
            rank(Branch::Trigram, "1::int"),
            rank(Branch::Vector, "1::int"),
        ))
        .bind(f64::from(executed.len()))
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            first, 1.0,
            "first in every executed branch scores exactly one"
        );
    }
    pool.close().await;
}

/// The same catalog ranked through PostgreSQL and in memory: identical
/// identifiers, scores, explanations, and totals across query shapes.
#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing to an isolated disposable PostgreSQL database"]
async fn both_repositories_rank_one_catalog_identically() {
    let (repository, pool) = setup().await;
    for station in PLAYABLE {
        insert(&pool, station, "healthy").await;
    }
    insert(&pool, &DEGRADED, "degraded").await;
    let memory =
        InMemoryStationRepository::from_stations(PLAYABLE.iter().map(memory_station).collect());

    for query in queries() {
        for constraints in [
            constraints(10, 0, &[]),
            constraints(3, 2, &[]),
            constraints(10, 0, &["aa-rock", "bb-mix"]),
        ] {
            let postgres = repository.search(&query, &constraints, None).await.unwrap();
            let cached = memory.search(&query, &constraints, None).await.unwrap();
            assert_eq!(
                summary(&postgres),
                summary(&cached),
                "{:?} {:?}",
                query.original,
                (constraints.limit, constraints.offset)
            );
            assert!(
                postgres
                    .iter()
                    .all(|row| row.score > 0.0 && row.score <= 1.0),
                "{:?} keeps every score inside the unit interval",
                query.original
            );
        }
    }
    pool.close().await;
    repository.close().await;
}

async fn setup() -> (PostgresStationRepository, PgPool) {
    let url = crate::common::disposable_url();
    // Connect before the reset: an empty catalog would otherwise trigger the
    // pinned-catalog seeding.
    let repository = PostgresStationRepository::connect(&url).await.unwrap();
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::query("TRUNCATE TABLE stations CASCADE")
        .execute(&pool)
        .await
        .unwrap();
    (repository, pool)
}

async fn setup_pool() -> PgPool {
    let (_, pool) = setup().await;
    pool
}

async fn insert(pool: &PgPool, station: &Fixture, health: &str) {
    let Fixture(id, name, tag, language, country) = station;
    let searchable = format!("{name} {tag} {language} {country}");
    sqlx::query(
        "INSERT INTO stations (id, source_station_id, name, tags, language, country_code, searchable_text) \
         VALUES ($1, $1, $2, ARRAY[$3], $4, $5, $6)",
    )
    .bind(id)
    .bind(name)
    .bind(tag)
    .bind(language)
    .bind(country)
    .bind(searchable)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO station_streams (station_id, source_stream_id, stream_url, health, is_primary) \
         VALUES ($1, $1, $2, $3, true)",
    )
    .bind(id)
    .bind(format!("https://example.com/{id}"))
    .bind(health)
    .execute(pool)
    .await
    .unwrap();
}

/// The in-memory form of a fixture station with its healthy stream.
fn memory_station(station: &Fixture) -> Station {
    let Fixture(id, name, tag, language, country) = station;
    Station {
        id: (*id).to_owned(),
        name: (*name).to_owned(),
        stream_url: format!("https://example.com/{id}"),
        homepage_url: None,
        favicon_url: None,
        tags: vec![(*tag).to_owned()],
        language: Some((*language).to_owned()),
        country_code: Some((*country).to_owned()),
        codec: Some("MP3".to_owned()),
        bitrate_kbps: Some(192),
        health: StationHealth::Healthy,
    }
}

/// Query shapes over the fixture: a genre word with transliterations, a typo,
/// a spoken command with a name hint, hard filters, the genre-only device path,
/// and a one-character term.
fn queries() -> Vec<SearchQuery> {
    let mut filtered = normalize_query("rock radio".to_owned(), "en-US".to_owned());
    filtered.language = Some("en".to_owned());
    let mut genre_only = normalize_query("jazz".to_owned(), "en-US".to_owned());
    genre_only.terms = Vec::new();
    genre_only.term_groups = Vec::new();
    genre_only.core_term_count = 0;
    vec![
        normalize_query("rock".to_owned(), "en-US".to_owned()),
        normalize_query("sundowm".to_owned(), "en-US".to_owned()),
        normalize_query("включи радио рокс".to_owned(), "ru-RU".to_owned()),
        filtered,
        genre_only,
        normalize_query("rock n roll radio".to_owned(), "en-US".to_owned()),
    ]
}

fn constraints(limit: usize, offset: usize, excluded: &[&str]) -> SearchConstraints {
    SearchConstraints {
        limit,
        offset,
        excluded_station_ids: excluded
            .iter()
            .map(|id| (*id).to_owned())
            .collect::<BTreeSet<_>>(),
    }
}

/// What a client sees: identifier, score, pre-pagination total, explanation.
fn summary(results: &[RankedStation]) -> Vec<(String, f64, Option<usize>, String)> {
    results
        .iter()
        .map(|row| {
            (
                row.station.id.clone(),
                row.score,
                row.total_matches,
                row.reason.clone(),
            )
        })
        .collect()
}
