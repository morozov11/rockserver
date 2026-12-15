//! PostgreSQL regressions for the branch budgets of the fused search: stream
//! health and hard filters apply before a branch keeps its best candidates.

use std::{collections::BTreeSet, env};

use rockserver::persistence::PostgresStationRepository;
use rockserver::search::{
    Branch, MIN_RELEVANCE_SCORE, SearchAction, SearchConstraints, SearchQuery, StationRepository,
    candidate_budget, contribution,
};
use sqlx::PgPool;

/// Degraded matches must not consume the branch budget ahead of a playable station.
#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing to an isolated disposable PostgreSQL database"]
async fn degraded_streams_do_not_consume_the_branch_budget() {
    let (repository, pool) = setup().await;
    insert_group(&pool, "bad", 220, "degraded").await;
    insert_target(&pool, "zz-srch003-playable", "Generic Radio", "healthy").await;

    let results = repository
        .search(&query(None), &constraints(10, 0), None)
        .await
        .unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].station.id, "zz-srch003-playable");
    assert_eq!(results[0].total_matches, Some(1));

    pool.close().await;
    repository.close().await;
}

/// A genre-only request pages consistently and every page carries one total:
/// the tag-branch vote decays with the rank, the branch budget bounds it, and
/// the relevance threshold ends the list where the two meet.
#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing to an isolated disposable PostgreSQL database"]
async fn genre_only_pages_carry_one_total() {
    let (repository, pool) = setup().await;
    insert_group(&pool, "generic", 220, "healthy").await;

    let query = query(None);
    let first = repository
        .search(&query, &constraints(1, 0), None)
        .await
        .unwrap();
    let second = repository
        .search(&query, &constraints(1, 1), None)
        .await
        .unwrap();
    let page = repository
        .search(&query, &constraints(2, 0), None)
        .await
        .unwrap();
    assert_eq!(first[0].station.id, page[0].station.id);
    assert_eq!(second[0].station.id, page[1].station.id);
    assert_ne!(first[0].station.id, second[0].station.id);
    // The tags branch is the only one executed: its leader scores exactly one
    // and the vote of a rank decays as `(k + 1) / (k + rank)`.
    assert_eq!(first[0].score, 1.0);
    let budget = candidate_budget(&constraints(1, 0));
    let retained = (1..=budget as u32)
        .filter(|rank| contribution(*rank) >= MIN_RELEVANCE_SCORE)
        .count();
    assert!(
        retained < budget,
        "the decay must cut the tail of the tag branch"
    );
    assert_eq!(first[0].total_matches, Some(retained));
    assert_eq!(first[0].total_matches, second[0].total_matches);

    pool.close().await;
    repository.close().await;
}

/// A typo reaches the station through the text and name-similarity branches:
/// it leads all three of them, while the equal-tag matches stay below the
/// relevance threshold. Exclusions and paging apply after that ranking.
#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing to an isolated disposable PostgreSQL database"]
async fn typo_leads_every_branch_ahead_of_equal_tag_matches() {
    let (repository, pool) = setup().await;
    insert_group(&pool, "generic", 220, "healthy").await;
    insert_target(&pool, "zz-srch003-trigram", "Sundown", "healthy").await;

    let query = query(Some("sundowm"));
    let candidates = repository
        .search_candidates(&query, &constraints(10, 0), None)
        .await
        .unwrap();
    // The budget is 200 per branch: the 220 equal-tag matches do not all fit,
    // and the fuzzy match leads each branch it belongs to.
    assert_eq!(candidates.len(), 200);
    let target = &candidates[0];
    assert_eq!(target.station.id, "zz-srch003-trigram");
    assert_eq!(target.ranks.get(Branch::Tags), Some(1));
    assert_eq!(target.ranks.get(Branch::Text), Some(1));
    assert_eq!(target.ranks.get(Branch::Trigram), Some(1));
    assert_eq!(target.score, 1.0);

    let page = repository
        .search(&query, &constraints(10, 0), None)
        .await
        .unwrap();
    assert_eq!(
        page.len(),
        1,
        "a tag alone is below the threshold once terms exist"
    );
    assert_eq!(page[0].station.id, "zz-srch003-trigram");
    assert_eq!(page[0].total_matches, Some(1));

    let excluded = SearchConstraints {
        excluded_station_ids: BTreeSet::from(["zz-srch003-trigram".to_owned()]),
        ..constraints(10, 0)
    };
    assert!(
        repository
            .search(&query, &excluded, None)
            .await
            .unwrap()
            .is_empty()
    );

    pool.close().await;
    repository.close().await;
}

async fn setup() -> (PostgresStationRepository, PgPool) {
    let url = env::var("TEST_DATABASE_URL").expect("set isolated TEST_DATABASE_URL");
    assert_eq!(
        env::var("ROCKSERVER_SEARCH_EVAL_DISPOSABLE").as_deref(),
        Ok("1")
    );
    let repository = PostgresStationRepository::connect(&url).await.unwrap();
    let pool = PgPool::connect(&url).await.unwrap();
    sqlx::query("TRUNCATE TABLE stations CASCADE")
        .execute(&pool)
        .await
        .unwrap();
    (repository, pool)
}

async fn insert_group(pool: &PgPool, label: &str, count: i32, health: &str) {
    sqlx::query(
        "INSERT INTO stations (id, source_station_id, name, tags, searchable_text) \
         SELECT 'aa-srch003-' || $1 || '-' || lpad(n::text, 3, '0'), \
                'aa-srch003-' || $1 || '-' || lpad(n::text, 3, '0'), \
                'Generic Radio', ARRAY['srch003marker'], 'Generic Radio srch003marker' \
         FROM generate_series(1, $2) AS n",
    )
    .bind(label)
    .bind(count)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO station_streams (station_id, source_stream_id, stream_url, health, is_primary) \
         SELECT id, id, 'https://example.com/' || id, $1, true \
         FROM stations WHERE id LIKE 'aa-srch003-' || $2 || '-%'",
    )
    .bind(health)
    .bind(label)
    .execute(pool)
    .await
    .unwrap();
}

async fn insert_target(pool: &PgPool, id: &str, name: &str, health: &str) {
    sqlx::query("INSERT INTO stations (id, source_station_id, name, tags, searchable_text) VALUES ($1, $1, $2, ARRAY['srch003marker'], $2 || ' srch003marker')")
        .bind(id).bind(name).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO station_streams (station_id, source_stream_id, stream_url, health, is_primary) VALUES ($1, $1, 'https://example.com/' || $1, $2, true)")
        .bind(id).bind(health).execute(pool).await.unwrap();
}

fn query(term: Option<&str>) -> SearchQuery {
    SearchQuery {
        action: SearchAction::Play,
        original: term.unwrap_or("srch003marker").to_owned(),
        locale: "en-US".to_owned(),
        terms: term.into_iter().map(str::to_owned).collect(),
        term_groups: term
            .into_iter()
            .map(|value| vec![value.to_owned()])
            .collect(),
        tags: vec!["srch003marker".to_owned()],
        language: None,
        country_code: None,
        core_term_count: usize::from(term.is_some()),
        raw_query: term.unwrap_or("").to_owned(),
        prefer_station_name: false,
        station_name_hint_queries: Vec::new(),
    }
}

fn constraints(limit: usize, offset: usize) -> SearchConstraints {
    SearchConstraints {
        limit,
        offset,
        excluded_station_ids: BTreeSet::new(),
    }
}
