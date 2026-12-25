//! Container and codec parsers for the track-recording audio pipeline.
//!
//! All parsers consume already ICY-stripped clean audio bytes; none of them decode audio or
//! write to disk. Every operation is bounded and tolerant of arbitrary/truncated input: format
//! problems are returned as [`AudioError`] values instead of panics.

use std::fmt;

#[path = "audio/adts.rs"]
mod adts;
#[path = "audio/mp3.rs"]
mod mp3;
#[path = "audio/ogg.rs"]
mod ogg;
#[path = "audio/sniff.rs"]
mod sniff;

pub use adts::*;
pub use mp3::*;
pub use ogg::*;
pub use sniff::*;

#[cfg(test)]
#[path = "audio/ogg_tests.rs"]
mod ogg_tests;
#[cfg(test)]
#[path = "audio/ogg_validation_tests.rs"]
mod ogg_validation_tests;
#[cfg(test)]
#[path = "audio/tests.rs"]
mod tests;
#[cfg(test)]
#[path = "audio/writer_tests.rs"]
mod writer_tests;

/// Structural audio error mapped by the recorder to a bounded discard reason.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AudioError {
    /// The byte stream is malformed, truncated at a required boundary, or violates continuity.
    InvalidStream,
    /// The container or codec is not supported by the recording pipeline.
    UnsupportedFormat,
    /// Ogg headers were not available at the start of the session.
    OggHeadersMissing,
    /// An Opus packet uses a frame-count code (`2` or `3`) that is explicitly unsupported.
    UnsupportedOpusPacket,
    /// A bounded parser or repacketizer buffer limit was exceeded.
    BufferOverflow,
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidStream => "invalid audio stream",
            Self::UnsupportedFormat => "unsupported audio format",
            Self::OggHeadersMissing => "ogg headers missing",
            Self::UnsupportedOpusPacket => "unsupported opus packet",
            Self::BufferOverflow => "audio parser buffer overflow",
        })
    }
}

impl std::error::Error for AudioError {}
