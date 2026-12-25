//! Standalone Ogg stream assembly for one ICY-bounded track (scheme O3).

use super::super::AudioError;
use super::page::{
    MAX_OGG_PAGE_BYTES, MAX_OGG_PAGE_SEGMENTS, OGG_FLAG_BOS, OGG_FLAG_CONTINUED, OGG_FLAG_EOS,
    write_ogg_page,
};

/// Default Ogg audio-page flush interval in milliseconds.
pub const DEFAULT_OGG_PAGE_FLUSH_MS: u32 = 250;
/// Minimum configurable Ogg audio-page flush interval in milliseconds.
pub const MIN_OGG_PAGE_FLUSH_MS: u32 = 10;
/// Maximum configurable Ogg audio-page flush interval in milliseconds.
pub const MAX_OGG_PAGE_FLUSH_MS: u32 = 1000;
/// Maximum bytes buffered in unflushed/held Ogg audio pages for one track.
pub const MAX_OGG_WRITER_PENDING_BYTES: usize = 256 * 1024;
/// Maximum packets buffered in unflushed/held Ogg audio pages for one track.
pub const MAX_OGG_WRITER_PENDING_PACKETS: usize = 512;

/// Encodes a byte slice with the Ogg lacing values and splits it across pages when needed.
struct PageWriter<'a> {
    out: &'a mut Vec<u8>,
    serial: u32,
    sequence: u32,
    segments: Vec<u8>,
    payload: Vec<u8>,
    page_granule: i64,
    default_granule: i64,
    starts_continued: bool,
    mid_packet: bool,
    first_page: bool,
    bos: bool,
    eos: bool,
}

impl<'a> PageWriter<'a> {
    fn new(
        out: &'a mut Vec<u8>,
        serial: u32,
        sequence: u32,
        default_granule: i64,
        bos: bool,
        eos: bool,
    ) -> Self {
        Self {
            out,
            serial,
            sequence,
            segments: Vec::with_capacity(MAX_OGG_PAGE_SEGMENTS),
            payload: Vec::new(),
            page_granule: default_granule,
            default_granule,
            starts_continued: false,
            mid_packet: false,
            first_page: true,
            bos,
            eos,
        }
    }

    /// Adds one lacing segment; a page boundary mid-packet sets continuation on the next page.
    fn push_segment(&mut self, value: u8, payload_part: &[u8]) -> Result<(), AudioError> {
        if self.segments.len() == MAX_OGG_PAGE_SEGMENTS {
            self.flush(false)?;
            self.starts_continued = self.mid_packet;
        }
        self.segments.push(value);
        self.payload.extend_from_slice(payload_part);
        self.mid_packet = value == 255;
        Ok(())
    }

    fn mark_packet_complete(&mut self, granule: i64) {
        self.page_granule = granule;
    }

    fn flush(&mut self, is_last_of_call: bool) -> Result<(), AudioError> {
        if self.segments.is_empty() {
            return Ok(());
        }
        let mut flags = 0u8;
        if self.starts_continued {
            flags |= OGG_FLAG_CONTINUED;
        }
        if self.bos && self.first_page {
            flags |= OGG_FLAG_BOS;
        }
        if self.eos && is_last_of_call {
            flags |= OGG_FLAG_EOS;
        }
        write_ogg_page(
            self.out,
            self.serial,
            self.sequence,
            flags,
            self.page_granule,
            &self.segments,
            &self.payload,
        )?;
        self.sequence = self
            .sequence
            .checked_add(1)
            .ok_or(AudioError::BufferOverflow)?;
        self.segments.clear();
        self.payload.clear();
        self.page_granule = self.default_granule;
        self.first_page = false;
        Ok(())
    }

    fn finish(mut self) -> Result<u32, AudioError> {
        if !self.segments.is_empty() {
            self.flush(true)?;
        }
        Ok(self.sequence)
    }
}

/// Encodes packets into Ogg pages, returning the next sequence number.
///
/// Each entry is `(packet bytes, granule position after the packet completes)`. Packets longer
/// than one page's lacing capacity are split with continuation flags; only the last emitted
/// page receives `eos` when requested.
fn encode_packets(
    out: &mut Vec<u8>,
    serial: u32,
    sequence: u32,
    packets: &[(&[u8], i64)],
    default_granule: i64,
    bos: bool,
    eos: bool,
) -> Result<u32, AudioError> {
    let mut writer = PageWriter::new(out, serial, sequence, default_granule, bos, eos);
    for &(packet, granule) in packets {
        let full_segments = packet.len() / 255;
        let remainder = packet.len() % 255;
        for segment_index in 0..=full_segments {
            let (value, start, end) = if segment_index < full_segments {
                let start = segment_index * 255;
                (255u8, start, start + 255)
            } else {
                let start = full_segments * 255;
                (remainder as u8, start, start + remainder)
            };
            writer.push_segment(value, &packet[start..end])?;
            if segment_index == full_segments {
                writer.mark_packet_complete(granule);
            }
        }
    }
    writer.finish()
}

fn packet_lacing_segments(packet_len: usize) -> usize {
    packet_len / 255 + 1
}

/// Builds fresh standalone Ogg header pages and returns `(bytes, page_count)`.
///
/// The first packet (Vorbis identification or `OpusHead`) must fit completely in one BOS page
/// (sequence 0, granule 0, no continuation). Remaining header packets start at sequence 1,
/// split across continuation pages when their lacing requires more than 255 segments, and use
/// granule 0 on every Vorbis header page. For Opus, continuation pages that do not yet complete
/// the `OpusTags` packet use granule -1 while the page completing it uses granule 0. Total
/// header packet bytes are capped by the 64 KiB header cache.
pub fn build_header_pages(
    serial: u32,
    header_packets: &[Vec<u8>],
) -> Result<(Vec<u8>, u32), AudioError> {
    let (first, rest) = header_packets
        .split_first()
        .ok_or(AudioError::InvalidStream)?;
    if rest.is_empty() {
        return Err(AudioError::InvalidStream);
    }
    let mut total_bytes = first.len();
    for packet in rest {
        total_bytes = total_bytes
            .checked_add(packet.len())
            .ok_or(AudioError::BufferOverflow)?;
    }
    if total_bytes > super::demux::MAX_OGG_HEADERS_BYTES {
        return Err(AudioError::BufferOverflow);
    }
    let first_segments = packet_lacing_segments(first.len());
    let first_page_len = 27usize
        .checked_add(first_segments)
        .and_then(|value| value.checked_add(first.len()))
        .ok_or(AudioError::BufferOverflow)?;
    if first_segments > MAX_OGG_PAGE_SEGMENTS || first_page_len > MAX_OGG_PAGE_BYTES {
        return Err(AudioError::InvalidStream);
    }
    let full_segments = first.len() / 255;
    let mut segments = vec![255u8; full_segments];
    segments.push((first.len() % 255) as u8);
    let mut bytes = Vec::new();
    write_ogg_page(&mut bytes, serial, 0, OGG_FLAG_BOS, 0, &segments, first)?;
    let mut next_sequence = 1u32;
    let rest_refs: Vec<(&[u8], i64)> = rest.iter().map(|packet| (packet.as_slice(), 0)).collect();
    let default_granule = if first.starts_with(b"OpusHead") {
        -1
    } else {
        0
    };
    next_sequence = encode_packets(
        &mut bytes,
        serial,
        next_sequence,
        &rest_refs,
        default_granule,
        false,
        false,
    )?;
    Ok((bytes, next_sequence))
}

/// Streaming standalone Ogg writer for one track.
///
/// One completed audio page is held back so the last page can always carry the EOS flag; it is
/// released as soon as the next page starts, keeping flush latency close to the page interval.
pub struct OggTrackWriter {
    serial: u32,
    pre_skip: u16,
    flush_samples: u64,
    next_sequence: u32,
    total_samples: u64,
    pending: Vec<(Vec<u8>, i64)>,
    pending_samples: u64,
    held: Vec<(Vec<u8>, i64)>,
    buffered_bytes: usize,
    buffered_packets: usize,
}

impl OggTrackWriter {
    /// Creates a writer for one track from parsed Ogg headers and a page flush interval.
    ///
    /// `flush_ms` is clamped to `MIN_OGG_PAGE_FLUSH_MS..=MAX_OGG_PAGE_FLUSH_MS` and the derived
    /// sample threshold is capped for the maximum supported sample rate, so even a malformed
    /// header cannot create an unbounded accumulation window.
    pub fn new(headers: &super::demux::OggHeaders, flush_ms: u32) -> Self {
        let (rate, pre_skip) = match &headers.codec {
            super::demux::OggCodec::Vorbis(info) => (info.sample_rate, 0),
            super::demux::OggCodec::Opus(info) => (48_000, info.pre_skip),
        };
        let flush_ms = flush_ms.clamp(MIN_OGG_PAGE_FLUSH_MS, MAX_OGG_PAGE_FLUSH_MS);
        let max_flush_samples = u64::from(super::vorbis::MAX_VORBIS_SAMPLE_RATE)
            * u64::from(MAX_OGG_PAGE_FLUSH_MS)
            / 1000;
        let flush_samples =
            ((u64::from(rate) * u64::from(flush_ms)) / 1000).clamp(1, max_flush_samples.max(1));
        Self {
            serial: headers.serial,
            pre_skip,
            flush_samples,
            next_sequence: headers.header_page_count,
            total_samples: 0,
            pending: Vec::new(),
            pending_samples: 0,
            held: Vec::new(),
            buffered_bytes: 0,
            buffered_packets: 0,
        }
    }

    /// Adds one audio packet with its decoded sample count, emitting any released pages.
    ///
    /// Returns [`AudioError::BufferOverflow`] before allocating beyond the bounded pending/held
    /// byte or packet limits.
    pub fn add_packet(
        &mut self,
        packet: &[u8],
        samples: u32,
        out: &mut Vec<u8>,
    ) -> Result<(), AudioError> {
        if self.pending.is_empty() && !self.held.is_empty() {
            let held = std::mem::take(&mut self.held);
            self.emit_held(&held, false, out)?;
        }
        let new_bytes = self
            .buffered_bytes
            .checked_add(packet.len())
            .ok_or(AudioError::BufferOverflow)?;
        if new_bytes > MAX_OGG_WRITER_PENDING_BYTES
            || self.buffered_packets >= MAX_OGG_WRITER_PENDING_PACKETS
        {
            return Err(AudioError::BufferOverflow);
        }
        self.total_samples = self
            .total_samples
            .checked_add(u64::from(samples))
            .ok_or(AudioError::BufferOverflow)?;
        let granule = i64::try_from(self.total_samples)
            .ok()
            .and_then(|value| value.checked_add(i64::from(self.pre_skip)))
            .ok_or(AudioError::BufferOverflow)?;
        let new_pending_samples = self
            .pending_samples
            .checked_add(u64::from(samples))
            .ok_or(AudioError::BufferOverflow)?;
        let data = packet.to_vec();
        self.buffered_bytes = new_bytes;
        self.buffered_packets += 1;
        self.pending.push((data, granule));
        self.pending_samples = new_pending_samples;
        if self.pending_samples >= self.flush_samples {
            self.held = std::mem::take(&mut self.pending);
            self.pending_samples = 0;
        }
        Ok(())
    }

    /// Flushes the final page with EOS; must only be called for a normally finished track.
    pub fn finish(&mut self, out: &mut Vec<u8>) -> Result<(), AudioError> {
        if !self.pending.is_empty() {
            let pending = std::mem::take(&mut self.pending);
            self.emit_held(&pending, true, out)?;
            self.pending_samples = 0;
        } else if !self.held.is_empty() {
            let held = std::mem::take(&mut self.held);
            self.emit_held(&held, true, out)?;
        }
        Ok(())
    }

    fn emit_held(
        &mut self,
        packets: &[(Vec<u8>, i64)],
        eos: bool,
        out: &mut Vec<u8>,
    ) -> Result<(), AudioError> {
        let refs: Vec<(&[u8], i64)> = packets
            .iter()
            .map(|(data, granule)| (data.as_slice(), *granule))
            .collect();
        self.next_sequence =
            encode_packets(out, self.serial, self.next_sequence, &refs, -1, false, eos)?;
        let emitted_bytes: usize = packets.iter().map(|(data, _)| data.len()).sum();
        self.buffered_bytes = self.buffered_bytes.saturating_sub(emitted_bytes);
        self.buffered_packets = self.buffered_packets.saturating_sub(packets.len());
        Ok(())
    }
}
