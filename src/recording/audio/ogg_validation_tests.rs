//! Header-structure validation tests for OpusHead/OpusTags and Vorbis identification/comments.

use super::ogg_tests::{fixture_packets, parse_headers};
use super::*;
use crate::recording::fixtures::{OPUS_HEADERS, VORBIS_HEADERS, ogg_page};

fn opus_tags(vendor: &str, comments: &[&str]) -> Vec<u8> {
    let mut packet = b"OpusTags".to_vec();
    packet.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
    packet.extend_from_slice(vendor.as_bytes());
    packet.extend_from_slice(&(comments.len() as u32).to_le_bytes());
    for comment in comments {
        packet.extend_from_slice(&(comment.len() as u32).to_le_bytes());
        packet.extend_from_slice(comment.as_bytes());
    }
    packet
}

#[test]
fn opus_tags_validates_rfc_7845_lengths_and_utf8() {
    let (_, packets) = fixture_packets(OPUS_HEADERS);
    assert_eq!(validate_opus_tags(&packets[1]), Ok(()));
    assert_eq!(validate_opus_tags(&opus_tags("vendor", &[])), Ok(()));
    assert_eq!(
        validate_opus_tags(&opus_tags("vendor", &["A=1", "B=2"])),
        Ok(())
    );
    assert_eq!(
        validate_opus_tags(b"OpusTags"),
        Err(AudioError::InvalidStream)
    );
    let mut truncated_vendor = opus_tags("vendor", &[]);
    truncated_vendor.truncate(12);
    assert_eq!(
        validate_opus_tags(&truncated_vendor),
        Err(AudioError::InvalidStream)
    );
    let mut bad_count = opus_tags("vendor", &[]);
    let count_offset = 8 + 4 + "vendor".len();
    bad_count[count_offset..count_offset + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(
        validate_opus_tags(&bad_count),
        Err(AudioError::InvalidStream)
    );
    let mut trailing = opus_tags("vendor", &[]);
    trailing.extend_from_slice(b"\x00\x00binary-padding");
    assert_eq!(validate_opus_tags(&trailing), Ok(()));
    let mut bad_utf8 = b"OpusTags".to_vec();
    bad_utf8.extend_from_slice(&1u32.to_le_bytes());
    bad_utf8.push(0xFF);
    bad_utf8.extend_from_slice(&0u32.to_le_bytes());
    assert_eq!(
        validate_opus_tags(&bad_utf8),
        Err(AudioError::InvalidStream)
    );
    let mut bad_comment = b"OpusTags".to_vec();
    bad_comment.extend_from_slice(&0u32.to_le_bytes());
    bad_comment.extend_from_slice(&1u32.to_le_bytes());
    bad_comment.extend_from_slice(&5u32.to_le_bytes());
    bad_comment.extend_from_slice(b"abc");
    assert_eq!(
        validate_opus_tags(&bad_comment),
        Err(AudioError::InvalidStream)
    );
}

#[test]
fn opus_head_validates_family_zero_and_multichannel_tables() {
    let (_, packets) = fixture_packets(OPUS_HEADERS);
    assert_eq!(OpusInfo::parse(&packets[0]).unwrap().channels, 2);
    assert_eq!(OpusInfo::parse(&packets[0]).unwrap().pre_skip, 312);

    let mut extra_byte = packets[0].clone();
    extra_byte.push(0);
    assert_eq!(OpusInfo::parse(&extra_byte), Err(AudioError::InvalidStream));
    let mut three_channels = packets[0].clone();
    three_channels[9] = 3;
    assert_eq!(
        OpusInfo::parse(&three_channels),
        Err(AudioError::InvalidStream)
    );

    let mut family_one = packets[0].clone();
    family_one[9] = 2;
    family_one[18] = 1;
    family_one.extend_from_slice(&[2, 1, 1, 2]);
    assert_eq!(OpusInfo::parse(&family_one).unwrap().channels, 2);
    let mut max_valid_mapping = family_one.clone();
    *max_valid_mapping.last_mut().unwrap() = 2; // N+M=3, mapping < 3
    assert_eq!(OpusInfo::parse(&max_valid_mapping).unwrap().channels, 2);
    let mut silence_mapping = family_one.clone();
    *silence_mapping.last_mut().unwrap() = 255;
    assert_eq!(OpusInfo::parse(&silence_mapping).unwrap().channels, 2);
    let mut bad_mapping = family_one.clone();
    *bad_mapping.last_mut().unwrap() = 3; // mapping must be < N+M or 255
    assert_eq!(
        OpusInfo::parse(&bad_mapping),
        Err(AudioError::InvalidStream)
    );
    let mut bad_coupling = family_one.clone();
    bad_coupling[20] = 3;
    assert_eq!(
        OpusInfo::parse(&bad_coupling),
        Err(AudioError::InvalidStream)
    );
    let mut bad_stream_count = family_one.clone();
    bad_stream_count[19] = 0;
    assert_eq!(
        OpusInfo::parse(&bad_stream_count),
        Err(AudioError::InvalidStream)
    );
    let mut too_many_decoded_channels = packets[0].clone();
    too_many_decoded_channels[9] = 1;
    too_many_decoded_channels[18] = 1;
    too_many_decoded_channels.extend_from_slice(&[255, 1, 0]);
    assert_eq!(
        OpusInfo::parse(&too_many_decoded_channels),
        Err(AudioError::InvalidStream)
    );
    let mut family_one_too_many_channels = packets[0].clone();
    family_one_too_many_channels[9] = 9;
    family_one_too_many_channels[18] = 1;
    family_one_too_many_channels.extend_from_slice(&[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(
        OpusInfo::parse(&family_one_too_many_channels),
        Err(AudioError::InvalidStream)
    );
    let mut other_family = packets[0].clone();
    other_family[9] = 3;
    other_family[18] = 2;
    other_family.extend_from_slice(&[2, 1, 1, 255, 2]);
    assert_eq!(OpusInfo::parse(&other_family).unwrap().channels, 3);
    let mut other_family_too_short = other_family.clone();
    other_family_too_short.pop();
    assert_eq!(
        OpusInfo::parse(&other_family_too_short),
        Err(AudioError::InvalidStream)
    );
    family_one.push(0);
    assert_eq!(OpusInfo::parse(&family_one), Err(AudioError::InvalidStream));
}

#[test]
fn vorbis_identification_and_comment_validation() {
    let (serial, packets) = fixture_packets(VORBIS_HEADERS);
    assert_eq!(packets[0].len(), 30);
    assert_eq!(validate_vorbis_comment(&packets[1]), Ok(()));
    let mut comment = b"\x03vorbis".to_vec();
    comment.extend_from_slice(&0u32.to_le_bytes());
    comment.extend_from_slice(&0u32.to_le_bytes());
    comment.push(1);
    assert_eq!(validate_vorbis_comment(&comment), Ok(()));
    let mut bad_framing = packets[1].clone();
    *bad_framing.last_mut().unwrap() = 0;
    assert_eq!(
        validate_vorbis_comment(&bad_framing),
        Err(AudioError::InvalidStream)
    );
    let mut trailing = packets[1].clone();
    trailing.push(0);
    assert_eq!(
        validate_vorbis_comment(&trailing),
        Err(AudioError::InvalidStream)
    );
    let mut truncated = packets[1].clone();
    truncated.truncate(20);
    assert_eq!(
        validate_vorbis_comment(&truncated),
        Err(AudioError::InvalidStream)
    );
    let mut bad_count = comment.clone();
    bad_count[7 + 4..7 + 8].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(
        validate_vorbis_comment(&bad_count),
        Err(AudioError::InvalidStream)
    );

    let mut too_high_rate = packets[0].clone();
    too_high_rate[12..16].copy_from_slice(&(MAX_VORBIS_SAMPLE_RATE + 1).to_le_bytes());
    assert_eq!(
        VorbisInfo::parse(&too_high_rate, &packets[2]),
        Err(AudioError::InvalidStream)
    );
    let mut too_low_rate = packets[0].clone();
    too_low_rate[12..16].copy_from_slice(&(MIN_VORBIS_SAMPLE_RATE - 1).to_le_bytes());
    assert_eq!(
        VorbisInfo::parse(&too_low_rate, &packets[2]),
        Err(AudioError::InvalidStream)
    );
    let mut too_long_id = packets[0].clone();
    too_long_id.push(0);
    assert_eq!(
        VorbisInfo::parse(&too_long_id, &packets[2]),
        Err(AudioError::InvalidStream)
    );
    let mut no_framing = packets[0].clone();
    no_framing[29] = 0;
    assert_eq!(
        VorbisInfo::parse(&no_framing, &packets[2]),
        Err(AudioError::InvalidStream)
    );
    let mut zero_channels = packets[0].clone();
    zero_channels[11] = 0;
    assert_eq!(
        VorbisInfo::parse(&zero_channels, &packets[2]),
        Err(AudioError::InvalidStream)
    );
    let mut bad_blocksize = packets[0].clone();
    bad_blocksize[28] = 0x11;
    assert_eq!(
        VorbisInfo::parse(&bad_blocksize, &packets[2]),
        Err(AudioError::InvalidStream)
    );
    let mut inverted_blocksize = packets[0].clone();
    inverted_blocksize[28] = 0x68; // bs0=2^8, bs1=2^6 -> bs0 > bs1
    assert_eq!(
        VorbisInfo::parse(&inverted_blocksize, &packets[2]),
        Err(AudioError::InvalidStream)
    );
    let mut bad_end_page = Vec::new();
    let first = ogg_page(serial, 0, OGG_FLAG_BOS, 0, &[&packets[0]]);
    let second = ogg_page(serial, 1, 0, 0, &[&bad_framing, &packets[2]]);
    bad_end_page.extend_from_slice(&first);
    bad_end_page.extend_from_slice(&second);
    let mut demux = OggDemuxer::new(DetectedFormat::OggVorbis, 0).unwrap();
    demux.push(&bad_end_page).unwrap();
    assert_eq!(demux.next_audio_packet(), Err(AudioError::InvalidStream));
}

#[test]
fn demux_accepts_zero_segment_pages_and_rejects_pages_after_eos() {
    let (_demux, headers) = parse_headers(VORBIS_HEADERS, DetectedFormat::OggVorbis);
    let serial = headers.serial;
    let first = vec![1u8; 40];
    let second = vec![2u8; 40];
    let mut stream = VORBIS_HEADERS.to_vec();
    stream.extend_from_slice(&ogg_page(serial, 2, 0, 128, &[&first]));
    let mut empty = Vec::new();
    write_ogg_page(&mut empty, serial, 3, 0, 128, &[], &[]).unwrap();
    stream.extend_from_slice(&empty);
    stream.extend_from_slice(&ogg_page(serial, 4, OGG_FLAG_EOS, 256, &[&second]));
    let mut demux = OggDemuxer::new(DetectedFormat::OggVorbis, 0).unwrap();
    demux.push(&stream).unwrap();
    assert_eq!(demux.next_audio_packet().unwrap().unwrap().data, first);
    assert_eq!(demux.next_audio_packet().unwrap().unwrap().data, second);
    assert!(demux.next_audio_packet().unwrap().is_none());

    let mut after_eos = VORBIS_HEADERS.to_vec();
    after_eos.extend_from_slice(&ogg_page(serial, 2, OGG_FLAG_EOS, 128, &[&first]));
    after_eos.extend_from_slice(&ogg_page(serial, 3, 0, 256, &[&second]));
    let mut bad = OggDemuxer::new(DetectedFormat::OggVorbis, 0).unwrap();
    bad.push(&after_eos).unwrap();
    assert_eq!(bad.next_audio_packet().unwrap().unwrap().data, first);
    assert_eq!(bad.next_audio_packet(), Err(AudioError::InvalidStream));
}
