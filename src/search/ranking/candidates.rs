//! Shared ranking pipeline over fused candidates: ordering, the relevance
//! threshold, pagination, and the public result rows. Every repository ends its
//! search here, so all public scores come from one fusion function.

use std::cmp::Ordering;

use super::fusion::{Branch, BranchRanks, BranchSet};
use crate::search::{MIN_RELEVANCE_SCORE, RankedStation, SearchConstraints, Station};

/// Candidates each branch contributes before fusion, as a multiple of the page depth.
const BRANCH_BUDGET_FACTOR: usize = 20;
/// Lower bound of the per-branch candidate budget.
const MIN_BRANCH_BUDGET: usize = 200;

/// One station with its branch ranks and fused score, before threshold and pagination.
#[derive(Clone, Debug, PartialEq)]
pub struct RankedCandidate {
    pub station: Station,
    pub ranks: BranchRanks,
    /// Fused RRF score in `(0, 1]`.
    pub score: f64,
}

impl RankedCandidate {
    /// Fuses `ranks`; `None` when the station is a candidate of no executed branch.
    pub fn new(station: Station, ranks: BranchRanks, executed: BranchSet) -> Option<Self> {
        let score = ranks.score(executed)?;
        Some(Self {
            station,
            ranks,
            score,
        })
    }

    /// The public row for this candidate; scores below [`MIN_RELEVANCE_SCORE`] yield `None`.
    pub fn into_ranked(self, total_matches: Option<usize>) -> Option<RankedStation> {
        if self.score < MIN_RELEVANCE_SCORE {
            return None;
        }
        Some(RankedStation {
            reason: describe(self.score, self.ranks),
            score: self.score,
            total_matches,
            station: self.station,
        })
    }
}

/// Score descending, then station ID ascending — the only ordering rule of search results.
pub fn compare(left: &RankedCandidate, right: &RankedCandidate) -> Ordering {
    right
        .score
        .total_cmp(&left.score)
        .then_with(|| left.station.id.cmp(&right.station.id))
}

/// Candidates each branch may contribute for a page: twenty times the requested
/// depth (limit plus offset), at least 200.
pub fn candidate_budget(constraints: &SearchConstraints) -> usize {
    constraints
        .limit
        .saturating_add(constraints.offset)
        .saturating_mul(BRANCH_BUDGET_FACTOR)
        .max(MIN_BRANCH_BUDGET)
}

/// Sorts candidates, applies the relevance threshold before pagination, and returns
/// the requested page; `total_matches` counts every candidate above the threshold.
///
/// The threshold runs before `offset`/`limit`, so pages stay full and consistent
/// with the published total instead of shrinking after the repository paged them.
pub fn paginate(
    mut candidates: Vec<RankedCandidate>,
    constraints: &SearchConstraints,
) -> Vec<RankedStation> {
    candidates.sort_by(compare);
    candidates.retain(|candidate| candidate.score >= MIN_RELEVANCE_SCORE);
    let total = candidates.len();
    candidates
        .into_iter()
        .skip(constraints.offset)
        .take(constraints.limit)
        .filter_map(|candidate| candidate.into_ranked(Some(total)))
        .collect()
}

/// Explains a fused score through the branches that produced it, in branch order.
pub fn describe(score: f64, ranks: BranchRanks) -> String {
    let branches: Vec<String> = Branch::ALL
        .iter()
        .filter_map(|branch| {
            ranks
                .get(*branch)
                .map(|rank| format!("{} #{rank}", branch.name()))
        })
        .collect();
    let summary = if branches.is_empty() {
        "no branch".to_owned()
    } else {
        branches.join(", ")
    };
    format!("RRF {score:.3}: {summary}.")
}
