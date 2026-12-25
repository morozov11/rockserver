//! Unit tests for stream sniffing, MP3, and AAC-ADTS framing.

use super::*;
use crate::recording::fixtures::{
    OPUS_HEADERS, VORBIS_HEADERS, adts_frame, adts_frame_with, adts_stream, mp3_frame,
    mp3_frame_128k, mp3_frame_192k, mp3_stream_128k,
};

#[test]
fn sniffs_mp3_chain_at_start_and_after_leading_junk() {
    let stream = mp3_stream_128k(4);
    assert_eq!(
        sniff_stream(&stream, false),
        SniffResult::Detected {
            format: DetectedFormat::Mp3,
            codec_start: 0,
        }
    );
    let mut shifted = vec![0x11, 0x22, 0x33];
    shifted.extend_from_slice(&stream);
    assert_eq!(
        sniff_stream(&shifted, false),
        SniffResult::Detected {
            format: DetectedFormat::Mp3,
            codec_start: 3,
        }
    );
    let partial = &stream[..mp3_frame_128k(false).len() + 4];
    assert_eq!(sniff_stream(partial, false), SniffResult::NeedMore);
}

#[test]
fn sniffs_adts_44_1_and_48_khz_chains() {
    for sample_rate_index in [4u8, 3u8] {
        let stream = adts_stream(sample_rate_index, 3);
        assert_eq!(
            sniff_stream(&stream, false),
            SniffResult::Detected {
                format: DetectedFormat::Aac,
                codec_start: 0,
            }
        );
    }
    let frame = adts_frame(4, 50);
    assert_eq!(sniff_stream(&frame, false), SniffResult::NeedMore);
    assert_eq!(sniff_stream(&frame, true), SniffResult::Unsupported);
}

#[test]
fn sniffs_ogg_codes_and_missing_headers_prioritizing_ogg() {
    assert_eq!(
        sniff_stream(VORBIS_HEADERS, false),
        SniffResult::Detected {
            format: DetectedFormat::OggVorbis,
            codec_start: 0,
        }
    );
    assert_eq!(
        sniff_stream(OPUS_HEADERS, false),
        SniffResult::Detected {
            format: DetectedFormat::OggOpus,
            codec_start: 0,
        }
    );
    // Ogg bytes contain 0xFFF-like sequences; the sniffer must not misclassify them as ADTS.
    assert!(matches!(
        sniff_stream(VORBIS_HEADERS, false),
        SniffResult::Detected {
            format: DetectedFormat::OggVorbis,
            ..
        }
    ));
    let first_page_len = inspect_page(VORBIS_HEADERS)
        .expect("header page valid")
        .expect("header page complete")
        .len;
    assert_eq!(
        sniff_stream(&VORBIS_HEADERS[first_page_len..], false),
        SniffResult::OggHeadersMissing
    );
    assert_eq!(sniff_stream(b"Ogg", false), SniffResult::NeedMore);
    assert_eq!(sniff_stream(b"OggS", true), SniffResult::Invalid);
}

#[test]
fn sniffs_hls_and_rejects_garbage_or_known_containers() {
    assert_eq!(
        sniff_stream(b"#EXTM3U\n#EXT-X-VERSION:3\n", false),
        SniffResult::Hls
    );
    assert_eq!(sniff_stream(b"  #EXTM3U\n", false), SniffResult::Hls);
    assert_eq!(
        sniff_stream(b"<html>error</html>", false),
        SniffResult::Unsupported
    );
    assert_eq!(
        sniff_stream(b"fLaC\x00\x00\x00\x22", false),
        SniffResult::Unsupported
    );
    assert_eq!(
        sniff_stream(b"\x00\x00\x00\x18ftypM4A ", false),
        SniffResult::Unsupported
    );
    let garbage = vec![0x5Au8; 40 * 1024];
    assert_eq!(sniff_stream(&garbage, false), SniffResult::Unsupported);
    assert_eq!(sniff_stream(&[0x41; 32], true), SniffResult::Unsupported);
}

#[test]
fn sniffer_is_panic_free_on_truncated_and_random_inputs() {
    let mut state = 0x1234_5678u32;
    for len in 0..192usize {
        let mut bytes = vec![0u8; len];
        for byte in &mut bytes {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *byte = (state >> 24) as u8;
        }
        let _ = sniff_stream(&bytes, false);
        let _ = sniff_stream(&bytes, true);
        let _ = Mp3FrameHeader::parse(&bytes);
        let _ = AdtsFrameHeader::parse(&bytes);
    }
    for cut in 0..VORBIS_HEADERS.len().min(64) {
        let _ = sniff_stream(&VORBIS_HEADERS[..cut], false);
        let _ = inspect_page(&VORBIS_HEADERS[..cut]);
    }
}

#[test]
fn parses_mp3_mpeg_versions_layers_and_padding() {
    let mpeg1_l3 = Mp3FrameHeader::parse(&mp3_frame_128k(false)).unwrap();
    assert_eq!(mpeg1_l3.version, Mp3Version::Mpeg1);
    assert_eq!(mpeg1_l3.layer, Mp3Layer::Layer3);
    assert_eq!(mpeg1_l3.bitrate_bps, 128_000);
    assert_eq!(mpeg1_l3.sample_rate, 44_100);
    assert_eq!(mpeg1_l3.samples_per_frame, 1152);
    assert_eq!(mpeg1_l3.frame_len, 417);
    let padded = Mp3FrameHeader::parse(&mp3_frame_128k(true)).unwrap();
    assert_eq!(padded.frame_len, 418);
    let mpeg1_l3_192 = Mp3FrameHeader::parse(&mp3_frame_192k(false)).unwrap();
    assert_eq!(mpeg1_l3_192.frame_len, 626);

    // MPEG-2 Layer III: version bits 2, layer bits 1, 64 kbps index 8, 22.05 kHz index 0.
    let mpeg2_l3 = Mp3FrameHeader::parse(&mp3_frame(2, 1, 8, 0, false)).unwrap();
    assert_eq!(mpeg2_l3.version, Mp3Version::Mpeg2);
    assert_eq!(mpeg2_l3.sample_rate, 22_050);
    assert_eq!(mpeg2_l3.samples_per_frame, 576);
    assert_eq!(mpeg2_l3.frame_len, 208);

    // MPEG-2.5 Layer III: version bits 0, 8 kbps index 1, 8 kHz index 2.
    let mpeg25 = Mp3FrameHeader::parse(&mp3_frame(0, 1, 1, 2, false)).unwrap();
    assert_eq!(mpeg25.version, Mp3Version::Mpeg25);
    assert_eq!(mpeg25.sample_rate, 8_000);
    assert_eq!(mpeg25.frame_len, 72);

    // MPEG-1 Layer II (layer bits 2): 128 kbps index 8, 44.1 kHz.
    let layer2 = Mp3FrameHeader::parse(&mp3_frame(3, 2, 8, 0, false)).unwrap();
    assert_eq!(layer2.layer, Mp3Layer::Layer2);
    assert_eq!(layer2.samples_per_frame, 1152);
    assert_eq!(layer2.frame_len, 417);

    // MPEG-1 Layer I (layer bits 3): 128 kbps index 4, 44.1 kHz.
    let layer1 = Mp3FrameHeader::parse(&mp3_frame(3, 3, 4, 0, false)).unwrap();
    assert_eq!(layer1.layer, Mp3Layer::Layer1);
    assert_eq!(layer1.samples_per_frame, 384);
    assert_eq!(layer1.frame_len, 136);

    assert!(Mp3FrameHeader::parse(&[0xFF, 0xFB, 0x00, 0x00]).is_none());
    assert!(Mp3FrameHeader::parse(&[0xFF, 0xFB, 0xF0, 0x00]).is_none());
    assert!(Mp3FrameHeader::parse(&[0xFF, 0xEF, 0x90, 0x00]).is_none());
}

#[test]
fn mp3_parser_cuts_frames_across_chunks_and_rejects_corruption() {
    let stream = mp3_stream_128k(5);
    let mut parser = Mp3FrameParser::new(100);
    let mut frame = Vec::new();
    let mut starts = Vec::new();
    for chunk in stream.chunks(100) {
        parser.push(chunk).unwrap();
        while let Some(unit) = parser.take_frame(&mut frame).unwrap() {
            assert_eq!(frame.len(), unit.header.frame_len);
            starts.push(unit.start_offset);
        }
    }
    assert_eq!(starts.len(), 5);
    assert_eq!(starts[0], 100);
    assert_eq!(parser.frontier(), 100 + stream.len() as u64);
    assert!(parser.take_frame(&mut frame).unwrap().is_none());

    let mut good = mp3_frame_128k(false);
    good.extend_from_slice(&[0, 0, 0, 0]);
    let mut broken = Mp3FrameParser::new(0);
    broken.push(&good).unwrap();
    assert!(broken.take_frame(&mut frame).unwrap().is_some());
    assert_eq!(
        broken.take_frame(&mut frame),
        Err(AudioError::InvalidStream)
    );
}

#[test]
fn parses_adts_headers_and_cuts_frames() {
    let frame_44 = adts_frame(4, 100);
    let header = AdtsFrameHeader::parse(&frame_44).unwrap();
    assert_eq!(header.sample_rate, 44_100);
    assert_eq!(header.profile, 2);
    assert_eq!(header.channel_configuration, 2);
    assert_eq!(header.frame_len, 107);
    assert_eq!(header.header_len, 7);
    assert_eq!(header.samples, 1024);

    let frame_48 = adts_frame(3, 20);
    assert_eq!(
        AdtsFrameHeader::parse(&frame_48).unwrap().sample_rate,
        48_000
    );

    let mut with_crc = frame_44.clone();
    with_crc[1] &= !1;
    let crc_header = AdtsFrameHeader::parse(&with_crc).unwrap();
    assert_eq!(crc_header.header_len, 9);
    assert_eq!(crc_header.frame_len, 107);

    let mut multi_block = adts_frame(4, 40);
    multi_block[6] |= 2;
    assert_eq!(AdtsFrameHeader::parse(&multi_block).unwrap().samples, 3072);

    let stream = adts_stream(4, 5);
    let mut parser = AdtsFrameParser::new(5);
    let mut frame = Vec::new();
    let mut count = 0usize;
    let mut expected_start = 5u64;
    for chunk in stream.chunks(33) {
        parser.push(chunk).unwrap();
        while let Some(unit) = parser.take_frame(&mut frame).unwrap() {
            assert_eq!(unit.start_offset, expected_start);
            expected_start = unit.end_offset;
            count += 1;
        }
    }
    assert_eq!(count, 5);
    assert_eq!(parser.frontier(), 5 + stream.len() as u64);

    let mut bad = AdtsFrameParser::new(0);
    bad.push(&[0xFF, 0xF1, 0x50, 0x80, 0x00]).unwrap();
    bad.push(&[0x00, 0xFC, 0, 0]).unwrap();
    assert_eq!(bad.take_frame(&mut frame), Err(AudioError::InvalidStream));
}

#[test]
fn parsers_reject_midstream_codec_parameter_changes_but_allow_vbr_and_padding() {
    let mut vbr = Vec::new();
    for index in 0..6 {
        let bitrate_index = if index % 2 == 0 { 9 } else { 11 };
        vbr.extend_from_slice(&mp3_frame(3, 1, bitrate_index, 0, index % 2 == 0));
    }
    let mut parser = Mp3FrameParser::new(0);
    parser.push(&vbr).unwrap();
    let mut frame = Vec::new();
    let mut count = 0;
    while parser.take_frame(&mut frame).unwrap().is_some() {
        count += 1;
    }
    assert_eq!(count, 6);

    for changed in [
        mp3_frame(3, 2, 8, 0, false), // MPEG-1 Layer II, same sample rate
        mp3_frame(2, 1, 8, 0, false), // MPEG-2 Layer III, different sample rate
    ] {
        let mut parser = Mp3FrameParser::new(0);
        parser.push(&mp3_stream_128k(2)).unwrap();
        parser.take_frame(&mut frame).unwrap().unwrap();
        parser.take_frame(&mut frame).unwrap().unwrap();
        parser.push(&changed).unwrap();
        let result = parser.take_frame(&mut frame);
        assert_eq!(result, Err(AudioError::InvalidStream));
    }

    let mut adts = AdtsFrameParser::new(0);
    adts.push(&adts_stream(4, 2)).unwrap();
    let mut frame = Vec::new();
    assert!(adts.take_frame(&mut frame).unwrap().is_some());
    assert!(adts.take_frame(&mut frame).unwrap().is_some());
    for changed in [
        adts_frame_with(4, 2, 2, 60), // different profile
        adts_frame_with(4, 1, 1, 60), // different channel configuration
        adts_frame_with(3, 1, 2, 60), // different sample rate
    ] {
        let mut parser = AdtsFrameParser::new(0);
        parser.push(&adts_stream(4, 2)).unwrap();
        parser.take_frame(&mut frame).unwrap().unwrap();
        parser.take_frame(&mut frame).unwrap().unwrap();
        parser.push(&changed).unwrap();
        assert_eq!(
            parser.take_frame(&mut frame),
            Err(AudioError::InvalidStream)
        );
    }
}
