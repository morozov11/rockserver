//! Pinned E0 semantic and metadata baselines, measurement metrics, and the
//! regression criterion evaluated for each language.

use std::collections::BTreeSet;

/// Candidate budget of the ANN branch in the production search SQL.
pub(super) const ANN_CANDIDATE_LIMIT: i64 = 200;

/// Search mode under measurement: with or without query and station vectors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    /// gRPC embedder filled the station vectors; queries carry a vector.
    Semantic,
    /// No embeddings: the three lexical branches only.
    Metadata,
}

/// Reference numbers of one language on the pinned `2026.08.2-mobile.1` catalog
/// with the deterministic parser. Since the E9 acceptance decision (2026-12-11)
/// they are the accepted E9 measurements: the evaluator guards them.
pub(crate) struct Baseline {
    language: &'static str,
    top1: f64,
    top3: f64,
    top5: f64,
    recall5: f64,
    recall10: f64,
    mrr: f64,
    empty: usize,
    /// Negative queries that received at least one station.
    pub(crate) negatives: usize,
}

/// Semantic mode of the accepted E9 ranking (RRF, threshold 0.35), measured
/// 2026-12-15 on the E9 build; the pre-E9 numbers it replaced are recorded in
/// `docs/roadmap/ai-provider-architecture.md` («Результат выполнения E9»).
const SEMANTIC_BASELINES: [Baseline; 2] = [
    Baseline {
        language: "en",
        top1: 0.234,
        top3: 0.383,
        top5: 0.426,
        recall5: 0.401,
        recall10: 0.438,
        // A measured value that happens to approximate 1/π; the constant is
        // meaningless here, so the literal stays.
        #[allow(clippy::approx_constant)]
        mrr: 0.318,
        empty: 0,
        negatives: 18,
    },
    Baseline {
        language: "ru",
        top1: 0.256,
        top3: 0.385,
        top5: 0.436,
        recall5: 0.393,
        recall10: 0.483,
        mrr: 0.320,
        empty: 0,
        negatives: 7,
    },
];

/// Metadata-only mode of the accepted E9 ranking (RRF, threshold 0.35),
/// measured 2026-12-15 on the E9 build; the pre-E9 numbers it replaced are
/// recorded in `docs/roadmap/ai-provider-architecture.md` («Результат
/// выполнения E9»).
const METADATA_BASELINES: [Baseline; 2] = [
    Baseline {
        language: "en",
        top1: 0.255,
        top3: 0.362,
        top5: 0.383,
        recall5: 0.358,
        recall10: 0.417,
        mrr: 0.317,
        empty: 0,
        negatives: 19,
    },
    Baseline {
        language: "ru",
        top1: 0.128,
        top3: 0.179,
        top5: 0.282,
        recall5: 0.269,
        recall10: 0.436,
        mrr: 0.191,
        empty: 0,
        negatives: 9,
    },
];

/// The pre-E9 numbers of one language in a mode.
pub(crate) fn baseline(mode: Mode, language: &str) -> &'static Baseline {
    let baselines = match mode {
        Mode::Semantic => &SEMANTIC_BASELINES,
        Mode::Metadata => &METADATA_BASELINES,
    };
    baselines
        .iter()
        .find(|baseline| baseline.language == language)
        .unwrap_or_else(|| panic!("no baseline for {language}"))
}

/// Top-k hit rates, recall, MRR, empty-answer count, and latency per evaluated case.
#[derive(Default)]
pub(crate) struct Metrics {
    cases: usize,
    top1_hits: usize,
    top3_hits: usize,
    top5_hits: usize,
    recall_5_sum: f64,
    recall_10_sum: f64,
    reciprocal_rank_sum: f64,
    empty_results: usize,
    latencies_ms: Vec<f64>,
}

impl Metrics {
    /// Records one ranked answer against its relevant station ids and latency.
    pub(crate) fn record(&mut self, relevant: &[String], result_ids: &[String], elapsed_ms: f64) {
        self.cases += 1;
        let relevant = relevant.iter().map(String::as_str).collect::<BTreeSet<_>>();
        let hit_within = |limit: usize| {
            result_ids
                .iter()
                .take(limit)
                .any(|id| relevant.contains(id.as_str()))
        };
        self.top1_hits += usize::from(hit_within(1));
        self.top3_hits += usize::from(hit_within(3));
        self.top5_hits += usize::from(hit_within(5));
        let recall = |limit: usize| {
            result_ids
                .iter()
                .take(limit)
                .filter(|id| relevant.contains(id.as_str()))
                .count() as f64
                / relevant.len() as f64
        };
        self.recall_5_sum += recall(5);
        self.recall_10_sum += recall(10);
        self.reciprocal_rank_sum += result_ids
            .iter()
            .position(|id| relevant.contains(id.as_str()))
            .map_or(0.0, |rank| 1.0 / (rank + 1) as f64);
        self.empty_results += usize::from(result_ids.is_empty());
        self.latencies_ms.push(elapsed_ms);
    }

    /// Fraction of cases whose top result is relevant.
    pub(crate) fn top1(&self) -> f64 {
        self.top1_hits as f64 / self.cases.max(1) as f64
    }
    /// Fraction of cases with a relevant result in the top three.
    pub(crate) fn top3(&self) -> f64 {
        self.top3_hits as f64 / self.cases.max(1) as f64
    }
    /// Fraction of cases with a relevant result in the top five.
    pub(crate) fn top5(&self) -> f64 {
        self.top5_hits as f64 / self.cases.max(1) as f64
    }
    /// Mean recall across the first five results.
    pub(crate) fn recall5(&self) -> f64 {
        self.recall_5_sum / self.cases.max(1) as f64
    }
    /// Mean recall across the first ten results.
    pub(crate) fn recall10(&self) -> f64 {
        self.recall_10_sum / self.cases.max(1) as f64
    }
    /// Mean reciprocal rank of the first relevant result.
    pub(crate) fn mrr(&self) -> f64 {
        self.reciprocal_rank_sum / self.cases.max(1) as f64
    }
    /// Answers of the measured cases that returned no station.
    pub(crate) fn empty_results(&self) -> usize {
        self.empty_results
    }

    /// Formats the aggregate metrics and sorted latency percentiles for reporting.
    pub(crate) fn summary(&mut self) -> String {
        self.latencies_ms.sort_by(f64::total_cmp);
        let percentile = |fraction: f64| {
            let index = ((self.latencies_ms.len() - 1) as f64 * fraction).ceil() as usize;
            self.latencies_ms[index]
        };
        let n = self.cases.max(1) as f64;
        format!(
            "n={} top1={:.3} top3={:.3} top5={:.3} recall@5={:.3} recall@10={:.3} mrr={:.3} empty={} latency_p50_ms={:.1} latency_p95_ms={:.1}",
            self.cases,
            self.top1_hits as f64 / n,
            self.top3_hits as f64 / n,
            self.top5_hits as f64 / n,
            self.recall_5_sum / n,
            self.recall_10_sum / n,
            self.reciprocal_rank_sum / n,
            self.empty_results,
            percentile(0.50),
            percentile(0.95),
        )
    }
}

/// The E0 regression criterion, evaluated for one language: Top-1/3/5 not
/// worse, Recall@5/10 and MRR not below baseline − 0.02, no more empty answers.
/// Baselines are published rounded to three decimals, so hit-rate comparisons
/// tolerate half that rounding step.
#[derive(Debug, Default)]
pub(crate) struct Regression {
    /// Human-readable violations; empty when the criterion holds.
    pub failures: Vec<String>,
}

impl Regression {
    /// Whether every clause of the criterion holds.
    pub fn passed(&self) -> bool {
        self.failures.is_empty()
    }
}

pub(crate) fn regression(baseline: &Baseline, metrics: &Metrics) -> Regression {
    let language = baseline.language;
    let tolerance = 0.02_f64;
    let rounding = 0.0005_f64;
    let mut failures = Vec::new();
    let mut top = |name: &str, value: f64, reference: f64| {
        if value < reference - rounding {
            failures.push(format!(
                "{language} {name} {value:.3} below baseline {reference:.3}"
            ));
        }
    };
    top("top1", metrics.top1(), baseline.top1);
    top("top3", metrics.top3(), baseline.top3);
    top("top5", metrics.top5(), baseline.top5);
    let mut recall = |name: &str, value: f64, reference: f64| {
        if value < reference - tolerance {
            failures.push(format!(
                "{language} {name} {value:.3} below baseline {reference:.3} - {tolerance}"
            ));
        }
    };
    recall("recall@5", metrics.recall5(), baseline.recall5);
    recall("recall@10", metrics.recall10(), baseline.recall10);
    recall("mrr", metrics.mrr(), baseline.mrr);
    if metrics.empty_results() > baseline.empty {
        failures.push(format!(
            "{language} empty answers {} above baseline {}",
            metrics.empty_results(),
            baseline.empty
        ));
    }
    Regression { failures }
}

/// Semantic-mode gate of the E0 evaluation: the fused ranking must not regress
/// against the accepted E9 numbers of the same mode.
pub(crate) fn assert_against_semantic_baseline(language: &str, metrics: &Metrics) {
    let report = regression(baseline(Mode::Semantic, language), metrics);
    assert!(
        report.passed(),
        "regression against the accepted E9 semantic baseline: {:?}",
        report.failures
    );
}

/// Metadata-only gate of the E0 evaluation: the same criterion without vectors.
pub(crate) fn assert_against_metadata_baseline(language: &str, metrics: &Metrics) {
    let report = regression(baseline(Mode::Metadata, language), metrics);
    assert!(
        report.passed(),
        "regression against the accepted E9 metadata baseline: {:?}",
        report.failures
    );
}

#[test]
fn top_hits_use_the_first_k_results_only() {
    let mut metrics = Metrics::default();
    metrics.record(&["a".into()], &["x".into(), "a".into()], 1.0);
    assert_eq!(metrics.top1_hits, 0);
    assert_eq!(metrics.top3_hits, 1);
    assert_eq!(metrics.recall_5_sum, 1.0);
}
