//! Unit tests for Ogg pages/CRC, Vorbis setup, Opus TOC, demuxing, and standalone writing.

use std::sync::Arc;

use super::*;
use crate::recording::fixtures::{
    OPUS_HEADERS, VORBIS_HEADERS, ogg_page, opus_audio_packet, vorbis_audio_packet,
};

pub(super) fn parse_headers(bytes: &[u8], format: DetectedFormat) -> (OggDemuxer, Arc<OggHeaders>) {
    let mut demux = OggDemuxer::new(format, 0).unwrap();
    demux.push(bytes).unwrap();
    assert!(demux.next_audio_packet().unwrap().is_none());
    let headers = demux.headers().expect("headers parsed").clone();
    (demux, headers)
}

pub(super) fn page_packets(page: &[u8]) -> Vec<Vec<u8>> {
    let info = inspect_page(page)
        .expect("valid page")
        .expect("complete page");
    let header_end = 27 + usize::from(info.segment_count);
    let payload = &page[header_end..info.len];
    let mut packets = Vec::new();
    let mut current = Vec::new();
    let mut pos = 0usize;
    for &segment in &page[27..header_end] {
        let len = usize::from(segment);
        current.extend_from_slice(&payload[pos..pos + len]);
        pos += len;
        if len < 255 {
            packets.push(std::mem::take(&mut current));
        }
    }
    packets
}

pub(super) fn fixture_packets(fixture: &[u8]) -> (u32, Vec<Vec<u8>>) {
    let first = inspect_page(fixture).unwrap().unwrap();
    let mut packets = page_packets(&fixture[..first.len]);
    packets.extend(page_packets(&fixture[first.len..]));
    (first.serial, packets)
}

#[test]
fn page_crc_roundtrip_truncation_and_corruption() {
    let page = ogg_page(7, 0, OGG_FLAG_BOS, 0, &[b"hello"]);
    let info = inspect_page(&page).unwrap().unwrap();
    assert!(info.is_bos());
    assert_eq!(info.serial, 7);
    assert_eq!(info.sequence, 0);
    assert_eq!(info.len, page.len());
    for cut in 0..page.len() {
        assert_eq!(inspect_page(&page[..cut]).unwrap(), None);
    }
    let mut bad_crc = page.clone();
    bad_crc[27] ^= 1;
    assert_eq!(inspect_page(&bad_crc), Err(AudioError::InvalidStream));
    let mut bad_version = page.clone();
    bad_version[4] = 1;
    assert_eq!(inspect_page(&bad_version), Err(AudioError::InvalidStream));
    let mut bad_magic = page.clone();
    bad_magic[0] = b'X';
    assert_eq!(inspect_page(&bad_magic), Err(AudioError::InvalidStream));
    assert_eq!(inspect_page(b"O"), Ok(None));
}

#[test]
fn vorbis_fixture_setup_parses_and_reads_blocksizes() {
    let (_demux, headers) = parse_headers(VORBIS_HEADERS, DetectedFormat::OggVorbis);
    let OggCodec::Vorbis(info) = &headers.codec else {
        panic!("expected vorbis headers");
    };
    assert_eq!(info.channels, 2);
    assert_eq!(info.sample_rate, 44_100);
    assert_eq!(info.block_size_0, 256);
    assert_eq!(info.block_size_1, 2048);
    assert_eq!(info.modes, vec![false, true]);
    assert_eq!(info.mode_bits, 1);
    assert_eq!(info.packet_blocksize(&[0x00, 1, 2]).unwrap(), 256);
    assert_eq!(info.packet_blocksize(&[0x02, 1, 2]).unwrap(), 2048);
    assert_eq!(
        info.packet_blocksize(&[0x01, 1, 2]),
        Err(AudioError::InvalidStream)
    );
    assert_eq!(info.packet_blocksize(&[]), Err(AudioError::InvalidStream));
    assert_eq!(headers.header_page_count, 2);
    assert_eq!(headers.header_bytes.len(), 4306);

    let (_, packets) = fixture_packets(VORBIS_HEADERS);
    assert_eq!(packets.len(), 3);
    assert!(VorbisInfo::parse(&packets[0], &packets[2][..100]).is_err());
    assert!(VorbisInfo::parse(&packets[1], &packets[2]).is_err());
}

#[test]
fn opus_fixture_and_toc_durations() {
    let (_demux, headers) = parse_headers(OPUS_HEADERS, DetectedFormat::OggOpus);
    let OggCodec::Opus(info) = &headers.codec else {
        panic!("expected opus headers");
    };
    assert_eq!(info.channels, 2);
    assert_eq!(info.pre_skip, 312);
    assert_eq!(info.input_sample_rate, 48_000);
    assert_eq!(headers.header_page_count, 2);
    assert_eq!(headers.header_bytes.len(), 136);

    assert_eq!(OpusInfo::parse(&[0u8; 19]), Err(AudioError::InvalidStream));
    let mut bad_version = [0u8; 19];
    bad_version[..8].copy_from_slice(b"OpusHead");
    bad_version[8] = 2;
    bad_version[9] = 2;
    assert_eq!(
        OpusInfo::parse(&bad_version),
        Err(AudioError::InvalidStream)
    );
    assert_eq!(
        validate_opus_tags(b"OpusTagX"),
        Err(AudioError::InvalidStream)
    );

    for config in 0..12u8 {
        let base = [480, 960, 1920, 2880][(config & 3) as usize];
        let packet = opus_audio_packet(config, 0, 10);
        assert_eq!(opus_packet_samples(&packet).unwrap(), base);
        let doubled = opus_audio_packet(config, 1, 10);
        assert_eq!(opus_packet_samples(&doubled).unwrap(), base * 2);
    }
    for config in 12..16u8 {
        let base = if config & 1 == 0 { 480 } else { 960 };
        assert_eq!(
            opus_packet_samples(&opus_audio_packet(config, 0, 4)).unwrap(),
            base
        );
    }
    for config in 16..32u8 {
        let base = [120, 240, 480, 960][(config & 3) as usize];
        assert_eq!(
            opus_packet_samples(&opus_audio_packet(config, 0, 4)).unwrap(),
            base
        );
    }
    assert_eq!(
        opus_packet_samples(&opus_audio_packet(28, 2, 10)),
        Err(AudioError::UnsupportedOpusPacket)
    );
    assert_eq!(
        opus_packet_samples(&opus_audio_packet(28, 3, 10)),
        Err(AudioError::UnsupportedOpusPacket)
    );
    assert_eq!(
        opus_packet_samples(&opus_audio_packet(28, 1, 9)),
        Err(AudioError::InvalidStream)
    );
    assert_eq!(
        opus_packet_samples(&opus_audio_packet(28, 0, 1276)),
        Err(AudioError::InvalidStream)
    );
    assert_eq!(opus_packet_samples(&[]), Err(AudioError::InvalidStream));
}

#[test]
fn demux_returns_audio_packets_with_offsets_and_rejects_continuity_errors() {
    let (_demux, headers) = parse_headers(VORBIS_HEADERS, DetectedFormat::OggVorbis);
    let serial = headers.serial;
    let packet = vorbis_audio_packet(0, 1, 40);
    let audio_page = ogg_page(serial, 2, 0, 144, &[&packet]);
    let mut stream = VORBIS_HEADERS.to_vec();
    stream.extend_from_slice(&audio_page);
    let mut demux = OggDemuxer::new(DetectedFormat::OggVorbis, 0).unwrap();
    demux.push(&stream).unwrap();
    let got = demux.next_audio_packet().unwrap().expect("audio packet");
    assert_eq!(got.data, packet);
    let expected_start = VORBIS_HEADERS.len() as u64 + 27 + 1;
    assert_eq!(got.start_offset, expected_start);
    assert_eq!(got.end_offset, expected_start + packet.len() as u64);
    assert!(demux.next_audio_packet().unwrap().is_none());

    for (sequence, page_serial) in [(3, serial), (2, serial.wrapping_add(1))] {
        let bad_page = ogg_page(page_serial, sequence, 0, 144, &[&packet]);
        let mut bad_stream = VORBIS_HEADERS.to_vec();
        bad_stream.extend_from_slice(&bad_page);
        let mut bad = OggDemuxer::new(DetectedFormat::OggVorbis, 0).unwrap();
        bad.push(&bad_stream).unwrap();
        assert_eq!(bad.next_audio_packet(), Err(AudioError::InvalidStream));
    }

    let mut corrupt = audio_page.clone();
    corrupt[30] ^= 0x40;
    let mut corrupt_stream = VORBIS_HEADERS.to_vec();
    corrupt_stream.extend_from_slice(&corrupt);
    let mut bad_crc = OggDemuxer::new(DetectedFormat::OggVorbis, 0).unwrap();
    bad_crc.push(&corrupt_stream).unwrap();
    assert_eq!(bad_crc.next_audio_packet(), Err(AudioError::InvalidStream));

    let wrong_continued = ogg_page(serial, 2, OGG_FLAG_CONTINUED, 144, &[&packet]);
    let mut continued_stream = VORBIS_HEADERS.to_vec();
    continued_stream.extend_from_slice(&wrong_continued);
    let mut bad_cont = OggDemuxer::new(DetectedFormat::OggVorbis, 0).unwrap();
    bad_cont.push(&continued_stream).unwrap();
    assert_eq!(bad_cont.next_audio_packet(), Err(AudioError::InvalidStream));
}

#[test]
fn demux_assembles_packet_across_pages_and_enforces_limits() {
    let (_demux, headers) = parse_headers(VORBIS_HEADERS, DetectedFormat::OggVorbis);
    let serial = headers.serial;
    let packet = vec![0xABu8; 65_075];
    let mut stream = VORBIS_HEADERS.to_vec();
    let mut page1 = Vec::new();
    write_ogg_page(
        &mut page1,
        serial,
        2,
        0,
        -1,
        &[255u8; 255],
        &packet[..65_025],
    )
    .unwrap();
    let mut page2 = Vec::new();
    write_ogg_page(
        &mut page2,
        serial,
        3,
        OGG_FLAG_CONTINUED | OGG_FLAG_EOS,
        960,
        &[50],
        &packet[65_025..],
    )
    .unwrap();
    stream.extend_from_slice(&page1);
    stream.extend_from_slice(&page2);
    let mut demux = OggDemuxer::new(DetectedFormat::OggVorbis, 0).unwrap();
    demux.push(&stream).unwrap();
    let got = demux.next_audio_packet().unwrap().expect("complete packet");
    assert_eq!(got.data, packet);
    assert_eq!(got.start_offset, VORBIS_HEADERS.len() as u64 + 27 + 255);
    // The absolute end offset includes the second page's 28-byte header/segment gap.
    assert_eq!(got.end_offset - got.start_offset, packet.len() as u64 + 28);

    let oversized = vec![0xCDu8; 65_537];
    let mut page1 = Vec::new();
    write_ogg_page(
        &mut page1,
        serial,
        2,
        0,
        -1,
        &[255u8; 255],
        &oversized[..65_025],
    )
    .unwrap();
    let mut page2 = Vec::new();
    write_ogg_page(
        &mut page2,
        serial,
        3,
        OGG_FLAG_CONTINUED | OGG_FLAG_EOS,
        0,
        &[255, 255, 2],
        &oversized[65_025..],
    )
    .unwrap();
    let mut big_stream = VORBIS_HEADERS.to_vec();
    big_stream.extend_from_slice(&page1);
    big_stream.extend_from_slice(&page2);
    let mut big = OggDemuxer::new(DetectedFormat::OggVorbis, 0).unwrap();
    big.push(&big_stream).unwrap();
    assert_eq!(big.next_audio_packet(), Err(AudioError::BufferOverflow));
}

#[test]
fn demux_missing_or_invalid_headers_and_header_cache_limit() {
    let (serial, packets) = fixture_packets(VORBIS_HEADERS);

    let page0 = ogg_page(serial, 0, OGG_FLAG_BOS, 0, &[&packets[0]]);
    let mut bad_page1_packets = packets.clone();
    bad_page1_packets[2].truncate(100);
    let page1 = ogg_page(
        serial,
        1,
        0,
        0,
        &[&bad_page1_packets[1], &bad_page1_packets[2]],
    );
    let mut bad_setup = Vec::new();
    bad_setup.extend_from_slice(&page0);
    bad_setup.extend_from_slice(&page1);
    let mut demux = OggDemuxer::new(DetectedFormat::OggVorbis, 0).unwrap();
    demux.push(&bad_setup).unwrap();
    assert_eq!(demux.next_audio_packet(), Err(AudioError::InvalidStream));

    let mut huge_id = vec![0u8; 600];
    huge_id[..7].copy_from_slice(b"\x01vorbis");
    let mut huge_comment = vec![0u8; 65_000];
    huge_comment[..7].copy_from_slice(b"\x03vorbis");
    let vendor_len = huge_comment.len() - 16;
    huge_comment[7..11].copy_from_slice(&(vendor_len as u32).to_le_bytes());
    huge_comment[11 + vendor_len..15 + vendor_len].copy_from_slice(&0u32.to_le_bytes());
    *huge_comment.last_mut().unwrap() = 1;
    let page0 = ogg_page(serial, 0, OGG_FLAG_BOS, 0, &[&huge_id]);
    let page1 = ogg_page(serial, 1, 0, 0, &[&huge_comment]);
    let mut huge = Vec::new();
    huge.extend_from_slice(&page0);
    huge.extend_from_slice(&page1);
    let mut demux = OggDemuxer::new(DetectedFormat::OggVorbis, 0).unwrap();
    demux.push(&huge).unwrap();
    assert_eq!(demux.next_audio_packet(), Err(AudioError::BufferOverflow));

    let mut midstream = OggDemuxer::new(DetectedFormat::OggVorbis, 0).unwrap();
    let audio_page = ogg_page(serial, 5, 0, 0, &[b"packet"]);
    midstream.push(&audio_page).unwrap();
    assert_eq!(
        midstream.next_audio_packet(),
        Err(AudioError::OggHeadersMissing)
    );
}

#[test]
fn writer_flushes_held_pages_without_eos_and_sets_eos_only_on_finish() {
    let (_demux, headers) = parse_headers(VORBIS_HEADERS, DetectedFormat::OggVorbis);
    let headers = headers.as_ref();
    let mut writer = OggTrackWriter::new(headers, 20);
    let mut output = Vec::new();
    for index in 0..4u32 {
        writer
            .add_packet(&vorbis_audio_packet(0, 1, 20), 2048, &mut output)
            .unwrap();
        if index == 0 {
            assert!(
                output.is_empty(),
                "first page is held until next page starts"
            );
        }
    }
    let mut offset = 0usize;
    let mut sequences = Vec::new();
    let mut flags = Vec::new();
    while offset < output.len() {
        let info = inspect_page(&output[offset..]).unwrap().unwrap();
        sequences.push(info.sequence);
        flags.push(info.flags);
        assert_eq!(info.flags & OGG_FLAG_EOS, 0);
        offset += info.len;
    }
    assert_eq!(offset, output.len());
    assert!(!sequences.is_empty());
    assert_eq!(sequences[0], headers.header_page_count);
    for pair in sequences.windows(2) {
        assert_eq!(pair[1], pair[0] + 1);
    }

    let mut tail = Vec::new();
    writer.finish(&mut tail).unwrap();
    let last = inspect_page(&tail).unwrap().unwrap();
    assert_eq!(last.flags & OGG_FLAG_EOS, OGG_FLAG_EOS);
    assert_eq!(last.sequence, *sequences.last().unwrap() + 1);
}
