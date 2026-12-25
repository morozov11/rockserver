//! Edge-case Ogg recorder tests: corruption, limits, truncation, and large packets.

use super::ogg_recorder_tests::{Session, build_stream, parse_pages};
use super::*;
use crate::recording::MAX_VORBIS_SAMPLE_RATE;
use crate::recording::fixtures::{
    OPUS_HEADERS, SequentialIds, VORBIS_HEADERS, ogg_page, ts, vorbis_audio_packet,
};

#[test]
fn ogg_crc_and_sequence_errors_discard_active_track_without_finish() {
    for corrupt_sequence in [false, true] {
        let packets: Vec<Vec<u8>> = (0..30).map(|_| vorbis_audio_packet(0, 1, 40)).collect();
        let stream = build_stream(VORBIS_HEADERS, &packets, 5);
        let mut session = Session::new(true, 20);
        session.title("Baseline", 1);
        session.title("Track", 2);
        let first_two = stream.page_ends[1] as usize;
        session.audio(&stream.bytes[..first_two]);
        let start_id = session.starts()[0].recording_id;
        let third_len = (stream.page_ends[2] - stream.page_ends[1]) as usize;
        let third = &mut stream.bytes[first_two..first_two + third_len].to_vec();
        if corrupt_sequence {
            let packet = vorbis_audio_packet(0, 1, 40);
            *third = ogg_page(stream.serial, 10, 0, 0, &[&packet]);
        } else {
            third[40] ^= 0x10;
        }
        session.audio(third);
        assert!(session.finishes().is_empty());
        assert!(session.events.iter().any(|event| matches!(
            event,
            RecordingEvent::Discard {
                recording_id: Some(id),
                reason: DiscardReason::InvalidStream
            } if *id == start_id
        )));
        let emitted = session.chunks_for(start_id);
        if !emitted.is_empty() {
            assert!(
                parse_pages(&emitted)
                    .iter()
                    .all(|page| page.flags & OGG_FLAG_EOS == 0)
            );
        }
    }
}

#[test]
fn short_ogg_track_and_truncated_or_incomplete_boundary_are_discarded_without_eos() {
    let packets: Vec<Vec<u8>> = (0..25).map(|_| vorbis_audio_packet(0, 1, 40)).collect();
    let stream = build_stream(VORBIS_HEADERS, &packets, 5);
    let mut short = Session::new(true, 500);
    short.title("Baseline", 1);
    short.title("Track", 2);
    let first_page = stream.page_ends[0] as usize;
    short.audio(&stream.bytes[..first_page]);
    let track_id = short.starts()[0].recording_id;
    short.title("Next", 3);
    assert!(short.finishes().is_empty());
    assert!(short.events.iter().any(|event| matches!(
        event,
        RecordingEvent::Discard {
            recording_id: Some(id),
            reason: DiscardReason::TooShort
        } if *id == track_id
    )));
    let emitted = short.chunks_for(track_id);
    if !emitted.is_empty() {
        assert!(
            parse_pages(&emitted)
                .iter()
                .all(|page| page.flags & OGG_FLAG_EOS == 0)
        );
    }

    let mut truncated = Session::new(true, 20);
    truncated.title("Baseline", 1);
    truncated.title("Track", 2);
    truncated.audio(&stream.bytes[..first_page]);
    let truncated_id = truncated.starts()[0].recording_id;
    truncated.audio(&stream.bytes[first_page..first_page + 20]);
    truncated.finish(4);
    assert!(truncated.finishes().is_empty());
    assert!(truncated.events.iter().any(|event| matches!(
        event,
        RecordingEvent::Discard {
            recording_id: Some(id),
            reason: DiscardReason::SessionEnded
        } if *id == truncated_id
    )));

    let mut closing = Session::new(true, 20);
    closing.title("Baseline", 1);
    closing.title("Track", 2);
    closing.audio(&stream.bytes[..first_page]);
    let closing_id = closing.starts()[0].recording_id;
    closing.audio(&stream.bytes[first_page..first_page + 20]);
    closing.title("Next", 3);
    closing.finish(4);
    assert!(closing.finishes().is_empty());
    assert!(closing.events.iter().any(|event| matches!(
        event,
        RecordingEvent::Discard {
            recording_id: Some(id),
            reason: DiscardReason::InvalidStream
        } if *id == closing_id
    )));
}

pub(super) fn page_packets(page: &[u8]) -> Vec<Vec<u8>> {
    let info = inspect_page(page).unwrap().unwrap();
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

#[test]
fn invalid_vorbis_setup_is_reported_without_starting() {
    let first_len = inspect_page(VORBIS_HEADERS).unwrap().unwrap().len;
    let serial = inspect_page(VORBIS_HEADERS).unwrap().unwrap().serial;
    let mut packets = page_packets(&VORBIS_HEADERS[..first_len]);
    let second = &VORBIS_HEADERS[first_len..];
    packets.extend(page_packets(second));
    assert_eq!(packets.len(), 3);
    let mut bad_setup = packets[2].clone();
    bad_setup.truncate(120);
    let mut stream = Vec::new();
    let page0 = ogg_page(serial, 0, OGG_FLAG_BOS, 0, &[&packets[0]]);
    let page1 = ogg_page(serial, 1, 0, 0, &[&packets[1], &bad_setup]);
    stream.extend_from_slice(&page0);
    stream.extend_from_slice(&page1);
    let mut session = Session::new(true, 100);
    session.audio(&stream);
    assert!(session.starts().is_empty());
    assert!(session.events.iter().any(|event| matches!(
        event,
        RecordingEvent::Discard {
            recording_id: None,
            reason: DiscardReason::InvalidStream
        }
    )));
}

#[test]
fn ogg_chunks_stay_bounded_for_large_packets() {
    let big = vorbis_audio_packet(0, 1, 65_000);
    let packets = vec![big.clone(), big];
    let stream = build_stream(VORBIS_HEADERS, &packets, 1);
    let mut session = Session::new(true, 1);
    session.title("Baseline", 1);
    session.title("Track", 2);
    session.audio(&stream.bytes);
    session.title("Next", 3);
    session.finish(4);
    assert_eq!(session.finishes().len(), 1);
    let id = session.starts()[0].recording_id;
    let bytes = session.chunks_for(id);
    let pages = parse_pages(&bytes);
    assert!(pages.last().unwrap().flags & OGG_FLAG_EOS != 0);
}

#[test]
fn abrupt_end_while_closing_packet_is_incomplete_discards_both_reasons() {
    let packets: Vec<Vec<u8>> = (0..10)
        .map(|index| vorbis_audio_packet(0, 1, 40 + index % 2))
        .collect();
    let stream = build_stream(VORBIS_HEADERS, &packets, 5);
    let first_page = stream.page_ends[0] as usize;
    let mut session = Session::new(true, 20);
    session.title("Baseline", 1);
    session.title("Track", 2);
    session.audio(&stream.bytes[..first_page]);
    let active_id = session.starts()[0].recording_id;
    session.audio(&stream.bytes[first_page..first_page + 20]);
    session.title("Next", 3);
    session.finish(4);
    assert!(session.finishes().is_empty());
    assert!(session.events.iter().any(|event| matches!(
        event,
        RecordingEvent::Discard {
            recording_id: Some(id),
            reason: DiscardReason::InvalidStream
        } if *id == active_id
    )));
}

#[test]
fn ogg_source_eos_midtrack_and_corrupt_stream_without_capability() {
    let packets: Vec<Vec<u8>> = (0..5).map(|_| vorbis_audio_packet(0, 1, 40)).collect();
    let serial = inspect_page(VORBIS_HEADERS).unwrap().unwrap().serial;
    let mut stream = VORBIS_HEADERS.to_vec();
    stream.extend_from_slice(&ogg_page(serial, 2, 0, 128, &[&packets[0], &packets[1]]));
    stream.extend_from_slice(&ogg_page(
        serial,
        3,
        OGG_FLAG_EOS,
        384,
        &[&packets[2], &packets[3]],
    ));
    stream.extend_from_slice(&ogg_page(serial, 4, 0, 512, &[&packets[4]]));
    let mut session = Session::new(true, 20);
    session.title("Baseline", 1);
    session.title("Track", 2);
    session.audio(&stream);
    let start_id = session.starts()[0].recording_id;
    assert!(session.finishes().is_empty());
    assert!(session.events.iter().any(|event| matches!(
        event,
        RecordingEvent::Discard {
            recording_id: Some(id),
            reason: DiscardReason::InvalidStream
        } if *id == start_id
    )));

    let mut corrupt_without_capability = Session::new(false, 100);
    corrupt_without_capability.audio(b"OggS\x01");
    assert!(corrupt_without_capability.starts().is_empty());
    assert!(
        corrupt_without_capability
            .events
            .iter()
            .any(|event| matches!(
                event,
                RecordingEvent::Discard {
                    recording_id: None,
                    reason: DiscardReason::TranscoderUnavailable
                }
            ))
    );
}

#[test]
fn finish_detecting_with_leading_garbage_ogg_respects_capability_priority() {
    let mut no_capability = Session::new(false, 100);
    no_capability.audio(b"xxOggS\x00\x00");
    no_capability.finish(1);
    assert!(no_capability.starts().is_empty());
    assert!(no_capability.events.iter().any(|event| matches!(
        event,
        RecordingEvent::Discard {
            recording_id: None,
            reason: DiscardReason::TranscoderUnavailable
        }
    )));

    let mut with_capability = Session::new(true, 100);
    with_capability.audio(b"xxOggS\x00\x00");
    with_capability.finish(1);
    assert!(with_capability.events.iter().any(|event| matches!(
        event,
        RecordingEvent::Discard {
            recording_id: None,
            reason: DiscardReason::InvalidStream
        }
    )));

    let mut non_ogg = Session::new(false, 100);
    non_ogg.audio(b"not an ogg stream at all");
    non_ogg.finish(1);
    assert!(non_ogg.events.iter().any(|event| matches!(
        event,
        RecordingEvent::Discard {
            recording_id: None,
            reason: DiscardReason::UnsupportedFormat
        }
    )));

    for ogg_transcode in [false, true] {
        let mut false_ogg = Session::new(ogg_transcode, 100);
        false_ogg.audio(b"not an OggS stream");
        false_ogg.finish(1);
        assert!(false_ogg.starts().is_empty());
        assert!(false_ogg.events.iter().any(|event| matches!(
            event,
            RecordingEvent::Discard {
                recording_id: None,
                reason: DiscardReason::UnsupportedFormat
            }
        )));
        assert!(!false_ogg.events.iter().any(|event| matches!(
            event,
            RecordingEvent::Discard {
                reason: DiscardReason::TranscoderUnavailable
                    | DiscardReason::OggHeadersMissing
                    | DiscardReason::InvalidStream,
                ..
            }
        )));
    }
}

#[test]
fn malformed_vorbis_header_sample_rate_is_discarded_without_start() {
    let first_len = inspect_page(VORBIS_HEADERS).unwrap().unwrap().len;
    let serial = inspect_page(VORBIS_HEADERS).unwrap().unwrap().serial;
    let mut packets = page_packets(&VORBIS_HEADERS[..first_len]);
    packets.extend(page_packets(&VORBIS_HEADERS[first_len..]));
    let mut bad_id = packets[0].clone();
    bad_id[12..16].copy_from_slice(&(MAX_VORBIS_SAMPLE_RATE + 1).to_le_bytes());
    let mut stream = Vec::new();
    stream.extend_from_slice(&ogg_page(serial, 0, OGG_FLAG_BOS, 0, &[&bad_id]));
    stream.extend_from_slice(&ogg_page(serial, 1, 0, 0, &[&packets[1], &packets[2]]));
    let mut session = Session::new(true, 100);
    session.title("Baseline", 1);
    session.title("Track", 2);
    session.audio(&stream);
    assert!(session.starts().is_empty());
    assert!(session.events.iter().any(|event| matches!(
        event,
        RecordingEvent::Discard {
            recording_id: None,
            reason: DiscardReason::InvalidStream
        }
    )));
}

#[test]
fn demux_and_recorder_are_panic_free_on_random_and_truncated_inputs() {
    let mut state = 0x9E37_79B9u32;
    for case in 0..24usize {
        let len = [0usize, 1, 4, 27, 100, 512, 4096][case % 7];
        let mut bytes = vec![0u8; len];
        for byte in &mut bytes {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *byte = (state >> 24) as u8;
        }
        if case % 5 == 0 && !bytes.is_empty() {
            let prefix = 4.min(bytes.len());
            bytes[..prefix].copy_from_slice(&b"OggS"[..prefix]);
        }
        for format in [DetectedFormat::OggVorbis, DetectedFormat::OggOpus] {
            let mut demux = OggDemuxer::new(format, 0).unwrap();
            let _ = demux.push(&bytes);
            for _ in 0..4 {
                let _ = demux.next_audio_packet();
            }
            let _ = demux.headers();
            let _ = demux.frontier();
        }
        let mut recorder = TrackRecorder::new(
            RecorderConfig::new("fuzz", case % 2 == 0)
                .with_id_generator(SequentialIds::new(1))
                .with_min_duration_ms(1),
        );
        let mut events = Vec::new();
        recorder.handle_title("Base", ts(0), &mut events);
        recorder.handle_audio(&bytes, &mut events);
        recorder.handle_title("Next", ts(1), &mut events);
        recorder.finish(ts(2), &mut events);
    }
    for (fixture, format) in [
        (VORBIS_HEADERS, DetectedFormat::OggVorbis),
        (OPUS_HEADERS, DetectedFormat::OggOpus),
    ] {
        for cut in [1, 4, 27, 58, 100, fixture.len() / 2, fixture.len() - 1] {
            let mut demux = OggDemuxer::new(format, 0).unwrap();
            let _ = demux.push(&fixture[..cut]);
            let _ = demux.next_audio_packet();
            let mut recorder = TrackRecorder::new(
                RecorderConfig::new("fuzz-truncated", true)
                    .with_id_generator(SequentialIds::new(2))
                    .with_min_duration_ms(1),
            );
            let mut events = Vec::new();
            recorder.handle_title("Base", ts(0), &mut events);
            recorder.handle_audio(&fixture[..cut], &mut events);
            recorder.handle_title("Next", ts(1), &mut events);
            recorder.finish(ts(2), &mut events);
        }
    }
}
