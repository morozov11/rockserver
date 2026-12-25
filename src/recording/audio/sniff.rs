//! Bounded stream sniffer distinguishing MP3, AAC-ADTS, Ogg Vorbis/Opus, HLS, and garbage.

use super::{AdtsFrameHeader, Mp3FrameHeader, inspect_page};

/// Maximum number of leading clean-audio bytes retained for format detection.
pub const MAX_SNIFF_BYTES: usize = 64 * 1024;
/// After this many bytes without a valid chain, an unknown stream is rejected early.
const EARLY_UNSUPPORTED_BYTES: usize = 32 * 1024;

/// Container/codec identified from the start of a clean stream.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DetectedFormat {
    /// MPEG audio frames (MP3).
    Mp3,
    /// AAC audio data transport stream (ADTS).
    Aac,
    /// Ogg Vorbis.
    OggVorbis,
    /// Ogg Opus.
    OggOpus,
}

/// Outcome of sniffing a bounded prefix of the clean stream.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SniffResult {
    /// More bytes are needed before a decision can be made.
    NeedMore,
    /// A supported codec chain was found; frames/pages start at `codec_start`.
    Detected {
        /// Detected container/codec.
        format: DetectedFormat,
        /// Absolute stream offset where valid codec framing begins.
        codec_start: u64,
    },
    /// Ogg pages are valid but the initial Vorbis/Opus headers are absent.
    OggHeadersMissing,
    /// The stream is an HLS/m3u8 playlist rather than audio.
    Hls,
    /// The stream is a known unsupported container or unrecognized garbage.
    Unsupported,
    /// The stream has a recognizable magic but is structurally invalid.
    Invalid,
}

/// Returns whether a buffer looks like an Ogg capture, including leading junk or an incomplete
/// page, by finding an `OggS` position whose partial page header passes [`inspect_page`].
pub fn looks_like_ogg(buffer: &[u8]) -> bool {
    if buffer.is_empty() {
        return false;
    }
    if buffer.len() < 4 {
        return b"OggS".starts_with(buffer);
    }
    buffer.windows(4).enumerate().any(|(index, window)| {
        window == b"OggS" && matches!(inspect_page(&buffer[index..]), Ok(Some(_)) | Ok(None))
    })
}

/// Sniffs a clean audio prefix; `eof` marks that no further bytes will arrive.
pub fn sniff_stream(buffer: &[u8], eof: bool) -> SniffResult {
    if buffer.is_empty() {
        return if eof {
            SniffResult::Unsupported
        } else {
            SniffResult::NeedMore
        };
    }
    if buffer.len() < 4 && b"OggS".starts_with(buffer) {
        return if eof {
            SniffResult::Invalid
        } else {
            SniffResult::NeedMore
        };
    }
    if buffer.starts_with(b"OggS") {
        return sniff_ogg_at(buffer, 0, eof);
    }
    let trimmed = strip_leading_metadata(buffer);
    let text = &buffer[trimmed..];
    if !text.is_empty() {
        if text.starts_with(b"#EXTM3U") || text.starts_with(b"#EXT-X") {
            return SniffResult::Hls;
        }
        if text.starts_with(b"#EXT") && text.len() < 5 {
            return if eof {
                SniffResult::Unsupported
            } else {
                SniffResult::NeedMore
            };
        }
        if !eof && text.len() < 7 && b"#EXTM3U".starts_with(text) {
            return SniffResult::NeedMore;
        }
        if matches!(text[0], b'<' | b'{' | b'[') {
            return SniffResult::Unsupported;
        }
    }
    if is_known_unsupported(buffer, text) {
        return SniffResult::Unsupported;
    }
    let mut ogg_pending = false;
    let mut pos = 0usize;
    while pos < buffer.len() {
        if pos + 4 <= buffer.len() {
            if let Some(header) = Mp3FrameHeader::parse(&buffer[pos..]) {
                match check_mp3_chain(buffer, pos, header, eof) {
                    ChainCheck::Valid => {
                        return SniffResult::Detected {
                            format: DetectedFormat::Mp3,
                            codec_start: pos as u64,
                        };
                    }
                    ChainCheck::NeedMore => return SniffResult::NeedMore,
                    ChainCheck::Invalid => {}
                }
            }
            if is_adts_sync(&buffer[pos..])
                && let Some(header) = AdtsFrameHeader::parse(&buffer[pos..])
            {
                match check_adts_chain(buffer, pos, header, eof) {
                    ChainCheck::Valid => {
                        return SniffResult::Detected {
                            format: DetectedFormat::Aac,
                            codec_start: pos as u64,
                        };
                    }
                    ChainCheck::NeedMore => return SniffResult::NeedMore,
                    ChainCheck::Invalid => {}
                }
            }
        }
        if pos + 4 <= buffer.len() && &buffer[pos..pos + 4] == b"OggS" {
            match inspect_page(&buffer[pos..]) {
                Ok(Some(info)) => {
                    if info.is_bos() && info.sequence == 0 {
                        if let Some(format) =
                            ogg_format_from_page(&buffer[pos..pos + info.len], info)
                        {
                            return SniffResult::Detected {
                                format,
                                codec_start: pos as u64,
                            };
                        }
                        return SniffResult::Unsupported;
                    }
                    return SniffResult::OggHeadersMissing;
                }
                Ok(None) => {
                    ogg_pending = true;
                }
                Err(_) => {}
            }
        }
        pos += 1;
    }
    if ogg_pending {
        return if eof {
            SniffResult::Invalid
        } else {
            SniffResult::NeedMore
        };
    }
    if !eof {
        if buffer.len() >= EARLY_UNSUPPORTED_BYTES || buffer.len() >= MAX_SNIFF_BYTES {
            return SniffResult::Unsupported;
        }
        return SniffResult::NeedMore;
    }
    SniffResult::Unsupported
}

fn strip_leading_metadata(buffer: &[u8]) -> usize {
    let mut index = 0usize;
    if buffer.starts_with(&[0xEF, 0xBB, 0xBF]) {
        index = 3;
    }
    while index < buffer.len() && buffer[index].is_ascii_whitespace() {
        index += 1;
    }
    index
}

fn is_known_unsupported(buffer: &[u8], text: &[u8]) -> bool {
    if buffer.len() >= 4
        && matches!(
            &buffer[..4],
            b"fLaC" | b"FLV\x01" | b"RIFF" | b"ID3\x03" | b"GIF8" | b"\x89PNG"
        )
    {
        return true;
    }
    if buffer.len() >= 8 && &buffer[4..8] == b"ftyp" {
        return true;
    }
    text.len() >= 4 && text.starts_with(b"#EXT") && !text.starts_with(b"#EXTM3U")
}

fn is_adts_sync(buffer: &[u8]) -> bool {
    buffer.len() >= 2 && buffer[0] == 0xFF && (buffer[1] & 0xF6) == 0xF0
}

enum ChainCheck {
    Valid,
    NeedMore,
    Invalid,
}

fn check_mp3_chain(buffer: &[u8], pos: usize, first: Mp3FrameHeader, eof: bool) -> ChainCheck {
    let second_start = pos.saturating_add(first.frame_len);
    if second_start.saturating_add(4) > buffer.len() {
        return if eof {
            ChainCheck::Invalid
        } else {
            ChainCheck::NeedMore
        };
    }
    let Some(second) = Mp3FrameHeader::parse(&buffer[second_start..]) else {
        return ChainCheck::Invalid;
    };
    if !first.compatible_with(second) {
        return ChainCheck::Invalid;
    }
    if second_start.saturating_add(second.frame_len) > buffer.len() {
        return if eof {
            ChainCheck::Invalid
        } else {
            ChainCheck::NeedMore
        };
    }
    ChainCheck::Valid
}

fn check_adts_chain(buffer: &[u8], pos: usize, first: AdtsFrameHeader, eof: bool) -> ChainCheck {
    let second_start = pos.saturating_add(first.frame_len);
    if second_start.saturating_add(7) > buffer.len() {
        return if eof {
            ChainCheck::Invalid
        } else {
            ChainCheck::NeedMore
        };
    }
    let Some(second) = AdtsFrameHeader::parse(&buffer[second_start..]) else {
        return ChainCheck::Invalid;
    };
    if !first.compatible_with(second) {
        return ChainCheck::Invalid;
    }
    if second_start.saturating_add(second.frame_len) > buffer.len() {
        return if eof {
            ChainCheck::Invalid
        } else {
            ChainCheck::NeedMore
        };
    }
    ChainCheck::Valid
}

fn sniff_ogg_at(buffer: &[u8], pos: usize, eof: bool) -> SniffResult {
    let info = match inspect_page(&buffer[pos..]) {
        Ok(Some(info)) => info,
        Ok(None) => {
            return if eof {
                SniffResult::Invalid
            } else {
                SniffResult::NeedMore
            };
        }
        Err(_) => return SniffResult::Invalid,
    };
    if !info.is_bos() || info.sequence != 0 {
        return SniffResult::OggHeadersMissing;
    }
    let page = &buffer[pos..pos + info.len];
    match ogg_format_from_page(page, info) {
        Some(format) => SniffResult::Detected {
            format,
            codec_start: pos as u64,
        },
        None => SniffResult::Unsupported,
    }
}

fn ogg_format_from_page(page: &[u8], info: super::OggPageInfo) -> Option<DetectedFormat> {
    let header_end = 27 + usize::from(info.segment_count);
    if header_end > page.len() {
        return None;
    }
    let segments = &page[27..header_end];
    let payload = &page[header_end..];
    let mut packet_len = 0usize;
    let mut complete = false;
    for &segment in segments {
        packet_len = packet_len.saturating_add(usize::from(segment));
        if segment < 255 {
            complete = true;
            break;
        }
    }
    if !complete || packet_len > payload.len() {
        return None;
    }
    let packet = &payload[..packet_len];
    if packet.starts_with(b"\x01vorbis") {
        Some(DetectedFormat::OggVorbis)
    } else if packet.starts_with(b"OpusHead") {
        Some(DetectedFormat::OggOpus)
    } else {
        None
    }
}
