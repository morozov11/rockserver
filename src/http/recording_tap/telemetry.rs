//! Bounded metrics emission for relay track-recording orchestration.
//!
//! Only bounded enum-like labels and protocol-validated error tokens are recorded; titles,
//! paths, owners, stations, URLs, payloads, and digests never become metric labels.

use crate::metrics::{
    RECORDING_BYTES, RECORDING_DISCARDED, RECORDING_ERRORS, RECORDING_FINALIZED, RECORDING_STARTED,
    Registry,
};

use super::super::RecordingBridgeError;

/// Counts one recording start on an active bridge for the bounded storage mode label.
pub(super) fn started(metrics: &Registry, storage_mode: &'static str) {
    metrics.record_counter(&RECORDING_STARTED, &[("storage_mode", storage_mode)], 1);
}

/// Counts one finalized recording row for the bounded storage mode label.
pub(super) fn finalized(metrics: &Registry, storage_mode: &'static str) {
    metrics.record_counter(&RECORDING_FINALIZED, &[("storage_mode", storage_mode)], 1);
}

/// Counts one discarded recording or session-level recording skip by bounded reason.
pub(super) fn discarded(metrics: &Registry, reason: &str) {
    metrics.record_counter(&RECORDING_DISCARDED, &[("reason", reason)], 1);
}

/// Adds accepted chunk bytes for one storage mode.
pub(super) fn bytes_forwarded(metrics: &Registry, storage_mode: &'static str, bytes: u64) {
    metrics.record_counter(&RECORDING_BYTES, &[("storage_mode", storage_mode)], bytes);
}

/// Counts one bridge transport failure, keeping `RemoteError` code as a bounded token label.
pub(super) fn bridge_error(metrics: &Registry, stage: &'static str, error: &RecordingBridgeError) {
    let reason = error.reason();
    let remote_code = error.remote_code().unwrap_or("none");
    metrics.record_counter(
        &RECORDING_ERRORS,
        &[
            ("stage", stage),
            ("reason", reason),
            ("remote_code", remote_code),
        ],
        1,
    );
    match error {
        RecordingBridgeError::RemoteError { code } => {
            tracing::warn!(
                stage,
                reason,
                remote_code = code.as_str(),
                "track recording bridge reported a bounded error"
            );
        }
        _ => {
            tracing::warn!(stage, reason, "track recording bridge operation failed");
        }
    }
}

/// Counts one settings-read failure using only bounded stage/reason tokens.
pub(super) fn settings_error(metrics: &Registry, reason: &'static str) {
    metrics.record_counter(
        &RECORDING_ERRORS,
        &[
            ("stage", "settings"),
            ("reason", reason),
            ("remote_code", "none"),
        ],
        1,
    );
    tracing::warn!(
        stage = "settings",
        reason,
        "track recording settings read failed"
    );
}

/// Counts one metadata store failure using only bounded stage/reason tokens.
pub(super) fn store_error(metrics: &Registry, reason: &'static str) {
    metrics.record_counter(
        &RECORDING_ERRORS,
        &[
            ("stage", "store"),
            ("reason", reason),
            ("remote_code", "none"),
        ],
        1,
    );
    tracing::warn!(
        stage = "store",
        reason,
        "track recording metadata persistence failed"
    );
}

/// Logs one finalized recording without identifiers, titles, paths, or digests.
pub(super) fn log_finalized(storage_mode: &'static str) {
    tracing::debug!(storage_mode, "track recording finalized");
}
