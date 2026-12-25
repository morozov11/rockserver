//! Ogg page framing, CRC32, and incremental page parsing.

use super::super::AudioError;

/// Maximum number of lacing values in one Ogg page.
pub const MAX_OGG_PAGE_SEGMENTS: usize = 255;
/// Maximum complete Ogg page size: 27-byte header + 255 segments + 255*255 payload.
pub const MAX_OGG_PAGE_BYTES: usize = 27 + MAX_OGG_PAGE_SEGMENTS + 255 * 255;
/// Header flag marking a continued packet on the page.
pub const OGG_FLAG_CONTINUED: u8 = 0x01;
/// Header flag marking the beginning of a logical stream.
pub const OGG_FLAG_BOS: u8 = 0x02;
/// Header flag marking the end of a logical stream.
pub const OGG_FLAG_EOS: u8 = 0x04;

const CRC_POLYNOMIAL: u32 = 0x04C1_1DB7;

const CRC_TABLE: [u32; 256] = build_crc_table();

const fn build_crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut remainder = (i as u32) << 24;
        let mut bit = 0;
        while bit < 8 {
            remainder = if remainder & 0x8000_0000 != 0 {
                (remainder << 1) ^ CRC_POLYNOMIAL
            } else {
                remainder << 1
            };
            bit += 1;
        }
        table[i] = remainder;
        i += 1;
    }
    table
}

/// Computes the Ogg CRC32 over raw page bytes with the checksum field zeroed.
pub fn ogg_page_crc(page: &[u8]) -> u32 {
    let mut crc = 0u32;
    for (index, &byte) in page.iter().enumerate() {
        let value = if (22..26).contains(&index) { 0 } else { byte };
        let table_index = ((crc >> 24) as u8 ^ value) as usize;
        crc = (crc << 8) ^ CRC_TABLE[table_index];
    }
    crc
}

/// Header fields and total length of one complete, CRC-valid Ogg page.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OggPageInfo {
    /// Header type flags (`continued`, `BOS`, `EOS`).
    pub flags: u8,
    /// Granule position of the page.
    pub granule_position: i64,
    /// Logical stream serial number.
    pub serial: u32,
    /// Page sequence number.
    pub sequence: u32,
    /// Number of lacing values in the segment table.
    pub segment_count: u8,
    /// Total page length in bytes, including header, lacing table, and payload.
    pub len: usize,
}

impl OggPageInfo {
    /// Returns whether the page carries the beginning-of-stream flag.
    pub fn is_bos(self) -> bool {
        self.flags & OGG_FLAG_BOS != 0
    }

    /// Returns whether the page carries the continuation flag.
    pub fn is_continued(self) -> bool {
        self.flags & OGG_FLAG_CONTINUED != 0
    }
}

/// Inspects one Ogg page at the start of `buf`.
///
/// Returns `Ok(None)` when more bytes are required, `Ok(Some(info))` for a complete page with a
/// valid header and CRC, or [`AudioError::InvalidStream`] for malformed input.
pub fn inspect_page(buf: &[u8]) -> Result<Option<OggPageInfo>, AudioError> {
    if buf.len() < 4 {
        return if b"OggS".starts_with(buf) {
            Ok(None)
        } else {
            Err(AudioError::InvalidStream)
        };
    }
    if &buf[..4] != b"OggS" {
        return Err(AudioError::InvalidStream);
    }
    if buf.len() < 5 {
        return Ok(None);
    }
    if buf[4] != 0 {
        return Err(AudioError::InvalidStream);
    }
    if buf.len() < 27 {
        return Ok(None);
    }
    let flags = buf[5];
    if flags & !0x07 != 0 {
        return Err(AudioError::InvalidStream);
    }
    let mut granule_bytes = [0u8; 8];
    granule_bytes.copy_from_slice(&buf[6..14]);
    let granule_position = i64::from_le_bytes(granule_bytes);
    let serial = read_u32_le(&buf[14..18]);
    let sequence = read_u32_le(&buf[18..22]);
    let stored_crc = read_u32_le(&buf[22..26]);
    let segment_count = buf[26];
    let header_end = 27 + usize::from(segment_count);
    if buf.len() < header_end {
        return Ok(None);
    }
    let mut payload_len = 0usize;
    for &segment in &buf[27..header_end] {
        payload_len += usize::from(segment);
    }
    let total_len = header_end + payload_len;
    if total_len > MAX_OGG_PAGE_BYTES {
        return Err(AudioError::BufferOverflow);
    }
    if buf.len() < total_len {
        return Ok(None);
    }
    if ogg_page_crc(&buf[..total_len]) != stored_crc {
        return Err(AudioError::InvalidStream);
    }
    Ok(Some(OggPageInfo {
        flags,
        granule_position,
        serial,
        sequence,
        segment_count,
        len: total_len,
    }))
}

/// Appends one complete Ogg page to `out` with a freshly computed checksum.
///
/// `segments` is the lacing table (at most 255 entries) and `payload` must match its sum.
pub fn write_ogg_page(
    out: &mut Vec<u8>,
    serial: u32,
    sequence: u32,
    flags: u8,
    granule_position: i64,
    segments: &[u8],
    payload: &[u8],
) -> Result<(), AudioError> {
    if segments.len() > MAX_OGG_PAGE_SEGMENTS || flags & !0x07 != 0 {
        return Err(AudioError::InvalidStream);
    }
    let expected_payload: usize = segments.iter().map(|&value| usize::from(value)).sum();
    if expected_payload != payload.len() {
        return Err(AudioError::InvalidStream);
    }
    let start = out.len();
    out.extend_from_slice(b"OggS");
    out.push(0);
    out.push(flags);
    out.extend_from_slice(&granule_position.to_le_bytes());
    out.extend_from_slice(&serial.to_le_bytes());
    out.extend_from_slice(&sequence.to_le_bytes());
    out.extend_from_slice(&[0u8; 4]);
    out.push(segments.len() as u8);
    out.extend_from_slice(segments);
    out.extend_from_slice(payload);
    let crc = ogg_page_crc(&out[start..]);
    out[start + 22..start + 26].copy_from_slice(&crc.to_le_bytes());
    Ok(())
}

fn read_u32_le(bytes: &[u8]) -> u32 {
    let mut value = [0u8; 4];
    value.copy_from_slice(bytes);
    u32::from_le_bytes(value)
}
