//! Prometheus text rendering of registry snapshots (the export format of the
//! administrator metrics endpoint; no external collector is required).

use std::fmt::Write;

use super::{
    definitions::MetricKind,
    registry::{SnapshotRow, SnapshotValue},
};

/// Renders one snapshot as a Prometheus text exposition document.
///
/// Rows must be sorted by metric (the registry snapshot order) so each family
/// receives exactly one `HELP`/`TYPE` header block.
pub fn render_prometheus(rows: &[SnapshotRow]) -> String {
    let mut output = String::new();
    let mut last_metric: Option<&'static str> = None;
    for row in rows {
        if last_metric != Some(row.metric.name) {
            let _ = writeln!(output, "# HELP {} {}", row.metric.name, row.metric.help);
            let _ = writeln!(
                output,
                "# TYPE {} {}",
                row.metric.name,
                match row.metric.kind {
                    MetricKind::Counter => "counter",
                    MetricKind::Gauge => "gauge",
                    MetricKind::HistogramMs => "histogram",
                }
            );
            last_metric = Some(row.metric.name);
        }
        let labels = render_labels(&row.labels);
        match &row.value {
            SnapshotValue::Counter(count) => {
                let _ = writeln!(output, "{}{labels} {count}", row.metric.name);
            }
            SnapshotValue::Gauge(value) => {
                let _ = writeln!(output, "{}{labels} {value}", row.metric.name);
            }
            SnapshotValue::Histogram {
                count,
                sum_ms,
                buckets,
                ..
            } => {
                for (edge, cumulative) in buckets {
                    let le = if edge.is_infinite() {
                        "+Inf".to_owned()
                    } else {
                        format_number(*edge)
                    };
                    let bucket_labels = labels_with_extra(&labels, "le", &le);
                    let _ = writeln!(
                        output,
                        "{}_bucket{bucket_labels} {cumulative}",
                        row.metric.name
                    );
                }
                let _ = writeln!(output, "{}_sum{labels} {sum_ms}", row.metric.name);
                let _ = writeln!(output, "{}_count{labels} {count}", row.metric.name);
            }
        }
    }
    output
}

fn render_labels(labels: &[(&'static str, String)]) -> String {
    if labels.is_empty() {
        return String::new();
    }
    let joined = labels
        .iter()
        .map(|(name, value)| format!("{name}=\"{}\"", escape(value)))
        .collect::<Vec<_>>()
        .join(",");
    format!("{{{joined}}}")
}

fn labels_with_extra(labels: &str, name: &str, value: &str) -> String {
    if labels.is_empty() {
        return format!("{{{name}=\"{}\"}}", escape(value));
    }
    let inner = labels.trim_start_matches('{').trim_end_matches('}');
    format!("{{{inner},{name}=\"{}\"}}", escape(value))
}

fn escape(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

fn format_number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value}")
    }
}
