//! Unit tests for large-packet continuation and header-page construction in the Ogg writer.

use super::ogg_tests::{fixture_packets, parse_headers};
use super::*;
use crate::recording::fixtures::{OPUS_HEADERS, VORBIS_HEADERS, opus_audio_packet};

#[test]
fn writer_splits_large_packet_with_continuation_and_relative_granule() {
    let (_demux, headers) = parse_headers(OPUS_HEADERS, DetectedFormat::OggOpus);
    let mut writer = OggTrackWriter::new(&headers, 1000);
    let packet = vec![0x5Au8; 65_100];
    let mut output = Vec::new();
    writer.add_packet(&packet, 960, &mut output).unwrap();
    assert!(output.is_empty());
    let mut tail = Vec::new();
    writer.finish(&mut tail).unwrap();
    assert!(output.is_empty());
    assert!(!tail.is_empty());
    let mut offset = 0usize;
    let mut pages = Vec::new();
    while offset < tail.len() {
        let info = inspect_page(&tail[offset..]).unwrap().unwrap();
        pages.push(info);
        offset += info.len;
    }
    assert_eq!(offset, tail.len());
    assert_eq!(pages.len(), 2);
    assert_eq!(pages[0].sequence, 2);
    assert_eq!(pages[0].flags & OGG_FLAG_CONTINUED, 0);
    assert_eq!(pages[0].granule_position, -1);
    assert_eq!(pages[1].sequence, 3);
    assert_eq!(pages[1].flags & OGG_FLAG_CONTINUED, OGG_FLAG_CONTINUED);
    assert_eq!(pages[1].flags & OGG_FLAG_EOS, OGG_FLAG_EOS);
    assert_eq!(pages[1].granule_position, 312 + 960);
    let payload0_len = pages[0].len - (27 + usize::from(pages[0].segment_count));
    let payload1_len = pages[1].len - (27 + usize::from(pages[1].segment_count));
    assert_eq!(payload0_len + payload1_len, packet.len());

    let (header_pages, page_count) = build_header_pages(
        99,
        &[
            b"\x01vorbis".to_vec(),
            b"\x03vorbis".to_vec(),
            b"\x05vorbis".to_vec(),
        ],
    )
    .unwrap();
    assert_eq!(page_count, 2);
    let first = inspect_page(&header_pages).unwrap().unwrap();
    assert_eq!(first.sequence, 0);
    assert_eq!(first.flags, OGG_FLAG_BOS);
    assert_eq!(first.granule_position, 0);
    let second = inspect_page(&header_pages[first.len..]).unwrap().unwrap();
    assert_eq!(second.sequence, 1);
    assert_eq!(second.granule_position, 0);
}

#[test]
fn writer_clamps_flush_interval_and_defaults_to_250ms() {
    assert_eq!(DEFAULT_OGG_PAGE_FLUSH_MS, 250);
    assert_eq!(MIN_OGG_PAGE_FLUSH_MS, 10);
    assert_eq!(MAX_OGG_PAGE_FLUSH_MS, 1000);
    let (_demux, headers) = parse_headers(OPUS_HEADERS, DetectedFormat::OggOpus);
    let packet = opus_audio_packet(31, 0, 20);

    // flush_ms=0 clamps to 10 ms -> 480 samples; 240-sample packets flush every two packets.
    let mut clamped_low = OggTrackWriter::new(&headers, 0);
    let mut output = Vec::new();
    clamped_low.add_packet(&packet, 240, &mut output).unwrap();
    clamped_low.add_packet(&packet, 240, &mut output).unwrap();
    assert!(output.is_empty(), "second packet completes held page only");
    clamped_low.add_packet(&packet, 240, &mut output).unwrap();
    assert!(!output.is_empty());

    // flush_ms=5000 clamps to 1000 ms -> 48000 samples; 200 packets complete the page.
    let mut clamped_high = OggTrackWriter::new(&headers, 5000);
    let mut output = Vec::new();
    for _ in 0..200 {
        clamped_high.add_packet(&packet, 240, &mut output).unwrap();
    }
    assert!(output.is_empty());
    clamped_high.add_packet(&packet, 240, &mut output).unwrap();
    assert!(!output.is_empty());

    // Default 250 ms is 12000 samples; 50 packets of 240 samples cross it on the 50th.
    let mut default = OggTrackWriter::new(&headers, DEFAULT_OGG_PAGE_FLUSH_MS);
    let mut output = Vec::new();
    for _ in 0..49 {
        default.add_packet(&packet, 240, &mut output).unwrap();
    }
    assert!(output.is_empty());
    default.add_packet(&packet, 240, &mut output).unwrap();
    default.add_packet(&packet, 240, &mut output).unwrap();
    assert!(!output.is_empty());
}

#[test]
fn writer_enforces_pending_byte_and_packet_limits() {
    let (_demux, headers) = parse_headers(VORBIS_HEADERS, DetectedFormat::OggVorbis);
    let mut writer = OggTrackWriter::new(&headers, MAX_OGG_PAGE_FLUSH_MS);
    let big = vec![0x5Au8; 65_000];
    let mut output = Vec::new();
    let mut added = 0usize;
    loop {
        match writer.add_packet(&big, 1, &mut output) {
            Ok(()) => added += 1,
            Err(error) => {
                assert_eq!(error, AudioError::BufferOverflow);
                break;
            }
        }
        assert!(added <= MAX_OGG_WRITER_PENDING_PACKETS);
        assert!(
            added * big.len() <= MAX_OGG_WRITER_PENDING_BYTES,
            "buffered bytes must stay bounded"
        );
    }
    assert!((2..10).contains(&added));

    let mut packet_count = OggTrackWriter::new(&headers, MAX_OGG_PAGE_FLUSH_MS);
    let mut output = Vec::new();
    for _ in 0..MAX_OGG_WRITER_PENDING_PACKETS {
        packet_count
            .add_packet(&[0u8], 0, &mut output)
            .expect("packet count up to the limit fits");
    }
    assert_eq!(
        packet_count.add_packet(&[0u8], 0, &mut output),
        Err(AudioError::BufferOverflow)
    );
}

#[test]
fn writer_bounds_flush_threshold_even_for_malformed_manual_header_rates() {
    let headers = OggHeaders {
        serial: 9,
        codec: OggCodec::Vorbis(VorbisInfo {
            channels: 2,
            sample_rate: u32::MAX,
            block_size_0: 256,
            block_size_1: 256,
            modes: vec![false],
            mode_bits: 0,
        }),
        header_bytes: Vec::new(),
        header_page_count: 2,
    };
    let mut writer = OggTrackWriter::new(&headers, MAX_OGG_PAGE_FLUSH_MS);
    let mut output = Vec::new();
    writer.add_packet(&[1u8; 10], 192_000, &mut output).unwrap();
    assert!(output.is_empty());
    writer.add_packet(&[2u8; 10], 1, &mut output).unwrap();
    assert!(!output.is_empty(), "flush threshold must be capped");
}

#[test]
fn header_pages_require_bounded_single_page_identification_and_split_continuations() {
    assert!(build_header_pages(1, &[vec![0u8; 30], vec![0u8; 64]]).is_ok());
    assert_eq!(
        build_header_pages(1, &[vec![0u8; 30]]),
        Err(AudioError::InvalidStream)
    );
    // First packet must fit in one BOS page (max 65024 payload bytes).
    let too_big_first = vec![0u8; 65_025];
    assert_eq!(
        build_header_pages(1, &[too_big_first, vec![0u8; 1]]),
        Err(AudioError::InvalidStream)
    );
    assert_eq!(
        build_header_pages(1, &[vec![0u8; 30], vec![0u8; 65_510]]),
        Err(AudioError::BufferOverflow)
    );

    let first = vec![0x11u8; 30];
    let huge_comment = vec![0x22u8; 65_100];
    let (bytes, page_count) =
        build_header_pages(7, &[first.clone(), huge_comment.clone()]).unwrap();
    assert_eq!(page_count, 3);
    let mut pages = Vec::new();
    let mut offset = 0usize;
    while offset < bytes.len() {
        let info = inspect_page(&bytes[offset..]).unwrap().unwrap();
        pages.push((info, offset));
        offset += info.len;
    }
    assert_eq!(offset, bytes.len());
    assert_eq!(pages.len(), 3);
    assert_eq!(pages[0].0.serial, 7);
    assert_eq!(pages[0].0.sequence, 0);
    assert_eq!(pages[0].0.flags, OGG_FLAG_BOS);
    assert_eq!(pages[0].0.granule_position, 0);
    assert_eq!(
        pages[0].0.len - (27 + usize::from(pages[0].0.segment_count)),
        first.len()
    );
    assert_eq!(pages[1].0.sequence, 1);
    assert_eq!(pages[1].0.flags & OGG_FLAG_CONTINUED, 0);
    assert_eq!(pages[1].0.granule_position, 0);
    assert_eq!(pages[2].0.sequence, 2);
    assert_eq!(pages[2].0.flags & OGG_FLAG_CONTINUED, OGG_FLAG_CONTINUED);
    assert_eq!(pages[2].0.granule_position, 0);
    let first_page_len = pages[0].0.len;
    let payload1 = pages[1].0.len - (27 + usize::from(pages[1].0.segment_count));
    let payload2 = pages[2].0.len - (27 + usize::from(pages[2].0.segment_count));
    assert_eq!(payload1 + payload2, huge_comment.len());
    let page2_start = first_page_len + pages[1].0.len;
    assert_eq!(
        bytes[page2_start + 27 + usize::from(pages[2].0.segment_count)],
        0x22
    );
}

#[test]
fn opus_header_continuation_pages_use_minus_one_until_tags_complete() {
    let (serial, packets) = fixture_packets(OPUS_HEADERS);
    let head = packets[0].clone();
    let mut tags = vec![0u8; 65_100];
    tags[..8].copy_from_slice(b"OpusTags");
    let (header_bytes, page_count) = build_header_pages(serial, &[head, tags]).unwrap();
    assert_eq!(page_count, 3);
    let mut pages = Vec::new();
    let mut offset = 0usize;
    while offset < header_bytes.len() {
        let info = inspect_page(&header_bytes[offset..]).unwrap().unwrap();
        pages.push(info);
        offset += info.len;
    }
    assert_eq!(offset, header_bytes.len());
    assert_eq!(pages.len(), 3);
    assert_eq!(
        (pages[0].sequence, pages[0].flags, pages[0].granule_position),
        (0, OGG_FLAG_BOS, 0)
    );
    assert_eq!(pages[1].sequence, 1);
    assert_eq!(pages[1].flags & OGG_FLAG_CONTINUED, 0);
    assert_eq!(pages[1].granule_position, -1);
    assert_eq!(pages[2].sequence, 2);
    assert_eq!(pages[2].flags & OGG_FLAG_CONTINUED, OGG_FLAG_CONTINUED);
    assert_eq!(pages[2].granule_position, 0);

    let (_demux, fixture_headers) = parse_headers(OPUS_HEADERS, DetectedFormat::OggOpus);
    let combined = OggHeaders {
        serial,
        codec: fixture_headers.codec.clone(),
        header_bytes: header_bytes.clone(),
        header_page_count: page_count,
    };
    let mut writer = OggTrackWriter::new(&combined, DEFAULT_OGG_PAGE_FLUSH_MS);
    let audio_packet = opus_audio_packet(31, 0, 20);
    let mut audio = Vec::new();
    writer.add_packet(&audio_packet, 960, &mut audio).unwrap();
    writer.finish(&mut audio).unwrap();
    let mut whole = header_bytes;
    whole.extend_from_slice(&audio);
    let all_pages = parse_pages_for_test(&whole);
    assert_eq!(all_pages.len(), 4);
    let sequences: Vec<u32> = all_pages.iter().map(|page| page.sequence).collect();
    assert_eq!(sequences, vec![0, 1, 2, 3]);
    assert_eq!(all_pages[0].flags & OGG_FLAG_BOS, OGG_FLAG_BOS);
    assert!(
        all_pages[1..]
            .iter()
            .all(|page| page.flags & OGG_FLAG_BOS == 0)
    );
    assert_eq!(all_pages[3].granule_position, 312 + 960);
    assert_eq!(all_pages[3].flags & OGG_FLAG_EOS, OGG_FLAG_EOS);
}

fn parse_pages_for_test(bytes: &[u8]) -> Vec<OggPageInfo> {
    let mut pages = Vec::new();
    let mut offset = 0usize;
    while offset < bytes.len() {
        let info = inspect_page(&bytes[offset..]).unwrap().unwrap();
        pages.push(info);
        offset += info.len;
    }
    assert_eq!(offset, bytes.len());
    pages
}
