//! Threshold sweep of one fusion over collected candidates: the roadmap
//! formula with equal branch weights, then what-if weights that favor the
//! precise branches (text, vector) over the coarse tag membership and the
//! single-term name similarity. Every fusion sees the same candidates, so a
//! formula question is answered with numbers before any code moves.

use rockserver::search::{Branch, BranchSet, RRF_K, RankedCandidate, taxonomy::GenreTaxonomy};

use super::e0_semantic::{Metrics, Mode, regression};
use super::e9_threshold::{Collected, LanguageSets, MANDATORY_DEPTH, PAGE, mandatory_not_worse};

/// Branch weights of a fusion, in [`Branch::ALL`] order.
pub(super) type Weights = [f64; 4];

/// The valid threshold of one fusion in one language with its non-empty
/// negatives, or `None` when no threshold of the grid satisfies the criterion.
pub(super) type Best = Option<(f64, usize)>;

/// The fusions under test.
pub(super) const FUSIONS: [(&str, Weights); 5] = [
    ("equal", [1.0, 1.0, 1.0, 1.0]),
    ("half-coarse", [0.5, 1.0, 0.5, 1.0]),
    ("quarter-trigram", [0.5, 1.0, 0.25, 1.0]),
    ("no-trigram", [0.5, 1.0, 0.0, 1.0]),
    ("quarter-coarse", [0.25, 1.0, 0.25, 1.0]),
];

/// Fused score of a candidate: `Σ w·(k+1)/(k+rank) / Σ w` over the executed
/// branches; equal weights are the roadmap formula.
pub(super) fn fused(
    candidate: &RankedCandidate,
    weights: &Weights,
    executed: BranchSet,
) -> Option<f64> {
    let mut total = 0.0;
    let mut weight_sum = 0.0;
    for (index, branch) in Branch::ALL.iter().enumerate() {
        if !executed.contains(*branch) {
            continue;
        }
        weight_sum += weights[index];
        if let Some(rank) = candidate.ranks.get(*branch) {
            total += weights[index] * (RRF_K + 1.0) / (RRF_K + f64::from(rank));
        }
    }
    (weight_sum > 0.0).then(|| total / weight_sum)
}

/// The page the service would return at `threshold`: retained candidates in
/// search order, cut to the page, then the service's genre post-filter with its
/// hierarchy fallback.
pub(super) fn answer(
    collected: &Collected,
    weights: &Weights,
    threshold: f64,
    taxonomy: &GenreTaxonomy,
    depth: usize,
) -> Vec<String> {
    let mut retained: Vec<(f64, &RankedCandidate)> = collected
        .candidates
        .iter()
        .filter_map(|candidate| {
            fused(candidate, weights, collected.executed)
                .filter(|score| *score >= threshold)
                .map(|score| (score, candidate))
        })
        .collect();
    retained.sort_by(|(left_score, left), (right_score, right)| {
        right_score
            .total_cmp(left_score)
            .then_with(|| left.station.id.cmp(&right.station.id))
    });
    let page: Vec<&RankedCandidate> = retained
        .into_iter()
        .take(depth)
        .map(|(_, candidate)| candidate)
        .collect();
    let matching = |requested: &[String]| {
        page.iter()
            .filter(|candidate| {
                taxonomy.station_matches_requested_genre(requested, &candidate.station.tags)
            })
            .map(|candidate| candidate.station.id.clone())
            .collect::<Vec<_>>()
    };
    let exact = matching(&collected.tags);
    if !exact.is_empty() {
        return exact;
    }
    let parents = taxonomy.broaden_tags(&collected.tags);
    if !parents.is_empty() {
        let broadened = matching(&parents);
        if !broadened.is_empty() {
            return broadened;
        }
    }
    page.iter()
        .map(|candidate| candidate.station.id.clone())
        .collect()
}

/// Threshold grid: 0.05 steps over the unit interval plus 0.01 steps between
/// 0.20 and 0.60, where the branch votes `1/2`, `1/3`, and `1/4` interact.
fn threshold_grid() -> Vec<f64> {
    let mut grid: Vec<f64> = (1..=19)
        .map(|step| f64::from(step) * 5.0 / 100.0)
        .chain((20..=60).map(f64::from).map(|step| step / 100.0))
        .collect();
    grid.sort_by(f64::total_cmp);
    grid.dedup();
    grid
}

/// Ranks of the expected stations of the mandatory cases at a threshold.
fn mandatory_positions(
    mandatory: &[Collected],
    weights: &Weights,
    threshold: f64,
    taxonomy: &GenreTaxonomy,
) -> Vec<(String, Option<usize>)> {
    mandatory
        .iter()
        .map(|collected| {
            let position = answer(collected, weights, threshold, taxonomy, MANDATORY_DEPTH)
                .iter()
                .position(|id| collected.relevant.contains(id))
                .map(|index| index + 1);
            (collected.query.clone(), position)
        })
        .collect()
}

/// One grid line of a fusion at one threshold.
fn grid_line(
    overall: &Metrics,
    negatives_nonempty: usize,
    positions: &[(String, Option<usize>)],
    failures: &[String],
    passed: bool,
) -> String {
    format!(
        "top1={:.3} top3={:.3} top5={:.3} recall@5={:.3} recall@10={:.3} mrr={:.3} empty={} negatives={negatives_nonempty} mandatory={positions:?} passed={passed} violations={failures:?}",
        overall.top1(),
        overall.top3(),
        overall.top5(),
        overall.recall5(),
        overall.recall10(),
        overall.mrr(),
        overall.empty_results(),
    )
}

/// Scores one fusion over the threshold grid and returns the valid threshold
/// with the fewest non-empty negatives (`None` when no threshold passes). Fewest
/// false answers win; ties go to the larger threshold. The roadmap formula
/// prints its whole grid; every fusion prints its closest threshold, the one
/// with the fewest failed conditions.
fn evaluate(
    mode: Mode,
    sets: &LanguageSets,
    name: &str,
    weights: &Weights,
    taxonomy: &GenreTaxonomy,
) -> Option<(f64, usize)> {
    let verbose = name == "equal";
    let mut best: Option<(f64, usize)> = None;
    let mut closest: Option<(usize, usize, f64, String)> = None;
    for threshold in threshold_grid() {
        let mut overall = Metrics::default();
        for case in &sets.positives {
            let ids = answer(case, weights, threshold, taxonomy, PAGE);
            overall.record(&case.relevant, &ids, 0.0);
        }
        let negatives_nonempty = sets
            .negatives
            .iter()
            .filter(|case| !answer(case, weights, threshold, taxonomy, PAGE).is_empty())
            .count();
        let report = regression(sets.reference, &overall);
        let positions = mandatory_positions(&sets.mandatory, weights, threshold, taxonomy);
        let mandatory_ok = mandatory_not_worse(mode, &positions);
        let passed = report.passed() && mandatory_ok;
        let line = grid_line(
            &overall,
            negatives_nonempty,
            &positions,
            &report.failures,
            passed,
        );
        if verbose {
            println!(
                "e9_sweep mode={mode:?} lang={} T={threshold:.2} {line}",
                sets.language
            );
        }
        let failures = report.failures.len() + usize::from(!mandatory_ok);
        let closer =
            closest
                .as_ref()
                .is_none_or(|(best_failures, best_negatives, best_threshold, _)| {
                    failures < *best_failures
                        || (failures == *best_failures
                            && (negatives_nonempty < *best_negatives
                                || (negatives_nonempty == *best_negatives
                                    && threshold > *best_threshold)))
                });
        if closer {
            closest = Some((failures, negatives_nonempty, threshold, line));
        }
        let better = best.is_none_or(|(best_t, best_n)| {
            negatives_nonempty < best_n || (negatives_nonempty == best_n && threshold > best_t)
        });
        if passed && better {
            best = Some((threshold, negatives_nonempty));
        }
    }
    let (failures, _, threshold, line) = closest.expect("a non-empty grid");
    println!(
        "e9_closest mode={mode:?} lang={} fusion={name} T={threshold:.2} failed_conditions={failures} {line}",
        sets.language
    );
    match best {
        Some((threshold, negatives_nonempty)) => println!(
            "e9_choice mode={mode:?} lang={} fusion={name} T={threshold:.2} negatives={negatives_nonempty} baseline_negatives={}",
            sets.language, sets.reference.negatives
        ),
        None => println!(
            "e9_choice mode={mode:?} lang={} fusion={name} none: no threshold of the grid satisfies the criterion",
            sets.language
        ),
    }
    best
}

/// Sweeps every fusion over one language set; returns each fusion's best
/// threshold in [`FUSIONS`] order.
pub(super) fn sweep_fusion(
    mode: Mode,
    sets: &LanguageSets,
    taxonomy: &GenreTaxonomy,
) -> Vec<(&'static str, Best)> {
    FUSIONS
        .iter()
        .map(|(name, weights)| (*name, evaluate(mode, sets, name, weights, taxonomy)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{FUSIONS, fused, threshold_grid};
    use rockserver::search::{BranchRanks, BranchSet, RankedCandidate, Station, StationHealth};

    #[test]
    fn threshold_grid_is_sorted_unique_and_dense_near_the_branch_votes() {
        let grid = threshold_grid();
        assert!(grid.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(grid.first(), Some(&0.05));
        assert_eq!(grid.last(), Some(&0.95));
        // Nineteen coarse steps up to 0.95 and forty-one fine steps up to 0.60;
        // the nine multiples of 0.05 between 0.20 and 0.60 appear in both.
        assert_eq!(grid.len(), 19 + 41 - 9);
        assert!(grid.contains(&0.51));
    }

    fn with_ranks(ranks: BranchRanks) -> RankedCandidate {
        let station = Station {
            id: "station".to_owned(),
            name: "Station".to_owned(),
            stream_url: "https://example.com/station".to_owned(),
            homepage_url: None,
            favicon_url: None,
            tags: Vec::new(),
            language: None,
            country_code: None,
            codec: None,
            bitrate_kbps: None,
            health: StationHealth::Unknown,
        };
        RankedCandidate::new(station, ranks, BranchSet::for_query(true, true, true))
            .expect("a candidate of some branch")
    }

    #[test]
    fn equal_weights_are_the_roadmap_formula_and_the_first_everywhere_scores_one() {
        let candidate = with_ranks(BranchRanks {
            tags: Some(1),
            text: Some(3),
            trigram: None,
            vector: Some(200),
        });
        let executed = BranchSet::for_query(true, true, true);
        assert_eq!(
            fused(&candidate, &[1.0; 4], executed),
            Some(candidate.score)
        );
        let first = with_ranks(BranchRanks {
            tags: Some(1),
            text: Some(1),
            trigram: Some(1),
            vector: Some(1),
        });
        for (name, weights) in FUSIONS {
            assert_eq!(fused(&first, &weights, executed), Some(1.0), "{name}");
        }
    }

    #[test]
    fn weights_scale_the_votes_and_an_unweighted_branch_adds_nothing() {
        let ranks = BranchRanks {
            tags: Some(1),
            text: None,
            trigram: Some(1),
            vector: Some(1),
        };
        let executed = BranchSet::for_query(true, true, true);
        let candidate = with_ranks(ranks);
        let half = fused(&candidate, &[0.5, 1.0, 0.0, 1.0], executed).unwrap();
        assert_eq!(half, 1.5 / 2.5);
    }
}
