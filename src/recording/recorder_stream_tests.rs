//! Stream-level passthrough tests moved out of the core recorder lifecycle suite.

use super::recorder_tests::{Session, collect_bytes, config, sha256};
use super::*;
use crate::recording::fixtures::{
    SequentialIds, adts_frame_with, adts_stream, mp3_frame, mp3_frame_128k, mp3_frames,
    mp3_stream_128k,
};

#[test]
fn default_twenty_second_threshold_controls_finish_vs_too_short() {
    let stream = mp3_frames(765, 9);
    let mut short = Session::new(
        RecorderConfig::new("station-1", false).with_id_generator(SequentialIds::new(3)),
    );
    short.audio(&stream);
    short.title("Baseline", 1);
    short.title("Short", 2);
    short.audio(&stream);
    short.title("Next", 3);
    short.audio(&stream);
    short.finish(4);
    assert!(short.finishes().is_empty());
    assert!(short.events.iter().any(|event| matches!(
        event,
        RecordingEvent::Discard {
            reason: DiscardReason::TooShort,
            ..
        }
    )));

    let stream = mp3_frames(766, 9);
    let mut long = Session::new(
        RecorderConfig::new("station-1", false).with_id_generator(SequentialIds::new(3)),
    );
    long.audio(&stream);
    long.title("Baseline", 1);
    long.title("Long", 2);
    long.audio(&stream);
    long.title("Next", 3);
    assert_eq!(long.finishes().len(), 1);
    let finish = long.finishes()[0].clone();
    assert!(finish.source_duration_ms >= MIN_RECORDING_DURATION_MS);
}

#[test]
fn vbr_mp3_and_aac_adts_44_1_and_48_are_passthrough() {
    let vbr = mp3_frames(10, 0);
    let mut session = Session::new(config("station-vbr"));
    session.audio(&vbr);
    session.title("Baseline", 1);
    session.title("VBR Track", 2);
    session.audio(&vbr);
    session.title("Next", 3);
    let start = session.starts()[0].clone();
    assert_eq!(start.source_codec, SourceCodec::Mp3);
    assert!(start.bitrate_bps > 0);
    assert_eq!(session.finishes().len(), 1);
    let sent = collect_bytes(&session.events, start.recording_id);
    assert_eq!(
        session.finishes()[0].expected_byte_size,
        Some(sent.len() as i64)
    );
    assert_eq!(session.finishes()[0].expected_sha256, Some(sha256(&sent)));
    assert!(session.finishes()[0].bitrate_bps > 0);

    for sample_rate_index in [4u8, 3u8] {
        let stream = adts_stream(sample_rate_index, 30);
        let mut session = Session::new(config("station-aac"));
        session.audio(&stream);
        session.title("Baseline", 1);
        session.title("AAC Track", 2);
        session.audio(&stream);
        session.title("Next", 3);
        let start = session.starts()[0].clone();
        assert_eq!(start.source_codec, SourceCodec::Aac);
        assert_eq!(start.output_format, OutputFormat::Aac);
        assert!(start.relative_path.ends_with(".aac"));
        assert!(validate_relative_path(&start.relative_path, OutputFormat::Aac).is_ok());
        assert_eq!(session.finishes().len(), 1);
        let finish = session.finishes()[0].clone();
        assert!(start.bitrate_bps > 0);
        assert!(finish.bitrate_bps > 0);
        let sent = collect_bytes(&session.events, start.recording_id);
        assert_eq!(finish.expected_sha256, Some(sha256(&sent)));
        assert!(finish.source_duration_ms > 0);
    }
}

#[test]
fn mid_stream_sync_skips_leading_junk_and_partial_frame() {
    let full = mp3_stream_128k(8);
    let first_len = mp3_frame_128k(false).len();
    let partial = &full[first_len / 2..first_len];
    let mut stream = vec![0x33u8; 50];
    stream.extend_from_slice(partial);
    stream.extend_from_slice(&full);
    let mut session = Session::new(config("station-1").with_min_duration_ms(10));
    session.audio(&stream);
    session.title("Baseline", 1);
    session.title("Track", 2);
    session.audio(&full);
    session.title("Next", 3);
    assert_eq!(session.finishes().len(), 1);
    let start = session.starts()[0].clone();
    let sent = collect_bytes(&session.events, start.recording_id);
    assert_eq!(sent, full);
    assert_eq!(session.finishes()[0].expected_sha256, Some(sha256(&sent)));
}

#[test]
fn unsupported_formats_hls_and_empty_title_streams_do_not_start() {
    let mut hls = Session::new(config("station-1"));
    hls.audio(b"#EXTM3U\n#EXT-X-VERSION:3\n");
    hls.title("Baseline", 1);
    hls.title("Track", 2);
    hls.finish(3);
    assert!(hls.starts().is_empty());
    assert!(hls.events.iter().any(|event| matches!(
        event,
        RecordingEvent::Discard {
            recording_id: None,
            reason: DiscardReason::UnsupportedFormat
        }
    )));

    let mut garbage = Session::new(config("station-1"));
    garbage.audio(&vec![0xA5u8; 40 * 1024]);
    assert!(garbage.starts().is_empty());
    assert!(garbage.events.iter().any(|event| matches!(
        event,
        RecordingEvent::Discard {
            recording_id: None,
            reason: DiscardReason::UnsupportedFormat
        }
    )));

    let mut no_icy = Session::new(config("station-1"));
    no_icy.audio(&mp3_stream_128k(5));
    no_icy.finish(2);
    assert!(no_icy.events.is_empty());

    let mut invalid_before_audio = Session::new(config("station-1"));
    invalid_before_audio.title("", 1);
    invalid_before_audio.finish(2);
    assert!(invalid_before_audio.events.is_empty());
}

#[test]
fn title_queue_and_track_slot_limits_overflow_safely() {
    let mut pending = Session::new(config("station-1"));
    for index in 0..=MAX_PENDING_TITLES {
        pending.title(&format!("Title {index}"), index as i64);
    }
    assert!(pending.events.iter().any(|event| matches!(
        event,
        RecordingEvent::Discard {
            recording_id: None,
            reason: DiscardReason::BufferOverflow
        }
    )));
    pending.audio(&mp3_stream_128k(4));
    assert!(pending.starts().is_empty());

    let mut slots = Session::new(config("station-1"));
    slots.audio(&mp3_stream_128k(4));
    slots.title("Baseline", 1);
    let frame = mp3_frame_128k(false);
    slots.audio(&frame);
    slots.audio(&frame[..200]);
    for index in 0..=(MAX_PENDING_TRACKS + 1) {
        slots.title(&format!("Track {index}"), index as i64 + 2);
    }
    assert!(slots.events.iter().any(|event| matches!(
        event,
        RecordingEvent::Discard {
            reason: DiscardReason::BufferOverflow,
            ..
        }
    )));
}

#[test]
fn corrupt_passthrough_frame_discards_active_track_with_invalid_stream() {
    for samples in [mp3_stream_128k(6), adts_stream(4, 6)] {
        let mut session = Session::new(config("station-corrupt"));
        session.audio(&samples);
        session.title("Baseline", 1);
        session.title("Track", 2);
        session.audio(&samples);
        let start_id = session.starts()[0].recording_id;
        // At the expected next-frame boundary this is an invalid MPEG/ADTS header.
        session.audio(&[0u8; 8]);
        assert!(session.finishes().is_empty());
        assert!(session.events.iter().any(|event| matches!(
            event,
            RecordingEvent::Discard {
                recording_id: Some(id),
                reason: DiscardReason::InvalidStream
            } if *id == start_id
        )));
    }
}

#[test]
fn midstream_mp3_layer_or_adts_profile_channel_changes_discard_track() {
    let mp3_good = mp3_stream_128k(4);
    let adts_good = adts_stream(4, 4);
    let cases: Vec<(Vec<u8>, Vec<u8>)> = vec![
        (mp3_good.clone(), mp3_frame(3, 2, 8, 0, false)), // Layer III -> Layer II
        (mp3_good.clone(), mp3_frame(2, 1, 8, 0, false)), // MPEG-1 -> MPEG-2
        (adts_good.clone(), adts_frame_with(4, 2, 2, 60)), // profile change
        (adts_good.clone(), adts_frame_with(4, 1, 1, 60)), // channel change
        (adts_good.clone(), adts_frame_with(3, 1, 2, 60)), // sample rate change
    ];
    for (good, bad_frame) in cases {
        let mut session = Session::new(config("station-change"));
        session.audio(&good);
        session.title("Baseline", 1);
        session.title("Track", 2);
        session.audio(&good);
        let start_id = session.starts()[0].recording_id;
        session.audio(&bad_frame);
        assert!(session.finishes().is_empty());
        assert!(session.events.iter().any(|event| matches!(
            event,
            RecordingEvent::Discard {
                recording_id: Some(id),
                reason: DiscardReason::InvalidStream
            } if *id == start_id
        )));
    }
}
