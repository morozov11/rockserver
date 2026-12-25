//! Process-local metrics registry of service calls, fallbacks, search stages,
//! recognition sources, and admission control.
//!
//! Bounded by design: metric names and label keys are compile-time constants,
//! label values are either bounded enums or client-validated identifiers, and
//! every metric caps its distinct series count
//! ([`crate::metrics::registry::MAX_SERIES_PER_METRIC`]) so adversarial label
//! diversity cannot grow the registry without bound. See `docs/tasks.md` (E10).

mod definitions;
mod prometheus;
mod registry;

#[cfg(test)]
mod tests;

pub use definitions::{
    EMBEDDING_FALLBACKS, EMBEDDING_TABLE_ACTIVE_STATIONS, EMBEDDING_TABLE_COVERED_STATIONS,
    LISTENING_EVENTS, LISTENING_EVENTS_DROPPED, LISTENING_RECORD_ERRORS, MetricDef, MetricKind,
    PARSER_FALLBACKS, RATE_LIMITED_REQUESTS, RECOGNITION_SOURCES, RECORDING_BYTES,
    RECORDING_DISCARDED, RECORDING_ERRORS, RECORDING_FINALIZED, RECORDING_STARTED, SEARCH_OUTCOMES,
    SEARCH_STAGE_LATENCY, SEARCH_TOTAL_LATENCY, SERVICE_BREAKER_REJECTED, SERVICE_CALLS,
    SERVICE_FAILURES, SERVICE_LATENCY, VOICE_COMMIT_TO_RESULT, VOICE_SEARCH_TIMEOUTS,
    language_label,
};
pub use prometheus::render_prometheus;
pub use registry::{Registry, SnapshotRow, SnapshotValue};
