//! Opus identification/tags validation and TOC-based packet duration parsing.

use super::super::AudioError;

/// Maximum encoded size of one Opus frame in bytes (RFC 6716).
const MAX_OPUS_FRAME_BYTES: usize = 1275;
/// Opus packets always use 48 kHz output timing.
pub const OPUS_SAMPLE_RATE: u32 = 48_000;

/// Parsed fields of an `OpusHead` identification packet.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OpusInfo {
    /// Number of output channels.
    pub channels: u8,
    /// Decoder pre-skip in 48 kHz samples.
    pub pre_skip: u16,
    /// Original input sample rate (informational).
    pub input_sample_rate: u32,
}

impl OpusInfo {
    /// Validates and parses the first Opus header packet.
    ///
    /// Family 0 headers must be exactly 19 bytes with one or two channels. Family 1 must carry
    /// 1–8 channels; other nonzero families carry any positive channel count with an exact
    /// `21 + channels` byte mapping table. For nonzero families `stream_count` is nonzero,
    /// `coupled_count <= stream_count`, `stream_count + coupled_count <= 255`, and every channel
    /// mapping value is either `< stream_count + coupled_count` or the special `255` silence
    /// marker.
    pub fn parse(packet: &[u8]) -> Result<Self, AudioError> {
        if packet.len() < 19 || &packet[..8] != b"OpusHead" {
            return Err(AudioError::InvalidStream);
        }
        if packet[8] != 1 {
            return Err(AudioError::InvalidStream);
        }
        let channels = packet[9];
        if channels == 0 {
            return Err(AudioError::InvalidStream);
        }
        let mapping_family = packet[18];
        if mapping_family == 0 {
            if !(1..=2).contains(&channels) || packet.len() != 19 {
                return Err(AudioError::InvalidStream);
            }
        } else {
            if mapping_family == 1 && !(1..=8).contains(&channels) {
                return Err(AudioError::InvalidStream);
            }
            let expected_len = 21usize
                .checked_add(usize::from(channels))
                .ok_or(AudioError::InvalidStream)?;
            if packet.len() != expected_len {
                return Err(AudioError::InvalidStream);
            }
            let stream_count = packet[19];
            let coupled_count = packet[20];
            if stream_count == 0 || coupled_count > stream_count {
                return Err(AudioError::InvalidStream);
            }
            let decoded_channels = u16::from(stream_count) + u16::from(coupled_count);
            if decoded_channels > 255 {
                return Err(AudioError::InvalidStream);
            }
            for &mapping in &packet[21..] {
                if mapping != 255 && u16::from(mapping) >= decoded_channels {
                    return Err(AudioError::InvalidStream);
                }
            }
        }
        let pre_skip = u16::from_le_bytes([packet[10], packet[11]]);
        let input_sample_rate =
            u32::from_le_bytes([packet[12], packet[13], packet[14], packet[15]]);
        Ok(Self {
            channels,
            pre_skip,
            input_sample_rate,
        })
    }
}

/// Validates the mandatory second Opus header packet (`OpusTags`) per RFC 7845.
///
/// Checks the magic, UTF-8 vendor string, comment count, and every bounded UTF-8 comment
/// string. Trailing data after the comment list (for example zero padding) is permitted by
/// RFC 7845 section 5.2 and ignored after structural validation.
pub fn validate_opus_tags(packet: &[u8]) -> Result<(), AudioError> {
    if packet.len() < 16 || &packet[..8] != b"OpusTags" {
        return Err(AudioError::InvalidStream);
    }
    let mut pos = 8usize;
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
    if comment_count > packet.len().saturating_sub(pos) / 4 {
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
    let _ = pos;
    Ok(())
}

fn read_u32_at(packet: &[u8], offset: usize) -> Result<u32, AudioError> {
    let end = offset.checked_add(4).ok_or(AudioError::InvalidStream)?;
    let bytes = packet.get(offset..end).ok_or(AudioError::InvalidStream)?;
    let mut value = [0u8; 4];
    value.copy_from_slice(bytes);
    Ok(u32::from_le_bytes(value))
}

/// Returns the number of 48 kHz samples represented by one Opus packet.
///
/// Frame-count codes 0 (one frame) and 1 (two equal frames) are supported. Codes 2 and 3 are
/// explicitly rejected with [`AudioError::UnsupportedOpusPacket`].
pub fn opus_packet_samples(packet: &[u8]) -> Result<u32, AudioError> {
    let toc = *packet.first().ok_or(AudioError::InvalidStream)?;
    let config = toc >> 3;
    let code = toc & 0x03;
    let base_samples: u32 = match config {
        0..=11 => [480, 960, 1920, 2880][(config & 3) as usize],
        12..=15 => {
            if config & 1 == 0 {
                480
            } else {
                960
            }
        }
        _ => [120, 240, 480, 960][(config & 3) as usize],
    };
    match code {
        0 => {
            let frame_bytes = packet.len() - 1;
            if frame_bytes > MAX_OPUS_FRAME_BYTES {
                return Err(AudioError::InvalidStream);
            }
            Ok(base_samples)
        }
        1 => {
            let payload = packet.len() - 1;
            if !payload.is_multiple_of(2) || payload / 2 > MAX_OPUS_FRAME_BYTES {
                return Err(AudioError::InvalidStream);
            }
            Ok(base_samples * 2)
        }
        2 | 3 => Err(AudioError::UnsupportedOpusPacket),
        _ => unreachable!(),
    }
}
