//! Per-case diagnostics of the E9 calibration: the retained candidates of a
//! reference query with their branch ranks, the page the service would serve,
//! and where the expected stations sit.

use rockserver::search::{Branch, RankedCandidate, taxonomy::GenreTaxonomy};

use super::e0_semantic::Mode;
use super::e9_threshold::{Collected, PAGE};
use super::e9_what_if::answer;

/// Compact diagnostic of one candidate: name, fused score, branch ranks, ID.
fn describe(candidate: &RankedCandidate) -> String {
    let ranks = Branch::ALL
        .iter()
        .filter_map(|branch| {
            candidate
                .ranks
                .get(*branch)
                .map(|rank| format!("{}#{rank}", branch.column()))
        })
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{}|{:.3}|{}|{}",
        candidate.station.name, candidate.score, ranks, candidate.station.id
    )
}

/// Prints the retained candidates of one case, the page the service would
/// serve at the production threshold, and where its expected stations sit.
pub(super) fn dump_case(mode: Mode, language: &str, case: &Collected, taxonomy: &GenreTaxonomy) {
    let equal = [1.0; 4];
    let threshold = rockserver::search::MIN_RELEVANCE_SCORE;
    let retained: Vec<&RankedCandidate> = case
        .candidates
        .iter()
        .filter(|candidate| candidate.score >= threshold)
        .collect();
    let expected = retained
        .iter()
        .enumerate()
        .find(|(_, candidate)| case.relevant.contains(&candidate.station.id))
        .map(|(index, candidate)| (index + 1, describe(candidate)));
    let top: Vec<String> = retained
        .iter()
        .take(8)
        .map(|candidate| describe(candidate))
        .collect();
    let name_of = |id: &str| {
        retained
            .iter()
            .find(|candidate| candidate.station.id == id)
            .map(|candidate| candidate.station.name.clone())
            .unwrap_or_else(|| id.to_owned())
    };
    let served: Vec<String> = answer(case, &equal, threshold, taxonomy, PAGE)
        .iter()
        .map(String::as_str)
        .take(8)
        .map(name_of)
        .collect();
    println!(
        "e9_case mode={mode:?} lang={language} query={:?} expected={:?} first_expected={expected:?} retained={} top={top:?} served={served:?}",
        case.query,
        case.relevant,
        retained.len()
    );
}
