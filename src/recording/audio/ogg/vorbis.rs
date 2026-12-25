//! Vorbis identification/comment validation and setup-header entry points.

use super::super::AudioError;
use super::vorbis_setup;

/// Minimum Vorbis sample rate accepted by the bounded recording pipeline.
///
/// Radio/music Vorbis streams are 8 kHz and above; this generous lower bound still rejects
/// nonsensical headers and keeps page/duration arithmetic safe.
pub const MIN_VORBIS_SAMPLE_RATE: u32 = 1_000;
/// Maximum Vorbis sample rate accepted by the bounded recording pipeline.
///
/// 192 kHz is the highest common PCM/audio rate; capping it also bounds Ogg writer flush
/// thresholds and per-track buffering.
pub const MAX_VORBIS_SAMPLE_RATE: u32 = 192_000;

/// Validates the structure of a Vorbis comment header packet (`0x03 "vorbis" ...`).
///
/// Checks the type/magic prefix, UTF-8 vendor and comment strings, all length bounds, and the
/// trailing framing bit so malformed headers are rejected before any Ogg output is built.
pub fn validate_vorbis_comment(packet: &[u8]) -> Result<(), AudioError> {
    if packet.len() < 7 || packet[0] != 3 || &packet[1..7] != b"vorbis" {
        return Err(AudioError::InvalidStream);
    }
    let mut pos = 7usize;
    let vendor_len = read_u32_at(packet, pos)? as usize;
    pos = pos.checked_add(4).ok_or(AudioError::InvalidStream)?;
    let vendor_end = pos
        .checked_add(vendor_len)
        .ok_or(AudioError::InvalidStream)?;
    if vendor_end > packet.len() {
        return Err(AudioError::InvalidStream);
    }
    std::str::from_utf8(&packet[pos..vendor_end]).map_err(|_| AudioError::InvalidStream)?;
    pos = vendor_end;
    let comment_count = read_u32_at(packet, pos)? as usize;
    pos = pos.checked_add(4).ok_or(AudioError::InvalidStream)?;
    let remaining = packet.len().saturating_sub(pos);
    if comment_count > remaining.saturating_sub(1) / 4 {
        return Err(AudioError::InvalidStream);
    }
    for _ in 0..comment_count {
        let comment_len = read_u32_at(packet, pos)? as usize;
        pos = pos.checked_add(4).ok_or(AudioError::InvalidStream)?;
        let comment_end = pos
            .checked_add(comment_len)
            .ok_or(AudioError::InvalidStream)?;
        if comment_end > packet.len() {
            return Err(AudioError::InvalidStream);
        }
        std::str::from_utf8(&packet[pos..comment_end]).map_err(|_| AudioError::InvalidStream)?;
        pos = comment_end;
    }
    if pos + 1 != packet.len() || packet[pos] != 1 {
        return Err(AudioError::InvalidStream);
    }
    Ok(())
}

/// Parsed Vorbis stream parameters needed for Ogg packet repacketization and duration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VorbisInfo {
    /// Channel count from the identification header.
    pub channels: u8,
    /// Sample rate in Hz from the identification header.
    pub sample_rate: u32,
    /// Short block size (`2^blocksize_0`).
    pub block_size_0: u32,
    /// Long block size (`2^blocksize_1`).
    pub block_size_1: u32,
    /// Block flag for every Vorbis mode.
    pub modes: Vec<bool>,
    /// Bits required to encode a mode number.
    pub mode_bits: u8,
}

impl VorbisInfo {
    /// Parses the exact 30-byte Vorbis identification header and the setup packet.
    pub fn parse(identification: &[u8], setup: &[u8]) -> Result<Self, AudioError> {
        if identification.len() != 30
            || identification[0] != 1
            || &identification[1..7] != b"vorbis"
        {
            return Err(AudioError::InvalidStream);
        }
        if read_u32_le(&identification[7..11]) != 0 {
            return Err(AudioError::InvalidStream);
        }
        let channels = identification[11];
        let sample_rate = read_u32_le(&identification[12..16]);
        if channels == 0
            || !(MIN_VORBIS_SAMPLE_RATE..=MAX_VORBIS_SAMPLE_RATE).contains(&sample_rate)
        {
            return Err(AudioError::InvalidStream);
        }
        let blocksize = identification[28];
        let low_exp = blocksize & 0x0F;
        let high_exp = blocksize >> 4;
        if !(6..=13).contains(&low_exp) || !(6..=13).contains(&high_exp) || low_exp > high_exp {
            return Err(AudioError::InvalidStream);
        }
        if identification[29] & 1 != 1 {
            return Err(AudioError::InvalidStream);
        }
        if setup.len() < 7 || setup[0] != 5 || &setup[1..7] != b"vorbis" {
            return Err(AudioError::InvalidStream);
        }
        let (modes, mode_bits) = vorbis_setup::parse_setup(&setup[7..], channels)?;
        Ok(Self {
            channels,
            sample_rate,
            block_size_0: 1u32 << low_exp,
            block_size_1: 1u32 << high_exp,
            modes,
            mode_bits,
        })
    }

    /// Reads the Vorbis mode and returns the block size of one audio packet.
    pub fn packet_blocksize(&self, packet: &[u8]) -> Result<u32, AudioError> {
        vorbis_setup::packet_blocksize(
            packet,
            &self.modes,
            self.mode_bits,
            self.block_size_0,
            self.block_size_1,
        )
    }
}

fn read_u32_le(bytes: &[u8]) -> u32 {
    let mut value = [0u8; 4];
    value.copy_from_slice(bytes);
    u32::from_le_bytes(value)
}

fn read_u32_at(packet: &[u8], offset: usize) -> Result<u32, AudioError> {
    let end = offset.checked_add(4).ok_or(AudioError::InvalidStream)?;
    let bytes = packet.get(offset..end).ok_or(AudioError::InvalidStream)?;
    Ok(read_u32_le(bytes))
}
