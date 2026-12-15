//! Reciprocal-rank fusion (RRF): the single score definition shared by every
//! station repository (roadmap E9, audits 2 and 3).

/// RRF smoothing constant: rank 1 of a branch contributes `1 / (k + 1)` of a vote.
pub const RRF_K: f64 = 60.0;

/// One candidate branch of a search.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Branch {
    /// Stations carrying a requested catalog tag.
    Tags,
    /// Stations whose text matches a query term group exactly or by name similarity.
    Text,
    /// Stations whose name is trigram-similar to a query term.
    Trigram,
    /// Stations nearest to the query embedding.
    Vector,
}

impl Branch {
    /// All branches in the fixed summation order of the fused score.
    pub const ALL: [Branch; 4] = [Branch::Tags, Branch::Text, Branch::Trigram, Branch::Vector];

    /// Short label used in explanations.
    pub const fn name(self) -> &'static str {
        match self {
            Branch::Tags => "tags",
            Branch::Text => "text",
            Branch::Trigram => "name similarity",
            Branch::Vector => "vector",
        }
    }

    /// Column stem of the branch rank in the PostgreSQL search SQL.
    pub const fn column(self) -> &'static str {
        match self {
            Branch::Tags => "tag",
            Branch::Text => "text",
            Branch::Trigram => "trigram",
            Branch::Vector => "vector",
        }
    }
}

/// The set of branches a search executed; its size is `M` in the score denominator.
///
/// A branch that ran but produced no candidates still counts: an irrelevant
/// top result therefore never reaches `1.0` on a single branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BranchSet(u8);

impl BranchSet {
    /// No branches: a query without tags and terms matches nothing.
    pub const EMPTY: Self = Self(0);

    /// A set holding only `branch`.
    pub const fn single(branch: Branch) -> Self {
        Self(1 << branch as u8)
    }

    /// The branches a query executes. The tags branch needs a requested tag, the
    /// text and name-similarity branches need a term, and the vector branch needs
    /// a compatible query embedding. A branch without input does not execute and
    /// is not counted, exactly like the vector branch without a query vector; a
    /// genre-only request therefore normalizes by its single branch instead of
    /// being capped at one third.
    pub const fn for_query(has_tags: bool, has_terms: bool, has_vector: bool) -> Self {
        if !has_tags && !has_terms {
            return Self::EMPTY;
        }
        let mut branches = 0;
        if has_tags {
            branches |= 1 << Branch::Tags as u8;
        }
        if has_terms {
            branches |= 1 << Branch::Text as u8;
            branches |= 1 << Branch::Trigram as u8;
        }
        if has_vector {
            branches |= 1 << Branch::Vector as u8;
        }
        Self(branches)
    }

    /// Whether `branch` ran in this search.
    pub const fn contains(self, branch: Branch) -> bool {
        self.0 & (1 << branch as u8) != 0
    }

    /// Whether the query executes no branch at all.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Number of executed branches (`M`).
    pub const fn len(self) -> u8 {
        self.0.count_ones() as u8
    }
}

/// 1-based rank of one station inside each branch; `None` means it is not a candidate there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BranchRanks {
    pub tags: Option<u32>,
    pub text: Option<u32>,
    pub trigram: Option<u32>,
    pub vector: Option<u32>,
}

impl BranchRanks {
    /// Rank inside `branch`, when the station is one of its candidates.
    pub const fn get(self, branch: Branch) -> Option<u32> {
        match branch {
            Branch::Tags => self.tags,
            Branch::Text => self.text,
            Branch::Trigram => self.trigram,
            Branch::Vector => self.vector,
        }
    }

    /// Records (or clears with `None`) the rank inside `branch`.
    pub fn set(&mut self, branch: Branch, rank: Option<u32>) {
        match branch {
            Branch::Tags => self.tags = rank,
            Branch::Text => self.text = rank,
            Branch::Trigram => self.trigram = rank,
            Branch::Vector => self.vector = rank,
        }
    }
}

/// Weight of one branch vote: `(k + 1) / (k + rank)`, exactly `1.0` at rank 1.
///
/// The expression is written in the same operation order as [`rrf_expression`];
/// both evaluate IEEE-754 doubles, so the values are bit-identical and the
/// SQL-side threshold and ordering equal the Rust ones.
pub fn contribution(rank: u32) -> f64 {
    (RRF_K + 1.0) / (RRF_K + f64::from(rank))
}

/// The fusion as a PostgreSQL `float8` expression over `<branch>_rank` columns,
/// divided by the parameter `executed_param` (the number of executed branches).
///
/// This is the SQL twin of [`BranchRanks::score`]: branches are summed in
/// [`Branch::ALL`] order, an absent branch adds zero, and PostgreSQL computes
/// `float8` exactly like Rust computes `f64`.
pub fn rrf_expression(executed_param: &str) -> String {
    let k = format!("{RRF_K}::float8");
    let votes: Vec<String> = Branch::ALL
        .iter()
        .map(|branch| {
            format!(
                "COALESCE(({k} + 1.0) / ({k} + {}_rank), 0.0::float8)",
                branch.column()
            )
        })
        .collect();
    format!("({}) / {executed_param}::float8", votes.join("\n      + "))
}

impl BranchRanks {
    /// Fused score in `(0, 1]`, or `None` when the station is no candidate of any executed branch.
    ///
    /// `score = Σ (k + 1) / (k + rank) / M`, algebraically `rrf / rrf_max` with
    /// `rrf_max = M / (k + 1)`: a station ranked first in every executed branch
    /// scores exactly `1.0`. Branches are summed in [`Branch::ALL`] order, absent
    /// branches skipped — adding `0.0` is exact, so the sum equals the SQL
    /// expression that adds `COALESCE(..., 0)` per branch. Ranks of branches that
    /// did not execute are ignored.
    pub fn score(self, executed: BranchSet) -> Option<f64> {
        let mut total = 0.0;
        let mut matched = false;
        for branch in Branch::ALL {
            if let Some(rank) = executed
                .contains(branch)
                .then_some(self.get(branch))
                .flatten()
            {
                matched = true;
                total += contribution(rank);
            }
        }
        matched.then(|| total / f64::from(executed.len()))
    }
}
