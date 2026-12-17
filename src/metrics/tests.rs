//! Unit tests of the metrics registry and its export rendering.

use super::{
    definitions::{
        EMBEDDING_FALLBACKS, MetricKind, RATE_LIMITED_REQUESTS, SERVICE_CALLS, SERVICE_LATENCY,
    },
    registry::{MAX_SERIES_PER_METRIC, Registry, SnapshotValue},
    render_prometheus,
};

#[test]
fn counters_accumulate_per_series() {
    let registry = Registry::new();
    registry.record_counter(
        &SERVICE_CALLS,
        &[("service", "llm"), ("operation", "parse_intent")],
        1,
    );
    registry.record_counter(
        &SERVICE_CALLS,
        &[("service", "llm"), ("operation", "parse_intent")],
        1,
    );
    registry.record_counter(
        &SERVICE_CALLS,
        &[("service", "stt"), ("operation", "recognize")],
        1,
    );

    let rows = registry.snapshot();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].value, SnapshotValue::Counter(2));
    assert_eq!(rows[1].value, SnapshotValue::Counter(1));
}

#[test]
fn label_order_does_not_split_series() {
    let registry = Registry::new();
    registry.record_counter(
        &RATE_LIMITED_REQUESTS,
        &[("endpoint", "search"), ("scope", "client")],
        1,
    );
    registry.record_counter(
        &RATE_LIMITED_REQUESTS,
        &[("scope", "client"), ("endpoint", "search")],
        1,
    );

    let rows = registry.snapshot();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].value, SnapshotValue::Counter(2));
}

#[test]
fn histograms_accumulate_samples_and_buckets() {
    let registry = Registry::new();
    let labels: &[(&'static str, &str)] = &[("service", "embedder"), ("operation", "embed_query")];
    for sample in [3.0_f64, 7.5, 6000.0] {
        registry.observe_milliseconds(&SERVICE_LATENCY, labels, sample);
    }

    let rows = registry.snapshot();
    assert_eq!(rows.len(), 1);
    let SnapshotValue::Histogram {
        count,
        sum_ms,
        min_ms,
        max_ms,
        buckets,
    } = &rows[0].value
    else {
        panic!("expected a histogram series");
    };
    assert_eq!(*count, 3);
    assert!((sum_ms - 6010.5).abs() < 1e-9);
    assert_eq!(*min_ms, 3.0);
    assert_eq!(*max_ms, 6000.0);
    assert_eq!(buckets.len(), 13);
    assert_eq!(buckets[1], (5.0, 1)); // 3.0 ≤ 5.0
    assert_eq!(buckets[2], (10.0, 2)); // 7.5 ≤ 10.0
    assert_eq!(buckets[11], (10000.0, 3)); // 6000.0 ≤ 10000.0
    assert_eq!(buckets[12], (f64::INFINITY, 3)); // +Inf carries the total count
}

#[test]
fn non_finite_histogram_samples_are_ignored() {
    let registry = Registry::new();
    registry.observe_milliseconds(&SERVICE_LATENCY, &[], f64::NAN);
    registry.observe_milliseconds(&SERVICE_LATENCY, &[], -1.0);
    registry.observe_milliseconds(&SERVICE_LATENCY, &[], 5.0);

    let rows = registry.snapshot();
    let SnapshotValue::Histogram { count, .. } = &rows[0].value else {
        panic!("expected a histogram series");
    };
    assert_eq!(*count, 1);
}

#[test]
fn kind_mismatched_samples_are_ignored() {
    let registry = Registry::new();
    registry.record_counter(&EMBEDDING_FALLBACKS, &[], 1);
    registry.set_gauge(&EMBEDDING_FALLBACKS, &[], 3.0); // counter metric: ignored
    registry.record_counter(&SERVICE_LATENCY, &[], 1); // histogram metric: ignored

    let rows = registry.snapshot();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].value, SnapshotValue::Counter(1));
}

#[test]
fn series_beyond_the_cap_collapse_into_the_overflow_series() {
    let registry = Registry::new();
    for series in 0..MAX_SERIES_PER_METRIC {
        registry.record_counter(
            &SERVICE_CALLS,
            &[
                ("service", "llm"),
                ("operation", "op"),
                ("n", &series.to_string()),
            ],
            1,
        );
    }
    // The cap is reached: further distinct series fold into one overflow series.
    registry.record_counter(
        &SERVICE_CALLS,
        &[("service", "llm"), ("operation", "op"), ("n", "extra-1")],
        1,
    );
    registry.record_counter(
        &SERVICE_CALLS,
        &[("service", "llm"), ("operation", "op"), ("n", "extra-2")],
        1,
    );

    let rows = registry.snapshot();
    assert_eq!(rows.len(), MAX_SERIES_PER_METRIC + 1);
    let overflow = rows
        .iter()
        .find(|row| {
            row.labels
                .iter()
                .any(|(name, value)| *name == "series" && value == "overflow")
        })
        .expect("the overflow series must exist");
    assert_eq!(overflow.value, SnapshotValue::Counter(2));
    // An existing series under the cap still records directly.
    registry.record_counter(
        &SERVICE_CALLS,
        &[("service", "llm"), ("operation", "op"), ("n", "0")],
        1,
    );
    let rows = registry.snapshot();
    let direct = rows
        .iter()
        .find(|row| row.labels.iter().any(|(_, value)| value == "0"))
        .expect("series 0 remains addressable");
    assert_eq!(direct.value, SnapshotValue::Counter(2));
}

#[test]
fn prometheus_rendering_matches_the_text_format() {
    let registry = Registry::new();
    registry.record_counter(
        &SERVICE_CALLS,
        &[("service", "llm"), ("operation", "parse_intent")],
        3,
    );
    registry.observe_milliseconds(
        &SERVICE_LATENCY,
        &[("service", "llm"), ("operation", "parse_intent")],
        7.0,
    );

    let text = render_prometheus(&registry.snapshot());
    assert!(
        text.contains("# TYPE service_calls_total counter"),
        "{text}"
    );
    assert!(
        text.contains("service_calls_total{operation=\"parse_intent\",service=\"llm\"} 3"),
        "{text}"
    );
    assert!(
        text.contains(
            "service_call_latency_ms_bucket{operation=\"parse_intent\",service=\"llm\",le=\"10\"} 1"
        ),
        "{text}"
    );
    assert!(
        text.contains("service_call_latency_ms_bucket{operation=\"parse_intent\",service=\"llm\",le=\"+Inf\"} 1"),
        "{text}"
    );
    assert!(
        text.contains(
            "service_call_latency_ms_count{operation=\"parse_intent\",service=\"llm\"} 1"
        ),
        "{text}"
    );
}

#[test]
fn label_values_are_escaped_in_the_export() {
    let registry = Registry::new();
    registry.record_counter(
        &SERVICE_CALLS,
        &[("service", "a\"b"), ("operation", "c\\d")],
        1,
    );
    let text = render_prometheus(&registry.snapshot());
    assert!(text.contains("service=\"a\\\"b\""), "{text}");
    assert!(text.contains("operation=\"c\\\\d\""), "{text}");
}

#[test]
fn language_label_accepts_valid_subtags_and_collapses_the_rest() {
    use super::definitions::language_label;
    assert_eq!(language_label("en-US"), "en");
    assert_eq!(language_label("ru_RU"), "ru");
    assert_eq!(language_label("EN"), "en");
    assert_eq!(language_label("fr"), "fr");
    assert_eq!(language_label("4-19"), "other");
    assert_eq!(language_label(""), "other");
}

#[test]
fn all_definitions_carry_a_kind_and_a_help_line() {
    for metric in [
        super::definitions::SERVICE_CALLS,
        super::definitions::SERVICE_FAILURES,
        super::definitions::SERVICE_BREAKER_REJECTED,
        super::definitions::SERVICE_LATENCY,
        super::definitions::PARSER_FALLBACKS,
        super::definitions::EMBEDDING_FALLBACKS,
        super::definitions::SEARCH_OUTCOMES,
        super::definitions::SEARCH_STAGE_LATENCY,
        super::definitions::SEARCH_TOTAL_LATENCY,
        super::definitions::VOICE_COMMIT_TO_RESULT,
        super::definitions::VOICE_SEARCH_TIMEOUTS,
        super::definitions::RECOGNITION_SOURCES,
        super::definitions::RATE_LIMITED_REQUESTS,
        super::definitions::EMBEDDING_TABLE_ACTIVE_STATIONS,
        super::definitions::EMBEDDING_TABLE_COVERED_STATIONS,
    ] {
        assert!(!metric.name.is_empty(), "metric names must be non-empty");
        assert!(!metric.help.is_empty(), "metric help must be non-empty");
        if metric.kind == MetricKind::Counter {
            assert!(
                metric.name.ends_with("_total"),
                "counter {} must use the _total suffix",
                metric.name
            );
        }
        if metric.kind == MetricKind::HistogramMs {
            assert!(
                metric.name.ends_with("_ms"),
                "histogram {} must use the _ms suffix",
                metric.name
            );
        }
    }
}
