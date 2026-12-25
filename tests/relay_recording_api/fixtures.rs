//! Synthetic MP3/AAC/Ogg streams and ICY interleaving for relay recording tests.

use rockserver::recording::{Mp3FrameHeader, inspect_page, write_ogg_page};

pub const OPUS_HEADERS: &[u8] = include_bytes!("../fixtures/recording/opus_headers.ogg");

fn deterministic_payload(seed: u8, len: usize) -> Vec<u8> {
    (0..len)
        .map(|index| (index as u8).wrapping_mul(31).wrapping_add(seed))
        .collect()
}

fn mp3_frame(bitrate_index: u8, padding: bool) -> Vec<u8> {
    let b0 = 0xFF;
    let b1 = 0xE0 | (3 << 3) | (1 << 1) | 1;
    let b2 = ((bitrate_index & 0x0F) << 4) | (u8::from(padding) << 1);
    let b3 = 0x00;
    let header = Mp3FrameHeader::parse(&[b0, b1, b2, b3]).expect("fixture header");
    let mut frame = vec![0u8; header.frame_len];
    frame[..4].copy_from_slice(&[b0, b1, b2, b3]);
    let payload = deterministic_payload(bitrate_index.wrapping_add(3), header.frame_len - 4);
    frame[4..].copy_from_slice(&payload);
    frame
}

/// Builds a continuous 128 kbps MP3 stream with at least `min_bytes` bytes.
pub fn mp3_stream(min_bytes: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut index = 0usize;
    while bytes.len() < min_bytes {
        bytes.extend_from_slice(&mp3_frame(9, index % 3 == 1));
        index += 1;
    }
    bytes
}

/// Builds one valid AAC-ADTS frame at 44.1 kHz (sample-rate index 4).
fn adts_frame(payload_len: usize) -> Vec<u8> {
    let sample_rate_index = 4u8;
    let profile_field = 1u8;
    let channel_configuration = 2u8;
    let frame_len = 7 + payload_len;
    let mut frame = vec![0u8; frame_len];
    frame[0] = 0xFF;
    frame[1] = 0xF1;
    frame[2] = ((profile_field & 3) << 6)
        | ((sample_rate_index & 0x0F) << 2)
        | ((channel_configuration >> 2) & 1);
    frame[3] = ((channel_configuration & 3) << 6) | (((frame_len >> 11) & 3) as u8);
    frame[4] = ((frame_len >> 3) & 0xFF) as u8;
    frame[5] = (((frame_len & 7) << 5) | 0x1F) as u8;
    frame[6] = 0xFC;
    let payload = deterministic_payload(sample_rate_index.wrapping_add(5), payload_len);
    frame[7..].copy_from_slice(&payload);
    frame
}

/// Builds a continuous 44.1 kHz AAC-ADTS stream with at least `min_bytes` bytes.
pub fn aac_stream(min_bytes: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut index = 0usize;
    while bytes.len() < min_bytes {
        bytes.extend_from_slice(&adts_frame(80 + (index % 5)));
        index += 1;
    }
    bytes
}

fn ogg_page(serial: u32, sequence: u32, packets: &[&[u8]]) -> Vec<u8> {
    let mut segments = Vec::new();
    let mut payload = Vec::new();
    for packet in packets {
        let full = packet.len() / 255;
        for index in 0..full {
            segments.push(255);
            payload.extend_from_slice(&packet[index * 255..(index + 1) * 255]);
        }
        segments.push((packet.len() % 255) as u8);
        payload.extend_from_slice(&packet[full * 255..]);
    }
    let mut out = Vec::new();
    write_ogg_page(
        &mut out,
        serial,
        sequence,
        0,
        i64::from(sequence) * 1000,
        &segments,
        &payload,
    )
    .expect("fixture page is valid");
    out
}

fn opus_audio_packet(payload_len: usize) -> Vec<u8> {
    // RFC 6716 config 31 code 0: one 20 ms (960-sample at 48 kHz) frame.
    let mut packet = vec![0u8; payload_len + 1];
    packet[0] = 31 << 3;
    let payload = deterministic_payload(48, payload_len);
    packet[1..].copy_from_slice(&payload);
    packet
}

/// Builds a continuous 20 ms/packet Opus Ogg stream with at least `min_bytes` bytes.
pub fn opus_stream(min_bytes: usize) -> Vec<u8> {
    let first = inspect_page(OPUS_HEADERS).unwrap().unwrap();
    let serial = first.serial;
    let second = inspect_page(&OPUS_HEADERS[first.len..]).unwrap().unwrap();
    let header_len = first.len + second.len;
    assert_eq!(header_len, OPUS_HEADERS.len());
    let mut bytes = OPUS_HEADERS.to_vec();
    let mut sequence = 2u32;
    while bytes.len() < min_bytes {
        let packets: Vec<Vec<u8>> = (0..50).map(|_| opus_audio_packet(20)).collect();
        let refs: Vec<&[u8]> = packets.iter().map(Vec::as_slice).collect();
        bytes.extend_from_slice(&ogg_page(serial, sequence, &refs));
        sequence += 1;
    }
    bytes
}

/// Encodes one ICY metadata block (`StreamTitle='...';`) with a length byte.
pub fn icy_block(title: &str) -> Vec<u8> {
    let mut block = format!("StreamTitle='{title}';").into_bytes();
    let blocks = block.len().div_ceil(16).max(1);
    block.resize(blocks * 16, 0);
    let mut out = vec![blocks as u8];
    out.extend_from_slice(&block);
    out
}

/// Standard title schedule: baseline, then Track One repeats, then Track Two repeats.
pub fn standard_titles(blocks: usize, baseline: &str, one: &str, two: &str) -> Vec<String> {
    assert!(
        blocks >= 5,
        "need enough metadata blocks for all boundaries"
    );
    (0..blocks)
        .map(|index| {
            if index == 0 {
                baseline.to_owned()
            } else if index <= blocks - 3 {
                one.to_owned()
            } else {
                two.to_owned()
            }
        })
        .collect()
}

/// Interleaves clean audio with ICY metadata blocks every `metaint` bytes.
pub fn icy_interleave(clean: &[u8], metaint: usize, titles: &[String]) -> Vec<u8> {
    let mut out = Vec::with_capacity(clean.len() + titles.len() * 64);
    let mut offset = 0usize;
    let mut block_index = 0usize;
    while offset + metaint <= clean.len() {
        out.extend_from_slice(&clean[offset..offset + metaint]);
        let title = titles
            .get(block_index)
            .or_else(|| titles.last())
            .map(String::as_str)
            .unwrap_or("Baseline");
        out.extend_from_slice(&icy_block(title));
        offset += metaint;
        block_index += 1;
    }
    out.extend_from_slice(&clean[offset..]);
    out
}

/// Builds clean-audio plus ICY bytes using the standard baseline/two-track schedule.
pub fn standard_stream(clean: &[u8], metaint: usize, one: &str, two: &str) -> Vec<u8> {
    let blocks = clean.len() / metaint;
    let titles = standard_titles(blocks, "Baseline", one, two);
    icy_interleave(clean, metaint, &titles)
}
