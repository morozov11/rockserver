//! Owner-only track recording: finalized metadata, storage contract, audio pipeline, and
//! transport-independent composition state machine.
//!
//! [`domain`] holds the finalized models and [`RecordingStore`] boundary, [`validation`] holds
//! limits and field validators, [`in_memory`] provides a deterministic persistence fake,
//! [`audio`] contains bounded MP3/AAC-ADTS/Ogg parsers and the standalone Ogg repacketizer, and
//! [`recorder`] drives the per-session composition lifecycle without touching transport or
//! storage. Audio bytes are streamed in bounded chunks and never stored by RockServer.

#[path = "recording/audio.rs"]
mod audio;
#[path = "recording/domain.rs"]
mod domain;
#[path = "recording/in_memory.rs"]
mod in_memory;
#[path = "recording/paths.rs"]
mod paths;
#[path = "recording/recorder.rs"]
mod recorder;
#[path = "recording/track.rs"]
mod track;
#[path = "recording/validation.rs"]
mod validation;

pub use audio::*;
pub use domain::*;
pub use in_memory::*;
pub use paths::*;
pub use recorder::*;
pub use validation::*;

#[cfg(test)]
#[path = "recording/fixtures.rs"]
mod fixtures;
#[cfg(test)]
#[path = "recording/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "recording/ogg_recorder_edge_tests.rs"]
mod ogg_recorder_edge_tests;
#[cfg(test)]
#[path = "recording/ogg_recorder_tests.rs"]
mod ogg_recorder_tests;
#[cfg(test)]
#[path = "recording/paths_tests.rs"]
mod paths_tests;
#[cfg(test)]
#[path = "recording/read_tests.rs"]
mod read_tests;
#[cfg(test)]
#[path = "recording/recorder_stream_tests.rs"]
mod recorder_stream_tests;
#[cfg(test)]
#[path = "recording/recorder_tests.rs"]
mod recorder_tests;
