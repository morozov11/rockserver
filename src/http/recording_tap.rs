//! Relay track-recording tap, bounded worker, and Home Assistant recording orchestration.
//!
//! The relay connection actor delivers clean audio chunks and metadata events to a bounded
//! `try_send` queue. A per-connection worker owns `TrackRecorder`, selects recordings per
//! active bridge capability, drives the HA bridge transport (`start_recording_verified`,
//! chunks, finish, ready, commit, discard), and writes finalized metadata rows only after a
//! confirmed commit. No audio is stored on server disk and no relay path awaits worker work.

#[path = "recording_tap/service.rs"]
mod service;
#[path = "recording_tap/telemetry.rs"]
mod telemetry;
#[path = "recording_tap/types.rs"]
mod types;
#[path = "recording_tap/worker.rs"]
mod worker;

// Sibling impl blocks for lifecycle and finalization live in their own module files.
#[path = "recording_tap/finalize.rs"]
mod finalize;
#[path = "recording_tap/lifecycle.rs"]
mod lifecycle;

pub(crate) use service::{DEFAULT_SETTINGS_POLL_INTERVAL, RecordingService};
pub(crate) use types::RecordingTap;
#[cfg(test)]
pub(crate) use types::TapEvent;

#[cfg(test)]
#[path = "recording_tap/tests.rs"]
mod tests;
#[cfg(test)]
#[path = "recording_tap/worker_tests.rs"]
mod worker_tests;
