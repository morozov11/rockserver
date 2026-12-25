//! Bounded AAC-ADTS frame header parser and streaming frame cutter.

use super::AudioError;

/// Maximum ADTS frame length representable by the 13-bit `frame_length` field.
pub const MAX_ADTS_FRAME_LEN: usize = 8191;
/// Upper bound for the parser's incomplete-frame buffer.
pub const MAX_ADTS_PENDING_BYTES: usize = 64 * 1024;

const SAMPLE_RATES: [u32; 13] = [
    96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000,
    7_350,
];

/// Parsed AAC-ADTS frame header with derived frame geometry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AdtsFrameHeader {
    /// ADTS profile/audio object type (`1` = AAC Main, `2` = AAC-LC, `3` = SSR, `4` = LTP).
    pub profile: u8,
    /// ADTS sampling-frequency index (`0..=12`).
    pub sample_rate_index: u8,
    /// Sampling frequency in Hz.
    pub sample_rate: u32,
    /// Channel configuration field.
    pub channel_configuration: u8,
    /// Complete frame length in bytes including the ADTS header and CRC.
    pub frame_len: usize,
    /// ADTS header length in bytes (7 without CRC, 9 with CRC).
    pub header_len: usize,
    /// Number of PCM samples represented by this ADTS frame.
    pub samples: u32,
}

impl AdtsFrameHeader {
    /// Parses and validates a seven-byte ADTS header at the start of `data`.
    pub fn parse(data: &[u8]) -> Option<Self> {
        if data.len() < 7 || data[0] != 0xFF || (data[1] & 0xF6) != 0xF0 {
            return None;
        }
        let protection_absent = (data[1] & 0x01) != 0;
        let header_len = if protection_absent { 7 } else { 9 };
        let profile = ((data[2] >> 6) & 0x03) + 1;
        let sample_rate_index = (data[2] >> 2) & 0x0F;
        if sample_rate_index >= SAMPLE_RATES.len() as u8 {
            return None;
        }
        let sample_rate = SAMPLE_RATES[sample_rate_index as usize];
        let channel_configuration = ((data[2] & 0x01) << 2) | ((data[3] >> 6) & 0x03);
        let frame_len = (((data[3] & 0x03) as usize) << 11)
            | ((data[4] as usize) << 3)
            | ((data[5] as usize) >> 5);
        if !(header_len..=MAX_ADTS_FRAME_LEN).contains(&frame_len) {
            return None;
        }
        let raw_data_blocks = (data[6] & 0x03) as u32;
        Some(Self {
            profile,
            sample_rate_index,
            sample_rate,
            channel_configuration,
            frame_len,
            header_len,
            samples: 1024 * (raw_data_blocks + 1),
        })
    }

    /// Returns whether two headers can be consecutive frames of one ADTS stream.
    pub fn compatible_with(self, other: Self) -> bool {
        self.profile == other.profile
            && self.sample_rate_index == other.sample_rate_index
            && self.channel_configuration == other.channel_configuration
    }
}

/// One complete ADTS frame cut from a stream.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AdtsFrame {
    /// Absolute byte offset of the frame start in the clean audio stream.
    pub start_offset: u64,
    /// Absolute byte offset immediately after the frame.
    pub end_offset: u64,
    /// Parsed header of the frame.
    pub header: AdtsFrameHeader,
}

/// Incremental strict ADTS frame cutter after codec synchronization.
pub struct AdtsFrameParser {
    pending: Vec<u8>,
    base_offset: u64,
    expected: Option<(u8, u8, u8)>,
}

impl AdtsFrameParser {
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
        if self.pending.len().saturating_add(bytes.len()) > MAX_ADTS_PENDING_BYTES {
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
    pub fn take_frame(&mut self, frame_out: &mut Vec<u8>) -> Result<Option<AdtsFrame>, AudioError> {
        if self.pending.len() < 7 {
            return Ok(None);
        }
        let header = AdtsFrameHeader::parse(&self.pending).ok_or(AudioError::InvalidStream)?;
        let format = (
            header.profile,
            header.sample_rate_index,
            header.channel_configuration,
        );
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
        Ok(Some(AdtsFrame {
            start_offset,
            end_offset: self.base_offset,
            header,
        }))
    }
}
