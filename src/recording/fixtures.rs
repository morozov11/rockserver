//! Deterministic synthetic audio fixtures shared by recording unit tests.

#![allow(dead_code)]

use time::{Duration as TimeDuration, OffsetDateTime};
use uuid::Uuid;

use super::audio::{Mp3FrameHeader, write_ogg_page};
use super::recorder::RecordingIdGenerator;

pub(super) const VORBIS_HEADERS: &[u8] =
    include_bytes!("../../tests/fixtures/recording/vorbis_headers.ogg");
pub(super) const OPUS_HEADERS: &[u8] =
    include_bytes!("../../tests/fixtures/recording/opus_headers.ogg");

pub(super) fn ts(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::UNIX_EPOCH + TimeDuration::seconds(seconds)
}

pub(super) struct SequentialIds {
    next: u128,
    prefix: u128,
}

impl SequentialIds {
    pub(super) fn new(prefix: u128) -> Self {
        Self { next: 1, prefix }
    }
}

impl RecordingIdGenerator for SequentialIds {
    fn next_recording_id(&mut self) -> Uuid {
        let value = (self.prefix << 64) | self.next;
        self.next += 1;
        Uuid::from_u128(value)
    }
}

fn deterministic_payload(seed: u8, len: usize) -> Vec<u8> {
    (0..len)
        .map(|index| (index as u8).wrapping_mul(31).wrapping_add(seed))
        .collect()
}

pub(super) fn mp3_frame(
    version_bits: u8,
    layer_bits: u8,
    bitrate_index: u8,
    sample_rate_index: u8,
    padding: bool,
) -> Vec<u8> {
    let b0 = 0xFF;
    let b1 = 0xE0 | ((version_bits & 3) << 3) | ((layer_bits & 3) << 1) | 1;
    let b2 =
        ((bitrate_index & 0x0F) << 4) | ((sample_rate_index & 3) << 2) | (u8::from(padding) << 1);
    let b3 = 0x00;
    let header = Mp3FrameHeader::parse(&[b0, b1, b2, b3]).expect("fixture header is valid");
    let mut frame = vec![0u8; header.frame_len];
    frame[..4].copy_from_slice(&[b0, b1, b2, b3]);
    let payload = deterministic_payload(bitrate_index.wrapping_add(3), header.frame_len - 4);
    frame[4..].copy_from_slice(&payload);
    frame
}

pub(super) fn mp3_frame_128k(padding: bool) -> Vec<u8> {
    mp3_frame(3, 1, 9, 0, padding)
}

pub(super) fn mp3_frame_192k(padding: bool) -> Vec<u8> {
    mp3_frame(3, 1, 11, 0, padding)
}

pub(super) fn mp3_frames(count: usize, bitrate_index: u8) -> Vec<u8> {
    let mut bytes = Vec::new();
    for index in 0..count {
        let frame = if bitrate_index == 9 {
            mp3_frame(3, 1, 9, 0, index % 3 == 1)
        } else {
            let alternate = if index % 2 == 0 { 11 } else { 9 };
            mp3_frame(3, 1, alternate, 0, index % 3 == 1)
        };
        bytes.extend_from_slice(&frame);
    }
    bytes
}

pub(super) fn mp3_stream_128k(frames: usize) -> Vec<u8> {
    mp3_frames(frames, 9)
}

pub(super) fn adts_frame_with(
    sample_rate_index: u8,
    profile_field: u8,
    channel_configuration: u8,
    payload_len: usize,
) -> Vec<u8> {
    let frame_len = 7 + payload_len;
    assert!(frame_len <= 8191);
    assert!(profile_field <= 3);
    assert!(channel_configuration <= 7);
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

pub(super) fn adts_frame(sample_rate_index: u8, payload_len: usize) -> Vec<u8> {
    adts_frame_with(sample_rate_index, 1, 2, payload_len)
}

pub(super) fn adts_stream(sample_rate_index: u8, frames: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    for index in 0..frames {
        let frame = adts_frame(sample_rate_index, 60 + (index % 5));
        bytes.extend_from_slice(&frame);
    }
    bytes
}

pub(super) fn ogg_page(
    serial: u32,
    sequence: u32,
    flags: u8,
    granule: i64,
    packets: &[&[u8]],
) -> Vec<u8> {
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
        &mut out, serial, sequence, flags, granule, &segments, &payload,
    )
    .expect("fixture page is valid");
    out
}

pub(super) fn vorbis_audio_packet(mode: u8, mode_bits: u8, payload_len: usize) -> Vec<u8> {
    assert!(mode_bits <= 7);
    let mut packet = vec![0u8; payload_len.max(2)];
    packet[0] = mode << 1;
    deterministic_payload(mode.wrapping_add(11), packet.len() - 1)
        .into_iter()
        .enumerate()
        .for_each(|(index, byte)| packet[index + 1] = byte);
    packet
}

pub(super) fn opus_audio_packet(config: u8, code: u8, payload_len: usize) -> Vec<u8> {
    let mut packet = vec![0u8; payload_len + 1];
    packet[0] = (config << 3) | (code & 0x03);
    let payload = deterministic_payload(config.wrapping_add(17), payload_len);
    packet[1..].copy_from_slice(&payload);
    packet
}
