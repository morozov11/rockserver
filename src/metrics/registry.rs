//! Process-local storage of bounded metric series.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, OnceLock},
};

use super::definitions::{LATENCY_BUCKETS_MS, MetricDef, MetricKind};

/// Upper bound of distinct label series per metric.
///
/// Unseen series beyond the cap collapse into the shared `series="overflow"`
/// bucket, so adversarial label diversity cannot grow the registry unbounded.
pub const MAX_SERIES_PER_METRIC: usize = 256;

/// Labels of the shared overflow series of every metric.
const OVERFLOW_LABELS: &[(&str, &str)] = &[("series", "overflow")];

/// One stored series value.
#[derive(Debug)]
enum Value {
    Counter(u64),
    Gauge(f64),
    Histogram(Histogram),
}

/// Accumulated samples of one latency series.
#[derive(Debug)]
struct Histogram {
    count: u64,
    sum_ms: f64,
    min_ms: f64,
    max_ms: f64,
    /// Incremental counts per [`LATENCY_BUCKETS_MS`] edge.
    buckets: Vec<u64>,
}

/// One stored series: its metric, sorted labels, and value.
struct Series {
    metric: &'static MetricDef,
    labels: Vec<(&'static str, String)>,
    value: Value,
}

/// Exported snapshot of one series.
#[derive(Debug)]
pub struct SnapshotRow {
    /// Metric family of the series.
    pub metric: &'static MetricDef,
    /// Sorted label pairs with owned values.
    pub labels: Vec<(&'static str, String)>,
    /// Accumulated value of the series.
    pub value: SnapshotValue,
}

/// Exported value of one series.
#[derive(Debug, PartialEq)]
pub enum SnapshotValue {
    /// Monotonic count.
    Counter(u64),
    /// Last observed value.
    Gauge(f64),
    /// Latency distribution; bucket edges are the exported upper bounds.
    Histogram {
        /// Total samples of the series.
        count: u64,
        /// Sum of all samples in milliseconds.
        sum_ms: f64,
        /// Smallest observed sample in milliseconds.
        min_ms: f64,
        /// Largest observed sample in milliseconds.
        max_ms: f64,
        /// Cumulative counts per upper bound, followed by `f64::INFINITY`.
        buckets: Vec<(f64, u64)>,
    },
}

/// Bounded, thread-safe metrics registry of counters, gauges, and histograms.
#[derive(Default)]
pub struct Registry {
    series: Mutex<BTreeMap<String, Series>>,
}

impl Registry {
    /// The process-wide registry wired into the production services.
    pub fn global() -> Arc<Self> {
        static GLOBAL: OnceLock<Arc<Registry>> = OnceLock::new();
        Arc::clone(GLOBAL.get_or_init(|| Arc::new(Registry::default())))
    }

    /// Creates an empty registry for isolated tests or tools.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `delta` to one counter series.
    pub fn record_counter(
        &self,
        metric: &'static MetricDef,
        labels: &[(&'static str, &str)],
        delta: u64,
    ) {
        self.update(metric, labels, MetricKind::Counter, |value| match value {
            Value::Counter(count) => *count = count.saturating_add(delta),
            _ => unreachable!("the series was created from the metric kind"),
        });
    }

    /// Sets one gauge series to `value`.
    pub fn set_gauge(
        &self,
        metric: &'static MetricDef,
        labels: &[(&'static str, &str)],
        value: f64,
    ) {
        self.update(metric, labels, MetricKind::Gauge, |current| match current {
            Value::Gauge(gauge) => *gauge = value,
            _ => unreachable!("the series was created from the metric kind"),
        });
    }

    /// Observes one latency sample in milliseconds.
    ///
    /// Non-finite and negative samples are ignored.
    pub fn observe_milliseconds(
        &self,
        metric: &'static MetricDef,
        labels: &[(&'static str, &str)],
        sample_ms: f64,
    ) {
        self.update(
            metric,
            labels,
            MetricKind::HistogramMs,
            |value| match value {
                Value::Histogram(histogram) => {
                    if !sample_ms.is_finite() || sample_ms < 0.0 {
                        return;
                    }
                    histogram.count += 1;
                    histogram.sum_ms += sample_ms;
                    histogram.min_ms = histogram.min_ms.min(sample_ms);
                    histogram.max_ms = histogram.max_ms.max(sample_ms);
                    if let Some(index) = LATENCY_BUCKETS_MS
                        .iter()
                        .position(|edge| sample_ms <= *edge)
                    {
                        histogram.buckets[index] += 1;
                    }
                }
                _ => unreachable!("the series was created from the metric kind"),
            },
        );
    }

    /// Applies one update to the series of `metric` under `labels`.
    ///
    /// Samples whose kind does not match the metric kind are ignored with a
    /// warning and never create a series; metrics must not take the service
    /// down.
    fn update(
        &self,
        metric: &'static MetricDef,
        labels: &[(&'static str, &str)],
        expected: MetricKind,
        apply: impl FnOnce(&mut Value),
    ) {
        if metric.kind != expected {
            tracing::warn!(
                metric = metric.name,
                "sample of a metric was ignored: the sample kind does not match the metric"
            );
            return;
        }
        let mut sorted: Vec<(&'static str, &str)> = labels.to_vec();
        sorted.sort_unstable_by_key(|(name, _)| *name);
        let mut series_lock = self.series.lock().expect("metrics mutex is not poisoned");
        let (key, stored_labels) = resolve_series(&series_lock, metric, &sorted);
        let series = series_lock.entry(key).or_insert_with(|| Series {
            metric,
            labels: stored_labels,
            value: match metric.kind {
                MetricKind::Counter => Value::Counter(0),
                MetricKind::Gauge => Value::Gauge(0.0),
                MetricKind::HistogramMs => Value::Histogram(Histogram {
                    count: 0,
                    sum_ms: 0.0,
                    min_ms: f64::INFINITY,
                    max_ms: f64::NEG_INFINITY,
                    buckets: vec![0; LATENCY_BUCKETS_MS.len()],
                }),
            },
        });
        apply(&mut series.value);
    }

    /// Returns every series sorted by storage key (metric name, then labels).
    pub fn snapshot(&self) -> Vec<SnapshotRow> {
        let series_lock = self.series.lock().expect("metrics mutex is not poisoned");
        series_lock
            .values()
            .map(|series| SnapshotRow {
                metric: series.metric,
                labels: series.labels.clone(),
                value: match &series.value {
                    Value::Counter(count) => SnapshotValue::Counter(*count),
                    Value::Gauge(value) => SnapshotValue::Gauge(*value),
                    Value::Histogram(histogram) => SnapshotValue::Histogram {
                        count: histogram.count,
                        sum_ms: histogram.sum_ms,
                        min_ms: histogram.min_ms,
                        max_ms: histogram.max_ms,
                        buckets: cumulative_buckets(histogram),
                    },
                },
            })
            .collect()
    }
}

/// Resolves the storage key and labels of one series, collapsing unseen series
/// into the shared overflow series once the metric reached its series cap.
fn resolve_series(
    series_lock: &BTreeMap<String, Series>,
    metric: &'static MetricDef,
    sorted: &[(&'static str, &str)],
) -> (String, Vec<(&'static str, String)>) {
    let direct_key = canonical_key(metric, sorted);
    if series_lock.contains_key(&direct_key) {
        return (direct_key, owned_labels(sorted));
    }
    let metric_series = series_lock
        .values()
        .filter(|series| series.metric == metric)
        .count();
    if metric_series >= MAX_SERIES_PER_METRIC {
        return (
            canonical_key(metric, OVERFLOW_LABELS),
            owned_labels(OVERFLOW_LABELS),
        );
    }
    (direct_key, owned_labels(sorted))
}

/// The canonical storage key of one metric under sorted labels.
fn canonical_key(metric: &'static MetricDef, labels: &[(&'static str, &str)]) -> String {
    let mut key = String::from(metric.name);
    for (name, value) in labels {
        key.push('\u{1}');
        key.push_str(name);
        key.push('\u{2}');
        key.push_str(value);
    }
    key
}

fn owned_labels(labels: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
    labels
        .iter()
        .map(|(name, value)| (*name, (*value).to_owned()))
        .collect()
}

/// Cumulative bucket counts with the `+Inf` edge appended.
fn cumulative_buckets(histogram: &Histogram) -> Vec<(f64, u64)> {
    let mut running = 0_u64;
    let mut buckets = Vec::with_capacity(histogram.buckets.len() + 1);
    for (edge, count) in LATENCY_BUCKETS_MS.iter().zip(&histogram.buckets) {
        running += *count;
        buckets.push((*edge, running));
    }
    buckets.push((f64::INFINITY, histogram.count));
    buckets
}
