//! Bounded MPEG audio frame header parser and streaming frame cutter.

use super::AudioError;

/// Upper bound for one MPEG audio frame, including padding and MPEG2/2.5 tables.
pub const MAX_MP3_FRAME_LEN: usize = 2048;
/// Upper bound for the parser's incomplete-frame buffer.
pub const MAX_MP3_PENDING_BYTES: usize = 64 * 1024;

const BITRATES_MPEG1_L1: [u32; 16] = [
    0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448, 0,
];
const BITRATES_MPEG1_L2: [u32; 16] = [
    0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 0,
];
const BITRATES_MPEG1_L3: [u32; 16] = [
    0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0,
];
const BITRATES_MPEG2_L1: [u32; 16] = [
    0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256, 0,
];
const BITRATES_MPEG2_L23: [u32; 16] = [
    0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 0,
];

/// MPEG audio version encoded in a frame header.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mp3Version {
    /// MPEG-1 (32/44.1/48 kHz).
    Mpeg1,
    /// MPEG-2 (16/22.05/24 kHz, half-rate Layer III).
    Mpeg2,
    /// MPEG-2.5 (8/11.025/12 kHz).
    Mpeg25,
}

impl Mp3Version {
    /// Returns the base sample rate for the 2-bit sample-rate index.
    fn sample_rate(self, index: usize) -> u32 {
        match self {
            Self::Mpeg1 => [44_100, 48_000, 32_000][index],
            Self::Mpeg2 => [22_050, 24_000, 16_000][index],
            Self::Mpeg25 => [11_025, 12_000, 8_000][index],
        }
    }
}

/// MPEG audio layer encoded in a frame header.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mp3Layer {
    /// Layer I (384 samples per frame).
    Layer1,
    /// Layer II (1152 samples per frame).
    Layer2,
    /// Layer III (1152 samples for MPEG-1, 576 for MPEG-2/2.5).
    Layer3,
}

/// Parsed MPEG audio frame header with derived frame geometry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Mp3FrameHeader {
    /// MPEG version.
    pub version: Mp3Version,
    /// MPEG layer.
    pub layer: Mp3Layer,
    /// Frame bitrate in bits per second.
    pub bitrate_bps: u32,
    /// Sampling frequency in Hz.
    pub sample_rate: u32,
    /// Number of PCM samples represented by the frame.
    pub samples_per_frame: u16,
    /// Complete frame length in bytes including header and padding.
    pub frame_len: usize,
}

impl Mp3FrameHeader {
    /// Parses and validates a four-byte MPEG audio frame header at the start of `data`.
    pub fn parse(data: &[u8]) -> Option<Self> {
        if data.len() < 4 || data[0] != 0xFF || (data[1] & 0xE0) != 0xE0 {
            return None;
        }
        let version_bits = (data[1] >> 3) & 0x03;
        let version = match version_bits {
            3 => Mp3Version::Mpeg1,
            2 => Mp3Version::Mpeg2,
            0 => Mp3Version::Mpeg25,
            _ => return None,
        };
        let layer = match (data[1] >> 1) & 0x03 {
            3 => Mp3Layer::Layer1,
            2 => Mp3Layer::Layer2,
            1 => Mp3Layer::Layer3,
            _ => return None,
        };
        let bitrate_index = ((data[2] >> 4) & 0x0F) as usize;
        let sample_rate_index = ((data[2] >> 2) & 0x03) as usize;
        if bitrate_index == 0 || bitrate_index == 15 || sample_rate_index == 3 {
            return None;
        }
        let bitrate_kbps = match (version, layer) {
            (Mp3Version::Mpeg1, Mp3Layer::Layer1) => BITRATES_MPEG1_L1[bitrate_index],
            (Mp3Version::Mpeg1, Mp3Layer::Layer2) => BITRATES_MPEG1_L2[bitrate_index],
            (Mp3Version::Mpeg1, Mp3Layer::Layer3) => BITRATES_MPEG1_L3[bitrate_index],
            (_, Mp3Layer::Layer1) => BITRATES_MPEG2_L1[bitrate_index],
            (_, _) => BITRATES_MPEG2_L23[bitrate_index],
        };
        let bitrate_bps = bitrate_kbps.checked_mul(1000)?;
        let sample_rate = version.sample_rate(sample_rate_index);
        let padding = ((data[2] >> 1) & 1) as usize;
        let frame_len = match layer {
            Mp3Layer::Layer1 => {
                ((12 * bitrate_bps / sample_rate) as usize + padding).checked_mul(4)?
            }
            Mp3Layer::Layer2 => (144 * bitrate_bps / sample_rate) as usize + padding,
            Mp3Layer::Layer3 if version == Mp3Version::Mpeg1 => {
                (144 * bitrate_bps / sample_rate) as usize + padding
            }
            Mp3Layer::Layer3 => (72 * bitrate_bps / sample_rate) as usize + padding,
        };
        if !(4..=MAX_MP3_FRAME_LEN).contains(&frame_len) {
            return None;
        }
        let samples_per_frame = match (layer, version) {
            (Mp3Layer::Layer1, _) => 384,
            (Mp3Layer::Layer2, _) => 1152,
            (Mp3Layer::Layer3, Mp3Version::Mpeg1) => 1152,
            (Mp3Layer::Layer3, _) => 576,
        };
        Some(Self {
            version,
            layer,
            bitrate_bps,
            sample_rate,
            samples_per_frame,
            frame_len,
        })
    }

    /// Returns whether two headers can be consecutive frames of one stream.
    pub fn compatible_with(self, other: Self) -> bool {
        self.version == other.version
            && self.layer == other.layer
            && self.sample_rate == other.sample_rate
    }
}

/// One complete MPEG frame cut from a stream.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Mp3Frame {
    /// Absolute byte offset of the frame start in the clean audio stream.
    pub start_offset: u64,
    /// Absolute byte offset immediately after the frame.
    pub end_offset: u64,
    /// Parsed header of the frame.
    pub header: Mp3FrameHeader,
}

/// Incremental strict MPEG frame cutter after codec synchronization.
///
/// Once created at a synchronized frame boundary, every subsequent frame must parse cleanly
/// and fit within the bounded pending buffer; otherwise [`AudioError::InvalidStream`] or
/// [`AudioError::BufferOverflow`] is returned.
pub struct Mp3FrameParser {
    pending: Vec<u8>,
    base_offset: u64,
    expected: Option<(Mp3Version, Mp3Layer, u32)>,
}

impl Mp3FrameParser {
    /// Creates a strict parser whose first frame starts at `start_offset`.
    pub fn new(start_offset: u64) -> Self {
        Self {
            pending: Vec::new(),
            base_offset: start_offset,
            expected: None,
        }
    }

    /// Appends bytes to the bounded pending buffer.
    pub fn push(&mut self, bytes: &[u8]) -> Result<(), AudioError> {
        if bytes.is_empty() {
            return Ok(());
        }
        if self.pending.len().saturating_add(bytes.len()) > MAX_MP3_PENDING_BYTES {
            return Err(AudioError::BufferOverflow);
        }
        self.pending.extend_from_slice(bytes);
        Ok(())
    }

    /// Returns the absolute offset of the next frame start (including an incomplete frame).
    pub fn frontier(&self) -> u64 {
        self.base_offset
    }

    /// Cuts one complete frame into `frame_out`, if enough bytes are available.
    pub fn take_frame(&mut self, frame_out: &mut Vec<u8>) -> Result<Option<Mp3Frame>, AudioError> {
        if self.pending.len() < 4 {
            return Ok(None);
        }
        let header = Mp3FrameHeader::parse(&self.pending).ok_or(AudioError::InvalidStream)?;
        let format = (header.version, header.layer, header.sample_rate);
        if self.expected.is_some_and(|expected| expected != format) {
            return Err(AudioError::InvalidStream);
        }
        if self.pending.len() < header.frame_len {
            return Ok(None);
        }
        if self.expected.is_none() {
            self.expected = Some(format);
        }
        let start_offset = self.base_offset;
        frame_out.clear();
        frame_out.extend_from_slice(&self.pending[..header.frame_len]);
        self.pending.drain(..header.frame_len);
        self.base_offset += header.frame_len as u64;
        Ok(Some(Mp3Frame {
            start_offset,
            end_offset: self.base_offset,
            header,
        }))
    }
}
