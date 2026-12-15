//! In-memory evaluation of the three lexical branches. It mirrors the PostgreSQL
//! search SQL branch by branch, so both repositories feed the same ranks to the
//! shared fusion function.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use super::candidates::{RankedCandidate, candidate_budget};
use super::fusion::{Branch, BranchRanks, BranchSet};
use super::lexical::{self, TextSignals};
use super::trigram;
use crate::search::{SearchConstraints, SearchQuery, Station, tokenize};

/// Ranks every lexical branch of one query over the already-loaded catalog and
/// returns the unthresholded fused candidates.
///
/// Exclusions and the explicit language/country filters apply before ranking, as
/// the hard filters do in SQL. The catalog keeps no stream health, so there is no
/// health filter here. Each branch keeps its `budget` best stations, as the SQL
/// branches do. The embedding is ignored: without station vectors the vector
/// branch never executes, so a term query normalizes by two branches and a
/// genre-only query by one.
pub(in crate::search) fn lexical_candidates(
    stations: &[Station],
    query: &SearchQuery,
    constraints: &SearchConstraints,
) -> Vec<RankedCandidate> {
    let budget = candidate_budget(constraints);
    let executed =
        BranchSet::for_query(!query.tags.is_empty(), !query.term_groups.is_empty(), false);
    if executed == BranchSet::EMPTY {
        return Vec::new();
    }
    let eligible: Vec<&Station> = stations
        .iter()
        .filter(|station| !constraints.excluded_station_ids.contains(&station.id))
        .filter(|station| filter_allows(query.language.as_deref(), || station.language.as_deref()))
        .filter(|station| {
            filter_allows(query.country_code.as_deref(), || {
                station.country_code.as_deref()
            })
        })
        .collect();

    let mut tag_branch: Vec<Member> = Vec::new();
    let mut text_branch: Vec<Member> = Vec::new();
    let mut trigram_branch: Vec<Member> = Vec::new();
    for station in &eligible {
        let name_lower = station.name.to_lowercase();
        let signals = text_signals(station, query, &name_lower);
        let text_strength =
            (signals.matched_groups > 0).then(|| signals.strength(query.core_term_count));
        if let Some(strength) = tag_strength(station, query) {
            tag_branch.push(Member::new(station, strength, text_strength));
        }
        if let Some(strength) = text_strength {
            text_branch.push(Member::new(station, strength, None));
        }
        if let Some(strength) = trigram_strength(query, &name_lower) {
            trigram_branch.push(Member::new(station, strength, None));
        }
    }

    let mut ranks: BTreeMap<&str, BranchRanks> = BTreeMap::new();
    for (branch, members) in [
        (Branch::Tags, &mut tag_branch),
        (Branch::Text, &mut text_branch),
        (Branch::Trigram, &mut trigram_branch),
    ] {
        assign_ranks(members, budget, branch, &mut ranks);
    }

    eligible
        .into_iter()
        .filter_map(|station| {
            let ranks = ranks.remove(station.id.as_str())?;
            RankedCandidate::new(station.clone(), ranks, executed)
        })
        .collect()
}

/// One member of a branch with its ranking key.
#[derive(Clone, Copy)]
struct Member<'station> {
    station: &'station Station,
    /// Primary strength of the branch.
    strength: f64,
    /// Text-branch strength, the echo of the request in the station text; only
    /// the tags branch uses it, to order stations carrying equally many tags.
    echo: Option<f64>,
}

impl<'station> Member<'station> {
    fn new(station: &'station Station, strength: f64, echo: Option<f64>) -> Self {
        Self {
            station,
            strength,
            echo,
        }
    }

    /// Strength descending, echo descending (absent last), station ID ascending:
    /// the ordering of the SQL `ROW_NUMBER() OVER` of every branch.
    fn compare(left: &Self, right: &Self) -> Ordering {
        right
            .strength
            .total_cmp(&left.strength)
            .then_with(|| match (left.echo, right.echo) {
                (Some(left_echo), Some(right_echo)) => right_echo.total_cmp(&left_echo),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => Ordering::Equal,
            })
            .then_with(|| left.station.id.cmp(&right.station.id))
    }
}

/// A hard filter passes only when it is absent or matches the station exactly.
fn filter_allows<'station>(
    requested: Option<&str>,
    actual: impl Fn() -> Option<&'station str>,
) -> bool {
    requested.is_none_or(|value| actual() == Some(value))
}

/// Number of requested catalog tags the station carries; `None` when it carries none.
fn tag_strength(station: &Station, query: &SearchQuery) -> Option<f64> {
    let matched = query
        .tags
        .iter()
        .filter(|tag| station.tags.iter().any(|station_tag| station_tag == *tag))
        .count();
    (matched > 0).then_some(matched as f64)
}

/// Text-branch signals counted per term group: exact token matches against the
/// station's searchable text, fuzzy name matches, and the name-based bonuses.
fn text_signals(station: &Station, query: &SearchQuery, name_lower: &str) -> TextSignals {
    let tokens = searchable_tokens(station);
    let name_tokens = lexical::name_tokens(&station.name);
    let normalized = lexical::normalized_name(&station.name);
    let mut signals = TextSignals {
        name_token_count: name_tokens.len(),
        ordered_name_match: query.prefer_station_name
            && query
                .station_name_hint_queries
                .iter()
                .any(|hint| !hint.is_empty() && normalized.contains(hint.as_str())),
        ..TextSignals::default()
    };
    for group in &query.term_groups {
        // Substring and name-token signals are evaluated for matched groups
        // only, exactly like the SQL text branch.
        let matched = group.iter().any(|variant| tokens.contains(variant))
            || group
                .iter()
                .any(|variant| long_term(variant) && trigram::is_similar(name_lower, variant));
        if !matched {
            continue;
        }
        signals.matched_groups += 1;
        if group
            .iter()
            .any(|variant| long_term(variant) && name_lower.contains(variant.as_str()))
        {
            signals.substring_groups += 1;
        }
        if group
            .iter()
            .any(|variant| name_tokens.iter().any(|token| token == variant))
        {
            signals.name_token_groups += 1;
        }
    }
    signals
}

/// Best trigram similarity between the station name and a query term; `None` when
/// the name is not similar to any term.
fn trigram_strength(query: &SearchQuery, name_lower: &str) -> Option<f64> {
    query
        .term_groups
        .iter()
        .flatten()
        .filter(|variant| long_term(variant))
        .map(|variant| trigram::similarity(name_lower, variant))
        .max_by(f64::total_cmp)
        .filter(|strength| *strength > trigram::TRIGRAM_SIMILARITY_THRESHOLD)
}

/// Whether the term is long enough for trigram matching (the SQL `length(term) >= 3`).
fn long_term(term: &str) -> bool {
    term.chars().count() >= trigram::MIN_TRIGRAM_TERM_LEN
}

/// Tokens PostgreSQL indexes for the station: the raw name, its camelCase-split
/// form, the tags, the language, and the country code.
fn searchable_tokens(station: &Station) -> BTreeSet<String> {
    let mut tokens = BTreeSet::new();
    tokens.extend(lexical::alphanumeric_tokens(&station.name));
    tokens.extend(tokenize(&station.name));
    for tag in &station.tags {
        tokens.extend(lexical::alphanumeric_tokens(tag));
    }
    for value in [&station.language, &station.country_code]
        .into_iter()
        .flatten()
    {
        tokens.extend(lexical::alphanumeric_tokens(value));
    }
    tokens
}

/// Sorts one branch by its member ordering, keeps the `budget` best, and records
/// their 1-based ranks.
fn assign_ranks<'station>(
    members: &mut [Member<'station>],
    budget: usize,
    branch: Branch,
    ranks: &mut BTreeMap<&'station str, BranchRanks>,
) {
    members.sort_by(Member::compare);
    for (index, member) in members.iter().take(budget).enumerate() {
        let rank = u32::try_from(index + 1).expect("branch budget fits in u32");
        ranks
            .entry(member.station.id.as_str())
            .or_default()
            .set(branch, Some(rank));
    }
}
