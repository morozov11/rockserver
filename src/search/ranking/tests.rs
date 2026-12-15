//! Unit tests of the shared ranking: fusion arithmetic, ordering, pagination,
//! trigram similarity, lexical strength, and the in-memory branch evaluation.

use std::collections::BTreeSet;

use super::candidates::{RankedCandidate, candidate_budget, paginate};
use super::fusion::{Branch, BranchRanks, BranchSet, RRF_K, rrf_expression};
use super::lexical::{self, TextSignals};
use super::trigram;
use crate::search::{
    InMemoryStationRepository, SearchConstraints, Station, StationHealth, normalize_query,
};

/// Tags plus terms, with and without a query vector.
const LEXICAL: BranchSet = BranchSet::for_query(true, true, false);
const ALL: BranchSet = BranchSet::for_query(true, true, true);

fn ranks(
    tags: Option<u32>,
    text: Option<u32>,
    trigram: Option<u32>,
    vector: Option<u32>,
) -> BranchRanks {
    BranchRanks {
        tags,
        text,
        trigram,
        vector,
    }
}

#[test]
fn first_in_every_executed_branch_scores_exactly_one() {
    let first = ranks(Some(1), Some(1), Some(1), Some(1));
    assert_eq!(first.score(ALL), Some(1.0));
    // A rank in a branch that did not execute is ignored, not fused.
    assert_eq!(first.score(LEXICAL), Some(1.0));
    assert_eq!(ranks(None, None, None, Some(1)).score(LEXICAL), None);
}

#[test]
fn a_single_branch_vote_is_one_over_the_executed_branches() {
    let tags_only = ranks(Some(1), None, None, None);
    let text = |ratio: f64| format!("{ratio:.6}");
    assert_eq!(text(tags_only.score(LEXICAL).unwrap()), "0.333333");
    assert_eq!(text(tags_only.score(ALL).unwrap()), "0.250000");
}

#[test]
fn empty_branches_still_count_towards_the_denominator() {
    // Best in tags and text, absent from the other two: one half, not two thirds.
    let half = ranks(Some(1), Some(1), None, None).score(ALL).unwrap();
    assert_eq!(half, 0.5);
}

#[test]
fn only_branches_with_input_are_executed_and_counted() {
    // A genre-only request normalizes by its single branch.
    let genre_only = BranchSet::for_query(true, false, false);
    assert_eq!(genre_only.len(), 1);
    assert_eq!(
        ranks(Some(1), None, None, None).score(genre_only),
        Some(1.0)
    );

    // Terms without a query vector execute text and name similarity.
    let terms_only = BranchSet::for_query(false, true, false);
    assert_eq!(terms_only.len(), 2);
    assert_eq!(
        ranks(None, Some(1), Some(1), None).score(terms_only),
        Some(1.0)
    );

    // Nothing to search: the vector branch alone never runs.
    assert_eq!(BranchSet::for_query(false, false, true), BranchSet::EMPTY);
    assert_eq!(BranchSet::for_query(false, false, true).len(), 0);
}

#[test]
fn a_station_outside_every_executed_branch_has_no_score() {
    assert_eq!(BranchRanks::default().score(ALL), None);
    assert_eq!(ranks(None, None, None, Some(1)).score(LEXICAL), None);
    assert_eq!(BranchRanks::default().score(BranchSet::EMPTY), None);
}

#[test]
fn scores_stay_inside_the_unit_interval_for_every_rank_combination() {
    for tags in [None, Some(1), Some(7), Some(250)] {
        for text in [None, Some(1), Some(60), Some(900)] {
            for trigram in [None, Some(2), Some(61), Some(4_000)] {
                for vector in [None, Some(1), Some(200)] {
                    let candidate = ranks(tags, text, trigram, vector);
                    for executed in [LEXICAL, ALL] {
                        if let Some(score) = candidate.score(executed) {
                            assert!(score > 0.0 && score <= 1.0, "{candidate:?} {executed:?}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn fusion_matches_the_textbook_rrf_over_rrf_max() {
    let candidate = ranks(Some(3), Some(1), None, Some(40));
    let executed = ALL;
    let rrf = [3, 1, 40]
        .iter()
        .map(|rank| 1.0 / (RRF_K + *rank as f64))
        .sum::<f64>();
    let textbook = rrf / (f64::from(executed.len()) / (RRF_K + 1.0));
    assert!((candidate.score(executed).unwrap() - textbook).abs() < 1e-12);
}

#[test]
fn later_ranks_contribute_less() {
    assert_eq!(super::fusion::contribution(1), 1.0);
    assert!(super::fusion::contribution(2) < 1.0);
    assert!(super::fusion::contribution(1_000) < super::fusion::contribution(2));
}

#[test]
fn the_sql_expression_sums_every_branch_in_order() {
    let expression = rrf_expression("$11");
    let positions: Vec<usize> = Branch::ALL
        .iter()
        .map(|branch| {
            expression
                .find(&format!("{}_rank", branch.column()))
                .unwrap()
        })
        .collect();
    assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(expression.contains(&format!("{RRF_K}::float8")));
    assert!(expression.ends_with(") / $11::float8"));
}

fn station(id: &str) -> Station {
    Station {
        id: id.to_owned(),
        name: format!("Station {id}"),
        stream_url: "https://streams.example.com/stream.mp3".to_owned(),
        homepage_url: None,
        favicon_url: None,
        tags: vec![],
        language: None,
        country_code: None,
        codec: None,
        bitrate_kbps: None,
        health: StationHealth::Healthy,
    }
}

fn candidate(id: &str, score: f64) -> RankedCandidate {
    RankedCandidate {
        station: station(id),
        ranks: BranchRanks::default(),
        score,
    }
}

fn constraints(limit: usize, offset: usize) -> SearchConstraints {
    SearchConstraints {
        limit,
        offset,
        excluded_station_ids: BTreeSet::new(),
    }
}

#[test]
fn ordering_is_score_descending_then_station_id() {
    let mut candidates = [
        candidate("b", 0.5),
        candidate("a", 0.2),
        candidate("d", 0.5),
        candidate("c", 0.9),
    ];
    candidates.sort_by(super::candidates::compare);
    let ids: Vec<&str> = candidates
        .iter()
        .map(|row| row.station.id.as_str())
        .collect();
    assert_eq!(ids, ["c", "b", "d", "a"]);
}

#[test]
fn paginate_thresholds_before_paging_and_counts_the_retained_candidates() {
    // 0.2 is below MIN_RELEVANCE_SCORE: it must neither fill a page nor count.
    let candidates = vec![
        candidate("b", 0.5),
        candidate("a", 0.2),
        candidate("d", 0.5),
        candidate("c", 0.9),
    ];

    let page = paginate(candidates.clone(), &constraints(2, 1));

    let ids: Vec<&str> = page.iter().map(|row| row.station.id.as_str()).collect();
    assert_eq!(ids, ["b", "d"]);
    assert!(page.iter().all(|row| row.total_matches == Some(3)));
    assert!(paginate(candidates, &constraints(2, 3)).is_empty());
}

#[test]
fn branch_budget_follows_the_page_depth() {
    assert_eq!(candidate_budget(&constraints(10, 0)), 200);
    assert_eq!(candidate_budget(&constraints(50, 30)), 1_600);
    assert_eq!(
        candidate_budget(&constraints(usize::MAX, usize::MAX)),
        usize::MAX
    );
}

#[test]
fn trigram_similarity_follows_pg_trgm_padding_and_jaccard() {
    assert_eq!(trigram::similarity("word", "word"), 1.0);
    // "sundown" and "sundowm" share six of twelve distinct trigrams.
    assert_eq!(trigram::similarity("sundown", "sundowm"), 0.5);
    // "cat" has five trigrams, "catapult" ten, four shared.
    assert!((trigram::similarity("cat", "catapult") - 4.0 / 11.0).abs() < 1e-12);
    assert_eq!(trigram::similarity("", "word"), 0.0);
    assert_eq!(trigram::similarity("---", "word"), 0.0);
    // Separators, case, and repeated spaces do not matter.
    assert_eq!(trigram::similarity("Classic  Rock!", "classic rock"), 1.0);
    // A long name dilutes the Jaccard ratio below the `%` threshold.
    assert!(!trigram::is_similar("radio roks classic rock", "rock"));
    assert!(trigram::is_similar("highway rock", "rock"));
}

#[test]
fn lexical_split_mirrors_the_sql_expressions() {
    assert_eq!(
        lexical::alphanumeric_tokens("Rock Antenne — 80er Rock!"),
        ["rock", "antenne", "80er", "rock"]
    );
    assert_eq!(lexical::normalized_name(" Rock—FM "), " rock fm ");
}

#[test]
fn text_strength_weights_groups_then_name_signals() {
    let mut signals = TextSignals {
        matched_groups: 2,
        substring_groups: 2,
        name_token_count: 4,
        ..TextSignals::default()
    };
    // No name-token coverage: matched groups plus half-weight substrings.
    assert_eq!(signals.strength(2), 1.5);

    signals.name_token_groups = 2;
    // Every core term is a name token: shorter names win through 1 / token count.
    assert_eq!(signals.strength(2), 1.625);

    signals.ordered_name_match = true;
    assert_eq!(signals.strength(2), 2.625);

    // An empty query never divides by zero.
    assert_eq!(TextSignals::default().strength(0), 0.0);
}

#[test]
fn in_memory_branches_rank_the_legacy_fixture() {
    let repository = InMemoryStationRepository::with_legacy_fixture_catalog();
    let query = normalize_query("rock".to_owned(), "en-US".to_owned());
    assert_eq!(
        query.term_groups,
        [["rock".to_owned(), "рок".to_owned(), "рокк".to_owned(),]]
    );

    let candidates = repository.search_candidates(&query, &constraints(10, 0));

    let summary: Vec<(&str, BranchRanks)> = candidates
        .iter()
        .map(|row| (row.station.id.as_str(), row.ranks))
        .collect();
    // All three stations tie in tags and text (strength 2.0 each) and fall back
    // to station-ID order; name similarity prefers the short Cyrillic name.
    assert_eq!(
        summary,
        [
            ("station-rock-001", ranks(Some(1), Some(1), Some(2), None)),
            (
                "station-rock-ru-001",
                ranks(Some(3), Some(3), Some(1), None)
            ),
            ("station-rock-002", ranks(Some(2), Some(2), Some(3), None)),
        ]
    );
    for row in &candidates {
        assert!((row.score - row.ranks.score(LEXICAL).unwrap()).abs() < 1e-15);
        assert!(row.score <= 1.0);
    }
}

#[test]
fn in_memory_exclusions_and_filters_apply_before_ranking() {
    let repository = InMemoryStationRepository::with_legacy_fixture_catalog();
    let query = normalize_query("rock".to_owned(), "en-US".to_owned());
    let excluded = SearchConstraints {
        excluded_station_ids: BTreeSet::from(["station-rock-001".to_owned()]),
        ..constraints(10, 0)
    };

    let candidates = repository.search_candidates(&query, &excluded);

    let ids: Vec<&str> = candidates
        .iter()
        .map(|row| row.station.id.as_str())
        .collect();
    // Rock-002 leads two branches; Radio Rock leads only name similarity.
    assert_eq!(ids, ["station-rock-002", "station-rock-ru-001"]);
    // Ranks are assigned after the exclusion, so the best survivors are rank 1.
    assert_eq!(candidates[0].ranks.tags, Some(1));
    assert_eq!(candidates[1].ranks.tags, Some(2));
}

fn station_with(id: &str, name: &str, tags: &[&str]) -> Station {
    Station {
        name: name.to_owned(),
        tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
        ..station(id)
    }
}

#[test]
fn a_typo_reaches_the_station_through_text_and_name_similarity() {
    let repository = InMemoryStationRepository::from_stations(vec![
        station_with("generic", "Generic Radio", &["marker"]),
        station_with("target", "Sundown", &["marker"]),
    ]);
    let mut query = normalize_query("sundowm".to_owned(), "en-US".to_owned());
    query.tags = vec!["marker".to_owned()];

    let candidates = repository.search_candidates(&query, &constraints(10, 0));

    let target = candidates
        .iter()
        .find(|row| row.station.id == "target")
        .expect("the fuzzy match is a candidate");
    // The fuzzy match leads the text and name-similarity branches, and it makes
    // the station echo the request, so it also leads the tags branch: first in
    // every executed branch is exactly 1.0.
    assert_eq!(target.ranks, ranks(Some(1), Some(1), Some(1), None));
    assert_eq!(target.score, 1.0);
}

#[test]
fn equal_tag_counts_are_ordered_by_the_request_echo_then_id() {
    let repository = InMemoryStationRepository::from_stations(vec![
        station_with("a-generic", "Generic Radio", &["marker"]),
        station_with("b-long", "All Rock All Day", &["marker"]),
        station_with("c-short", "Rock Radio", &["marker"]),
        station_with("d-long", "Rock Music Radio", &["marker"]),
    ]);
    let mut query = normalize_query("rock".to_owned(), "en-US".to_owned());
    query.tags = vec!["marker".to_owned()];

    let candidates = repository.search_candidates(&query, &constraints(10, 0));

    let tag_ranks: Vec<(&str, Option<u32>)> = candidates
        .iter()
        .map(|row| (row.station.id.as_str(), row.ranks.tags))
        .collect();
    // Every station carries the one requested tag. The echo orders them by the
    // text strength (two tokens before three, three before four), and only a
    // station without any text match falls back to the station ID.
    assert_eq!(
        tag_ranks,
        [
            ("c-short", Some(1)),
            ("d-long", Some(2)),
            ("b-long", Some(3)),
            ("a-generic", Some(4)),
        ]
    );
}
