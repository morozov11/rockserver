//! Statement-shape and conversion checks of the fused PostgreSQL search.

use super::{SearchParameters, SearchRow, executed_branches, sql::SEARCH_SQL};
use crate::persistence::embeddings_table_name;
use crate::search::{
    BranchSet, MIN_RELEVANCE_SCORE, RRF_K, RankedStation, SearchConstraints, SearchQuery,
    StationHealth, normalize_query, rrf_expression,
};
use std::collections::BTreeSet;

#[test]
fn search_row_rebuilds_the_station_and_recomputes_the_score_from_ranks() {
    let row = SearchRow {
        id: "station-test".to_owned(),
        name: "Test Station".to_owned(),
        stream_url: "https://streams.example.com/test.mp3".to_owned(),
        homepage_url: None,
        favicon_ready: true,
        tags: vec!["rock".to_owned()],
        language: Some("en".to_owned()),
        country_code: Some("US".to_owned()),
        codec: Some("MP3".to_owned()),
        bitrate_kbps: Some(192),
        health: "degraded".to_owned(),
        tag_rank: Some(1),
        text_rank: Some(1),
        trigram_rank: Some(2),
        vector_rank: None,
        total_matches: Some(3),
    };

    let ranked: RankedStation = row
        .into_candidate(BranchSet::for_query(true, true, false))
        .unwrap()
        .into_ranked(Some(3))
        .unwrap();

    assert_eq!(ranked.station.health, StationHealth::Degraded);
    assert_eq!(ranked.station.bitrate_kbps, Some(192));
    assert_eq!(
        ranked.station.favicon_url.as_deref(),
        Some("/api/v1/stations/station-test/icon")
    );
    // First in tags and text, second in name similarity, over three branches.
    let expected = (1.0 + 1.0 + (RRF_K + 1.0) / (RRF_K + 2.0)) / 3.0;
    assert_eq!(ranked.score, expected);
    assert_eq!(ranked.total_matches, Some(3));
    assert_eq!(
        ranked.reason,
        "RRF 0.995: tags #1, text #1, name similarity #2."
    );
}

#[test]
fn search_row_without_any_branch_is_rejected() {
    let row = SearchRow {
        id: "station-test".to_owned(),
        name: "Test Station".to_owned(),
        stream_url: "https://streams.example.com/test.mp3".to_owned(),
        homepage_url: None,
        favicon_ready: false,
        tags: vec![],
        language: None,
        country_code: None,
        codec: None,
        bitrate_kbps: None,
        health: "unknown".to_owned(),
        tag_rank: None,
        text_rank: None,
        trigram_rank: None,
        vector_rank: None,
        total_matches: None,
    };

    assert!(
        row.into_candidate(BranchSet::for_query(true, true, false))
            .is_err()
    );
}

#[test]
fn domain_search_values_convert_to_grouped_sql_parameters() {
    // "rock" expands to "рок": two variants of a single term group.
    let query = normalize_query("british classic rock".to_owned(), "en-GB".to_owned());
    assert_eq!(query.core_term_count, 3);
    assert_eq!(query.term_groups.len(), 3);
    let rock = query
        .term_groups
        .iter()
        .find(|group| group[0] == "rock")
        .expect("rock group starts with its core term");
    assert!(rock.contains(&"рок".to_owned()));
    let constraints = SearchConstraints {
        limit: 7,
        offset: 3,
        excluded_station_ids: BTreeSet::from([
            "station-rock-002".to_owned(),
            "station-rock-001".to_owned(),
        ]),
    };

    let parameters = SearchParameters::page(&query, &constraints, None).unwrap();

    assert_eq!(parameters.country_code.as_deref(), Some("GB"));
    assert_eq!(parameters.language, None);
    assert_eq!(parameters.limit, 7);
    assert_eq!(parameters.offset, 3);
    assert_eq!(parameters.budget, 200);
    assert_eq!(parameters.min_score, MIN_RELEVANCE_SCORE);
    assert_eq!(parameters.executed_branches, 3.0);
    assert_eq!(parameters.ann_embedding, None);
    assert_eq!(
        parameters.excluded_station_ids,
        ["station-rock-001", "station-rock-002"]
    );
    // Variants and their group indexes stay parallel; a group is counted once.
    assert_eq!(parameters.term_variants.len(), parameters.group_index.len());
    let distinct_groups = parameters
        .group_index
        .iter()
        .copied()
        .collect::<BTreeSet<_>>()
        .len();
    assert_eq!(distinct_groups, query.term_groups.len());
}

#[test]
fn candidate_parameters_keep_the_page_budgets_and_drop_the_threshold() {
    let query = normalize_query("jazz".to_owned(), "en-US".to_owned());
    let constraints = SearchConstraints {
        limit: 10,
        offset: 40,
        excluded_station_ids: BTreeSet::new(),
    };

    let page = SearchParameters::page(&query, &constraints, None).unwrap();
    let candidates = SearchParameters::candidates(&query, &constraints, None).unwrap();

    assert_eq!(candidates.budget, page.budget);
    assert_eq!(candidates.budget, 1000);
    assert_eq!(candidates.min_score, 0.0);
    assert_eq!(candidates.offset, 0);
    assert_eq!(candidates.limit, candidates.budget * 4);
    assert_eq!(page.limit, 10);
    assert_eq!(page.offset, 40);
}

#[test]
fn the_executed_branches_follow_the_query_inputs() {
    let terms_only = normalize_query("radio paradise".to_owned(), "en-US".to_owned());
    assert_eq!(terms_only.tags, Vec::<String>::new());
    assert_eq!(
        executed_branches(&terms_only, None).len(),
        2,
        "text and name similarity"
    );
    let with_vector = SearchParameters::page(&terms_only, &constraints_of(1, 0), None);
    assert!(with_vector.is_ok());

    // The device genre path: tags and no terms.
    let mut genre_only = terms_only.clone();
    genre_only.tags = vec!["rock".to_owned()];
    genre_only.terms = Vec::new();
    genre_only.term_groups = Vec::new();
    assert_eq!(
        executed_branches(&genre_only, None).len(),
        1,
        "a genre-only request is normalized by the tags branch alone"
    );
    let parameters = SearchParameters::page(&genre_only, &constraints_of(10, 0), None).unwrap();
    assert_eq!(parameters.executed_branches, 1.0);
    assert!(parameters.term_variants.is_empty());

    // Nothing to search.
    let empty = SearchQuery {
        tags: Vec::new(),
        terms: Vec::new(),
        term_groups: Vec::new(),
        ..genre_only
    };
    assert_eq!(executed_branches(&empty, None), BranchSet::EMPTY);
}

fn constraints_of(limit: usize, offset: usize) -> SearchConstraints {
    SearchConstraints {
        limit,
        offset,
        excluded_station_ids: BTreeSet::new(),
    }
}

#[test]
fn search_sql_ranks_every_branch_and_fuses_with_the_shared_expression() {
    for branch in [
        "tag_ranked AS MATERIALIZED",
        "text_ranked AS MATERIALIZED",
        "trigram_ranked AS MATERIALIZED",
        "ann_ranked AS (",
    ] {
        assert!(SEARCH_SQL.contains(branch), "missing {branch}");
    }
    // Candidate retrieval stays index-backed: GIN on tags, one FTS scan for all
    // term variants, and trigrams; no per-variant FTS scans.
    assert!(SEARCH_SQL.contains("JOIN query_tags AS qt ON s.tags @> ARRAY[qt.tag]::text[]"));
    assert!(SEARCH_SQL.contains("s.searchable_tsv @@ to_tsquery('simple', $16::text)"));
    assert!(SEARCH_SQL.contains("WHERE s.searchable_tsv @@ qt.fts_query"));
    assert!(SEARCH_SQL.contains("lower(s.name) % qt.term"));
    // Regular expressions run only behind their cheap guards, never per candidate.
    assert_eq!(SEARCH_SQL.matches("regexp_split_to_table").count(), 1);
    assert_eq!(SEARCH_SQL.matches("regexp_replace").count(), 1);
    // The name-token guard is sound with short terms too: a variant of one or
    // two characters can only be a name token, never a counted substring.
    assert!(
        SEARCH_SQL
            .contains("WHERE $7::int > 0\n      AND (\n          base.substring_groups >= $7::int")
    );
    assert!(
        SEARCH_SQL.contains(
            "OR EXISTS (SELECT 1 FROM query_terms AS short WHERE length(short.term) < 3)"
        )
    );
    assert!(
        SEARCH_SQL
            .contains("p.normalized_name LIKE '%' || split_part(hinted.query, ' ', 1) || '%'")
    );
    // The ANN branch reads the versioned table, matches the sent fields hash,
    // applies health before its limit, and breaks equal-distance ties by station ID.
    let v1_table = embeddings_table_name(crate::persistence::EMBEDDINGS_VERSION);
    assert!(SEARCH_SQL.contains(&format!("FROM {v1_table} AS station_embedding")));
    assert!(SEARCH_SQL.contains("station_embedding.fields_hash = s.fields_hash"));
    assert!(SEARCH_SQL.contains(
        "ORDER BY station_embedding.embedding <=> ($10::text)::vector(384), station_embedding.station_id ASC\n    LIMIT $13"
    ));
    // The fusion is the generated twin of the Rust function; nothing else scores.
    assert!(SEARCH_SQL.contains(&rrf_expression("$11")));
    assert!(!SEARCH_SQL.contains("0.70"));
    assert!(!SEARCH_SQL.contains("ts_rank_cd"));
    assert!(SEARCH_SQL.contains("WHERE f.score >= $12::float8"));
    assert!(SEARCH_SQL.contains("ORDER BY f.score DESC, f.id ASC"));
    assert!(SEARCH_SQL.contains("LIMIT $14 OFFSET $15"));
    assert!(SEARCH_SQL.contains("COUNT(*) OVER() AS total_matches"));
    assert_eq!(SEARCH_SQL.matches("ROW_NUMBER() OVER").count(), 4);
    assert_eq!(SEARCH_SQL.matches("rank <= $13").count(), 4);
}
