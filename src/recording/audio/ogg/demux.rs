//! Streaming Ogg demuxer for Vorbis/Opus headers and audio packets.

use std::{collections::VecDeque, sync::Arc};

use super::super::{AudioError, DetectedFormat};
use super::opus::{OpusInfo, validate_opus_tags};
use super::page::{MAX_OGG_PAGE_BYTES, OGG_FLAG_BOS, OGG_FLAG_CONTINUED, inspect_page};
use super::vorbis::{VorbisInfo, validate_vorbis_comment};
use super::writer::build_header_pages;

/// Maximum accumulated Ogg header packet bytes per stream.
pub const MAX_OGG_HEADERS_BYTES: usize = 64 * 1024;
/// Maximum single Ogg packet (header or audio) accepted by the demuxer.
pub const MAX_OGG_PACKET_BYTES: usize = 64 * 1024;
/// Bound on unparsed demuxer input bytes (one page plus one feed chunk).
pub const MAX_OGG_PENDING_BYTES: usize = MAX_OGG_PAGE_BYTES + 16 * 1024;

/// Codec-specific parsed Ogg headers.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum OggCodec {
    /// Vorbis parameters and mode table.
    Vorbis(VorbisInfo),
    /// Opus identification parameters.
    Opus(OpusInfo),
}

/// Immutable parsed headers and prebuilt standalone header pages for one Ogg session.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OggHeaders {
    /// Logical stream serial number.
    pub serial: u32,
    /// Parsed codec parameters.
    pub codec: OggCodec,
    /// Fresh standalone header pages emitted at the start of every track.
    pub header_bytes: Vec<u8>,
    /// Number of pages contained in `header_bytes`, which is the next audio sequence number.
    pub header_page_count: u32,
}

/// One complete audio packet with its absolute byte range in the clean stream.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OggAudioPacket {
    /// Packet payload bytes.
    pub data: Vec<u8>,
    /// Absolute offset of the first payload byte of the packet.
    pub start_offset: u64,
    /// Absolute offset immediately after the final payload byte of the packet.
    pub end_offset: u64,
}

struct PartialPacket {
    data: Vec<u8>,
    start: u64,
}

/// Streaming Ogg page/packet parser that caches headers and yields audio packets.
pub struct OggDemuxer {
    format: DetectedFormat,
    pending: Vec<u8>,
    pending_offset: u64,
    first_page: bool,
    serial: Option<u32>,
    next_sequence: u32,
    saw_eos: bool,
    partial: Option<PartialPacket>,
    ready: VecDeque<OggAudioPacket>,
    header_packets: Vec<Vec<u8>>,
    header_bytes: usize,
    opus_head: Option<OpusInfo>,
    headers: Option<Arc<OggHeaders>>,
}

impl OggDemuxer {
    /// Creates a demuxer for a Vorbis or Opus stream starting at `base_offset`.
    pub fn new(format: DetectedFormat, base_offset: u64) -> Result<Self, AudioError> {
        if !matches!(format, DetectedFormat::OggVorbis | DetectedFormat::OggOpus) {
            return Err(AudioError::UnsupportedFormat);
        }
        Ok(Self {
            format,
            pending: Vec::new(),
            pending_offset: base_offset,
            first_page: true,
            serial: None,
            next_sequence: 0,
            saw_eos: false,
            partial: None,
            ready: VecDeque::new(),
            header_packets: Vec::new(),
            header_bytes: 0,
            opus_head: None,
            headers: None,
        })
    }

    /// Appends stream bytes to the bounded page buffer.
    pub fn push(&mut self, bytes: &[u8]) -> Result<(), AudioError> {
        if bytes.is_empty() {
            return Ok(());
        }
        if self.pending.len().saturating_add(bytes.len()) > MAX_OGG_PENDING_BYTES {
            return Err(AudioError::BufferOverflow);
        }
        self.pending.extend_from_slice(bytes);
        Ok(())
    }

    /// Parsed session headers, available after all header packets have been consumed.
    pub fn headers(&self) -> Option<&Arc<OggHeaders>> {
        self.headers.as_ref()
    }

    /// Conservative absolute offset of the next possible packet start.
    pub fn frontier(&self) -> u64 {
        if let Some(packet) = self.ready.front() {
            return packet.start_offset;
        }
        if let Some(partial) = &self.partial {
            return partial.start;
        }
        self.pending_offset
    }

    /// Returns the next complete audio packet, parsing pages and headers as needed.
    pub fn next_audio_packet(&mut self) -> Result<Option<OggAudioPacket>, AudioError> {
        loop {
            if let Some(packet) = self.ready.pop_front() {
                return Ok(Some(packet));
            }
            if self.pending.is_empty() {
                return Ok(None);
            }
            let info = match inspect_page(&self.pending)? {
                Some(info) => info,
                None => return Ok(None),
            };
            let page_start = self.pending_offset;
            let mut all = std::mem::take(&mut self.pending);
            let tail = all.split_off(info.len);
            let result = self.consume_page(&all, page_start, info);
            if result.is_err() {
                return result.map(|_| None);
            }
            self.pending = tail;
            self.pending_offset += info.len as u64;
        }
    }

    /// Validates page continuity/CRC state and feeds lacing segments into packet assembly.
    fn consume_page(
        &mut self,
        page: &[u8],
        page_start: u64,
        info: super::page::OggPageInfo,
    ) -> Result<(), AudioError> {
        if self.first_page {
            if !info.is_bos() {
                return Err(AudioError::OggHeadersMissing);
            }
            if info.sequence != 0 {
                return Err(AudioError::InvalidStream);
            }
            self.serial = Some(info.serial);
            self.first_page = false;
        } else {
            if info.flags & OGG_FLAG_BOS != 0 || self.saw_eos {
                return Err(AudioError::InvalidStream);
            }
            if self.serial != Some(info.serial) || info.sequence != self.next_sequence {
                return Err(AudioError::InvalidStream);
            }
        }
        self.next_sequence = info
            .sequence
            .checked_add(1)
            .ok_or(AudioError::InvalidStream)?;
        if info.flags & 0x04 != 0 {
            self.saw_eos = true;
        }
        let continued = info.flags & OGG_FLAG_CONTINUED != 0;
        if continued != self.partial.is_some() {
            return Err(AudioError::InvalidStream);
        }
        let header_end = 27 + usize::from(info.segment_count);
        let payload = &page[header_end..info.len];
        let mut payload_pos = 0usize;
        for segment_index in 0..usize::from(info.segment_count) {
            let segment_len = usize::from(page[27 + segment_index]);
            let segment_start_abs = page_start + (header_end + payload_pos) as u64;
            let segment_bytes = &payload[payload_pos..payload_pos + segment_len];
            if self.partial.is_none() {
                self.partial = Some(PartialPacket {
                    data: Vec::new(),
                    start: segment_start_abs,
                });
            }
            let partial = self.partial.as_mut().ok_or(AudioError::InvalidStream)?;
            if partial.data.len().saturating_add(segment_len) > MAX_OGG_PACKET_BYTES {
                return Err(AudioError::BufferOverflow);
            }
            partial.data.extend_from_slice(segment_bytes);
            payload_pos += segment_len;
            if segment_len < 255 {
                let completed = self.partial.take().ok_or(AudioError::InvalidStream)?;
                self.complete_packet(
                    completed.data,
                    completed.start,
                    segment_start_abs + segment_len as u64,
                )?;
            }
        }
        Ok(())
    }

    fn complete_packet(&mut self, data: Vec<u8>, start: u64, end: u64) -> Result<(), AudioError> {
        if self.headers.is_some() {
            self.ready.push_back(OggAudioPacket {
                data,
                start_offset: start,
                end_offset: end,
            });
            return Ok(());
        }
        self.add_header_packet(data)?;
        if self.headers.is_none() {
            return Ok(());
        }
        // Headers just completed on this page; subsequent packets are queued by the caller loop.
        Ok(())
    }

    fn add_header_packet(&mut self, data: Vec<u8>) -> Result<(), AudioError> {
        let index = self.header_packets.len();
        match self.format {
            DetectedFormat::OggVorbis => {
                let expected_type = match index {
                    0 => 1,
                    1 => 3,
                    2 => 5,
                    _ => return Err(AudioError::InvalidStream),
                };
                if data.len() < 7 || data[0] != expected_type || &data[1..7] != b"vorbis" {
                    return Err(AudioError::InvalidStream);
                }
                if index == 1 {
                    validate_vorbis_comment(&data)?;
                }
            }
            DetectedFormat::OggOpus => match index {
                0 => {
                    self.opus_head = Some(OpusInfo::parse(&data)?);
                }
                1 => validate_opus_tags(&data)?,
                _ => return Err(AudioError::InvalidStream),
            },
            _ => return Err(AudioError::UnsupportedFormat),
        }
        self.header_bytes = self
            .header_bytes
            .checked_add(data.len())
            .ok_or(AudioError::BufferOverflow)?;
        if self.header_bytes > MAX_OGG_HEADERS_BYTES {
            return Err(AudioError::BufferOverflow);
        }
        self.header_packets.push(data);
        let expected_count = match self.format {
            DetectedFormat::OggVorbis => 3,
            DetectedFormat::OggOpus => 2,
            _ => unreachable!(),
        };
        if self.header_packets.len() == expected_count {
            let codec = match self.format {
                DetectedFormat::OggVorbis => {
                    let info = VorbisInfo::parse(&self.header_packets[0], &self.header_packets[2])?;
                    OggCodec::Vorbis(info)
                }
                DetectedFormat::OggOpus => {
                    let info = self.opus_head.take().ok_or(AudioError::OggHeadersMissing)?;
                    OggCodec::Opus(info)
                }
                _ => unreachable!(),
            };
            let serial = self.serial.ok_or(AudioError::OggHeadersMissing)?;
            let (header_bytes, header_page_count) =
                build_header_pages(serial, &self.header_packets)?;
            self.headers = Some(Arc::new(OggHeaders {
                serial,
                codec,
                header_bytes,
                header_page_count,
            }));
            self.header_packets.clear();
        }
        Ok(())
    }
}
