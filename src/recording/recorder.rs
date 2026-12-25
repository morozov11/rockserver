//! Transport-independent track-recording state machine and output event contract.
//!
//! [`TrackRecorder`] consumes ICY-stripped audio bytes plus `StreamTitle`/expiry/finish events
//! and emits ordered [`RecordingEvent`] values. It never blocks, writes to disk, logs titles or
//! paths, or retains more than bounded per-frame/page/header buffers.

use std::collections::VecDeque;

use time::OffsetDateTime;

use super::audio::{AdtsFrameParser, Mp3FrameParser, OggDemuxer};

#[path = "recorder/pipeline.rs"]
mod pipeline;
#[path = "recorder/session.rs"]
mod session;
#[path = "recorder/types.rs"]
mod types;

pub(super) use types::audio_error_reason;
pub use types::{
    DiscardReason, RecorderConfig, RecordingEvent, RecordingFinish, RecordingIdGenerator,
    RecordingStart, UuidRecordingIdGenerator,
};

/// Maximum payload bytes in one emitted [`RecordingEvent::Chunk`].
pub const MAX_CHUNK_BYTES: usize = 16 * 1024;
/// Maximum queued composition slots (rapid title churn before a frame completes).
pub const MAX_PENDING_TRACKS: usize = 16;
/// Maximum title events retained while format detection is still pending.
pub const MAX_PENDING_TITLES: usize = 32;

pub(super) struct PendingTitle {
    pub(super) offset: u64,
    pub(super) at: OffsetDateTime,
    pub(super) title: Option<String>,
}

pub(super) enum Phase {
    Detecting {
        buffer: Vec<u8>,
        titles: VecDeque<PendingTitle>,
    },
    Streaming,
    Stopped,
}

pub(super) enum StreamState {
    Mp3(Mp3FrameParser),
    Aac(AdtsFrameParser),
    Ogg(OggDemuxer),
}

impl StreamState {
    pub(super) fn frontier(&self) -> u64 {
        match self {
            Self::Mp3(parser) => parser.frontier(),
            Self::Aac(parser) => parser.frontier(),
            Self::Ogg(demuxer) => demuxer.frontier(),
        }
    }
}

/// Transport-independent recorder state machine for one relay session.
pub struct TrackRecorder {
    pub(super) config: RecorderConfig,
    pub(super) phase: Phase,
    pub(super) stream: Option<StreamState>,
    pub(super) detected_format: Option<super::audio::DetectedFormat>,
    pub(super) fed_offset: u64,
    pub(super) current_title: Option<String>,
    pub(super) tracks: VecDeque<super::track::TrackSlot>,
}

impl TrackRecorder {
    /// Creates an idle recorder waiting for clean audio and title events.
    pub fn new(config: RecorderConfig) -> Self {
        Self {
            config,
            phase: Phase::Detecting {
                buffer: Vec::new(),
                titles: VecDeque::new(),
            },
            stream: None,
            detected_format: None,
            fed_offset: 0,
            current_title: None,
            tracks: VecDeque::new(),
        }
    }

    /// Returns the total clean-audio bytes accepted so far.
    pub fn stream_offset(&self) -> u64 {
        self.fed_offset
    }

    /// Returns the detected source format once the stream sniffer resolved, or `None` while
    /// detection is still pending or the stream has not received enough audio yet.
    ///
    /// This lets event-layer orchestration treat a known MP3/AAC stream as passthrough before
    /// the first `Start` event is emitted (for example for a baseline title without a track).
    pub fn detected_format(&self) -> Option<super::audio::DetectedFormat> {
        self.detected_format
    }

    /// Returns whether the recorder has permanently stopped for this session.
    pub fn is_stopped(&self) -> bool {
        matches!(self.phase, Phase::Stopped)
    }
}
