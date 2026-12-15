//! Ranking: reciprocal-rank fusion of the candidate branches and the pipeline
//! every repository shares to turn fused candidates into ranked stations.

mod candidates;
mod fusion;
mod in_memory;
mod lexical;
mod trigram;

#[cfg(test)]
mod tests;

pub use candidates::{RankedCandidate, candidate_budget, compare, paginate};
pub use fusion::{Branch, BranchRanks, BranchSet, RRF_K, contribution, rrf_expression};
pub(super) use in_memory::lexical_candidates;
pub use lexical::{ORDERED_NAME_BONUS, SUBSTRING_WEIGHT};
pub use trigram::{MIN_TRIGRAM_TERM_LEN, TRIGRAM_SIMILARITY_THRESHOLD};
