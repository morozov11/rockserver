//! Metric definitions: shared, named series families with fixed label keys.
//!
//! Label values recorded by call sites are either bounded enum-like strings
//! (`ok`, `refused`, `stt_service`, …) or client-validated identifiers; the
//! registry's series cap bounds the total memory in any case.

/// Fixed upper bounds of every latency histogram, in milliseconds.
///
/// Covers the whole service range: sub-millisecond local calls through the
/// five-second voice budget and beyond.
pub const LATENCY_BUCKETS_MS: &[f64] = &[
    1.0, 5.0, 10.0, 25.0, 50.0, 100.0, 250.0, 500.0, 1000.0, 2500.0, 5000.0, 10000.0,
];

/// Kind of samples one metric accepts; a mismatched sample is ignored with a
/// warning (never a panic: metrics must not take the service down).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MetricKind {
    /// Monotonic event count.
    Counter,
    /// Last-value observation.
    Gauge,
    /// Latency in milliseconds over fixed buckets.
    HistogramMs,
}

/// One named metric family with its documentation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MetricDef {
    /// Exported series name (Prometheus naming: counters end with `_total`).
    pub name: &'static str,
    /// One-line explanation rendered into the export.
    pub help: &'static str,
    /// Sample kind the series accepts.
    pub kind: MetricKind,
}

/// Successful calls to one neural service operation.
///
/// Labels: `service` (`llm`|`stt`|`embedder`), `operation`
/// (for example `parse_intent`, `recognize`, `finalize`, `embed_query`).
pub const SERVICE_CALLS: MetricDef = MetricDef {
    name: "service_calls_total",
    help: "Successful calls of one neural-service operation",
    kind: MetricKind::Counter,
};

/// Failed calls of one neural service operation.
///
/// Labels: `service`, `operation`, `reason` (contract reason when the service
/// reports one, otherwise a failure class or gRPC code such as
/// `transient`|`refused`).
pub const SERVICE_FAILURES: MetricDef = MetricDef {
    name: "service_failures_total",
    help: "Failed calls of one neural-service operation by failure reason",
    kind: MetricKind::Counter,
};

/// Calls rejected by an open circuit breaker before dialing the service.
///
/// Labels: `service`, `operation`.
pub const SERVICE_BREAKER_REJECTED: MetricDef = MetricDef {
    name: "service_breaker_rejected_total",
    help: "Calls rejected by an open service circuit breaker",
    kind: MetricKind::Counter,
};

/// Latency of one neural-service operation in milliseconds.
///
/// Labels: `service`, `operation`.
pub const SERVICE_LATENCY: MetricDef = MetricDef {
    name: "service_call_latency_ms",
    help: "Latency of one neural-service operation in milliseconds",
    kind: MetricKind::HistogramMs,
};

/// Search requests that degraded to the deterministic parser.
///
/// Labels: `language`, `reason` (`error`|`empty_intent`|`missing_terms`).
pub const PARSER_FALLBACKS: MetricDef = MetricDef {
    name: "parser_fallbacks_total",
    help: "Search requests degraded to the deterministic parser by reason",
    kind: MetricKind::Counter,
};

/// Search requests whose query-embedding call failed and ran without vectors.
pub const EMBEDDING_FALLBACKS: MetricDef = MetricDef {
    name: "embedding_fallbacks_total",
    help: "Search requests that lost the query vector by embedder failure",
    kind: MetricKind::Counter,
};

/// Terminal outcome of interpreted search requests.
///
/// Labels: `language`, `outcome` (`ok`|`repository_error`).
pub const SEARCH_OUTCOMES: MetricDef = MetricDef {
    name: "search_outcomes_total",
    help: "Terminal outcomes of interpreted search requests",
    kind: MetricKind::Counter,
};

/// Latency of one search stage in milliseconds.
///
/// Labels: `language`, `stage` (`parse`|`embed`|`repository`).
pub const SEARCH_STAGE_LATENCY: MetricDef = MetricDef {
    name: "search_stage_latency_ms",
    help: "Latency of one search stage in milliseconds",
    kind: MetricKind::HistogramMs,
};

/// Total latency of interpreted search requests in milliseconds.
///
/// Labels: `language`, `mode` (`vector`|`metadata` — whether the query vector
/// participated).
pub const SEARCH_TOTAL_LATENCY: MetricDef = MetricDef {
    name: "search_total_latency_ms",
    help: "Total latency of interpreted search requests in milliseconds",
    kind: MetricKind::HistogramMs,
};

/// Latency from the voice `commit` frame to the terminal event.
///
/// Labels: `language` (resolved communication language of the session).
pub const VOICE_COMMIT_TO_RESULT: MetricDef = MetricDef {
    name: "voice_commit_to_result_ms",
    help: "Latency from the voice commit frame to the terminal result event",
    kind: MetricKind::HistogramMs,
};

/// Search attempts that exceeded their transport deadline.
///
/// Labels: `endpoint` (`search`|`voice_stream`|`voice_command`|`voice_device`).
pub const VOICE_SEARCH_TIMEOUTS: MetricDef = MetricDef {
    name: "voice_search_timeouts_total",
    help: "Search attempts that exceeded their transport deadline",
    kind: MetricKind::Counter,
};

/// Recognition results by their claimed source.
///
/// Labels: `origin` (`stt_service`|`client_claimed`), `provider`,
/// `model`, `fallback` (`true`|`false`). Client-claimed sources cannot be
/// proven and stay labeled as claimed.
pub const RECOGNITION_SOURCES: MetricDef = MetricDef {
    name: "recognition_sources_total",
    help: "Recognition results by source; client claims are labeled as claims",
    kind: MetricKind::Counter,
};

/// Requests rejected by per-client admission control.
///
/// Labels: `endpoint`, `scope` (rate-limit client scope).
pub const RATE_LIMITED_REQUESTS: MetricDef = MetricDef {
    name: "rate_limited_requests_total",
    help: "Requests rejected by per-client admission control",
    kind: MetricKind::Counter,
};

/// Active stations of the catalog observed at the last embedding lifecycle fill.
///
/// Labels: `version` (embedding table version).
pub const EMBEDDING_TABLE_ACTIVE_STATIONS: MetricDef = MetricDef {
    name: "embedding_table_active_stations",
    help: "Active catalog stations observed at the last embedding lifecycle fill",
    kind: MetricKind::Gauge,
};

/// Stations covered by fresh vectors at the last embedding lifecycle fill.
///
/// Labels: `version` (embedding table version).
pub const EMBEDDING_TABLE_COVERED_STATIONS: MetricDef = MetricDef {
    name: "embedding_table_covered_stations",
    help: "Stations covered by fresh vectors at the last embedding lifecycle fill",
    kind: MetricKind::Gauge,
};

/// Lowercased 2–3-letter language subtag of a validated locale, or `other`.
///
/// Locale strings arrive already validated (`is_valid_locale` bounds the
/// language subtag to 2–3 ASCII letters); anything else collapses to `other`.
pub fn language_label(locale: &str) -> String {
    let Some(first) = locale.split(['-', '_']).next() else {
        return "other".to_owned();
    };
    if (2..=3).contains(&first.len()) && first.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        first.to_ascii_lowercase()
    } else {
        "other".to_owned()
    }
}

/// Listening-history events queued by the relay recorder, by event kind and result.
///
/// Labels: `event` (`session_started`|`session_activity`|`title_observed`|
/// `title_expired`|`session_ended`), `result` (`applied`|`ignored`|`error`|`dropped`).
pub const LISTENING_EVENTS: MetricDef = MetricDef {
    name: "listening_events_total",
    help: "Listening-history recorder events by kind and outcome",
    kind: MetricKind::Counter,
};

/// Listening-history events dropped because the bounded recorder queue was full.
///
/// Labels: `event` (bounded listening event kind).
pub const LISTENING_EVENTS_DROPPED: MetricDef = MetricDef {
    name: "listening_events_dropped_total",
    help: "Listening-history events dropped by a full bounded recorder queue",
    kind: MetricKind::Counter,
};

/// Listening-history persistence failures, including validation and database errors.
///
/// Labels: `event` (bounded listening event kind).
pub const LISTENING_RECORD_ERRORS: MetricDef = MetricDef {
    name: "listening_record_errors_total",
    help: "Listening-history events that failed validation or persistence",
    kind: MetricKind::Counter,
};

/// Track recordings started on the owner's active Home Assistant bridge.
///
/// Labels: `storage_mode` (`passthrough`|`ogg_transcode`).
pub const RECORDING_STARTED: MetricDef = MetricDef {
    name: "recording_started_total",
    help: "Track recordings started on an active Home Assistant bridge by storage mode",
    kind: MetricKind::Counter,
};

/// Track recordings finalized (committed and persisted as metadata) by storage mode.
///
/// Labels: `storage_mode` (`passthrough`|`ogg_transcode`).
pub const RECORDING_FINALIZED: MetricDef = MetricDef {
    name: "recording_finalized_total",
    help: "Track recordings committed to Home Assistant and persisted as metadata",
    kind: MetricKind::Counter,
};

/// Track recordings or session-level recording skips discarded, by bounded reason.
///
/// Labels: `reason` (bounded discard or transport reason token, never raw titles/paths).
pub const RECORDING_DISCARDED: MetricDef = MetricDef {
    name: "recording_discarded_total",
    help: "Track recordings or skips discarded by bounded reason",
    kind: MetricKind::Counter,
};

/// Audio bytes accepted for forwarding to Home Assistant track recordings.
///
/// Labels: `storage_mode` (`passthrough`|`ogg_transcode`).
pub const RECORDING_BYTES: MetricDef = MetricDef {
    name: "recording_bytes_total",
    help: "Audio bytes forwarded to Home Assistant bridge track recordings",
    kind: MetricKind::Counter,
};

/// Track-recording orchestration, bridge transport, and metadata persistence failures.
///
/// Labels: `stage` (`start`|`chunk`|`finish`|`ready`|`commit`|`store`|`settings`),
/// `reason` (bounded failure reason token), and `remote_code` (bounded bridge error code
/// token, or `none` when not applicable).
pub const RECORDING_ERRORS: MetricDef = MetricDef {
    name: "recording_errors_total",
    help: "Track-recording orchestration, bridge transport, and persistence failures",
    kind: MetricKind::Counter,
};
