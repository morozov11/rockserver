//! Server-side listening history: relay sessions, ICY title intervals, recording, and maintenance.
//!
//! The domain models and storage trait live in [`domain`]; [`recorder`] owns the bounded
//! non-blocking queue and single ordered writer, [`in_memory`] provides a deterministic fake,
//! and [`maintenance`] closes stuck sessions. No automatic history retention/purge is applied.

#[path = "listening/domain.rs"]
mod domain;
#[path = "listening/in_memory.rs"]
mod in_memory;
#[path = "listening/maintenance.rs"]
mod maintenance;
#[path = "listening/recorder.rs"]
mod recorder;

pub use domain::*;
pub use in_memory::*;
pub use maintenance::*;
pub use recorder::*;

#[cfg(test)]
#[path = "listening/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "listening/read_tests.rs"]
mod read_tests;
