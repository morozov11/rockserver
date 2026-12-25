//! Unit tests for the TrackRecorder lifecycle with MP3/AAC passthrough streams.

use sha2::{Digest, Sha256};
use time::{Date, UtcOffset};
use uuid::Uuid;

use super::*;
use crate::recording::fixtures::{SequentialIds, mp3_frame_128k, mp3_stream_128k, ts};

pub(super) struct Session {
    pub(super) recorder: TrackRecorder,
    pub(super) events: Vec<RecordingEvent>,
}

impl Session {
    pub(super) fn new(config: RecorderConfig) -> Self {
        Self {
            recorder: TrackRecorder::new(config),
            events: Vec::new(),
        }
    }

    pub(super) fn audio(&mut self, bytes: &[u8]) {
        self.recorder.handle_audio(bytes, &mut self.events);
    }

    pub(super) fn title(&mut self, title: &str, at: i64) {
        self.recorder.handle_title(title, ts(at), &mut self.events);
    }

    pub(super) fn expire(&mut self, at: i64) {
        self.recorder.handle_title_expired(ts(at), &mut self.events);
    }

    pub(super) fn finish(&mut self, at: i64) {
        self.recorder.finish(ts(at), &mut self.events);
    }

    pub(super) fn starts(&self) -> Vec<&RecordingStart> {
        self.events
            .iter()
            .filter_map(|event| match event {
                RecordingEvent::Start(start) => Some(start),
                _ => None,
            })
            .collect()
    }

    pub(super) fn finishes(&self) -> Vec<&RecordingFinish> {
        self.events
            .iter()
            .filter_map(|event| match event {
                RecordingEvent::Finish(finish) => Some(finish),
                _ => None,
            })
            .collect()
    }
}

pub(super) fn config(station: &str) -> RecorderConfig {
    RecorderConfig::new(station, false)
        .with_id_generator(SequentialIds::new(7))
        .with_min_duration_ms(100)
}

pub(super) fn collect_bytes(events: &[RecordingEvent], recording_id: Uuid) -> Vec<u8> {
    let mut bytes = Vec::new();
    for event in events {
        if let RecordingEvent::Chunk {
            recording_id: id,
            bytes: chunk,
        } = event
        {
            assert!(chunk.len() <= MAX_CHUNK_BYTES);
            if *id == recording_id {
                bytes.extend_from_slice(chunk);
            }
        }
    }
    bytes
}

pub(super) fn sha256(bytes: &[u8]) -> [u8; 32] {
    let mut digest = Sha256::new();
    digest.update(bytes);
    let output = digest.finalize();
    let mut result = [0u8; 32];
    result.copy_from_slice(&output);
    result
}

#[test]
fn first_title_is_baseline_repeat_does_not_cut_and_metadata_matches_chunks() {
    let mut session = Session::new(config("station-1"));
    let frames_a = mp3_stream_128k(8);
    let frames_b = mp3_stream_128k(12);
    session.audio(&frames_a);
    assert!(session.events.is_empty());
    session.title("Artist A - Song A", 10);
    assert!(session.events.is_empty(), "baseline title is not recorded");
    session.audio(&frames_b);
    assert!(session.starts().is_empty());
    session.title("Artist B - Song B", 20);
    assert!(session.starts().is_empty());
    session.title("Artist B - Song B", 21);
    assert!(session.starts().is_empty());

    let frames_c = mp3_stream_128k(10);
    session.audio(&frames_b);
    session.title("Artist B - Song B", 22);
    session.audio(&frames_c);
    assert_eq!(session.starts().len(), 1);
    let start = session.starts()[0].clone();
    assert_eq!(start.raw_title, "Artist B - Song B");
    assert_eq!(start.storage_mode, StorageMode::Passthrough);
    assert_eq!(start.source_codec, SourceCodec::Mp3);
    assert_eq!(start.output_format, OutputFormat::Mp3);
    assert_eq!(start.bitrate_bps, 128_000);
    assert!(validate_relative_path(&start.relative_path, OutputFormat::Mp3).is_ok());
    assert_eq!(start.started_at, ts(20));

    let frames_d = mp3_stream_128k(6);
    session.audio(&frames_d);
    session.title("Artist C - Song C", 30);
    assert_eq!(session.finishes().len(), 1);
    let finish = session.finishes()[0].clone();
    assert_eq!(finish.recording_id, start.recording_id);
    assert_eq!(finish.ended_at, ts(30));
    let sent = collect_bytes(&session.events, start.recording_id);
    let sent_again = collect_bytes(&session.events, start.recording_id);
    assert_eq!(sent, sent_again);
    // The repeat of Song B in the middle of the stream did not cut the track.
    let frame = mp3_frame_128k(false);
    assert!(sent.len() >= frame.len() * 20);
    assert_eq!(finish.expected_byte_size, Some(sent.len() as i64));
    assert_eq!(finish.expected_sha256, Some(sha256(&sent)));
    assert_eq!(finish.duration_ms, Some(finish.source_duration_ms));
    assert!(finish.source_duration_ms >= 100);
    assert!(finish.bitrate_bps > 100_000 && finish.bitrate_bps < 160_000);

    session.audio(&frames_a);
    session.finish(40);
    assert_eq!(
        session.finishes().len(),
        1,
        "last track is always discarded"
    );
    let last = session
        .events
        .iter()
        .rev()
        .find_map(|event| match event {
            RecordingEvent::Discard {
                recording_id: Some(id),
                reason,
            } => Some((*id, *reason)),
            _ => None,
        })
        .expect("last active track discard");
    assert_eq!(last.1, DiscardReason::SessionEnded);
}

#[test]
fn boundary_inside_mp3_frame_closes_old_track_after_crossing_frame_without_loss() {
    let mut session = Session::new(config("station-1").with_min_duration_ms(10));
    let first = mp3_frame_128k(false);
    let second = mp3_frame_128k(false);
    let crossing = mp3_frame_128k(true);
    let third = mp3_frame_128k(false);
    let fourth = mp3_frame_128k(false);
    let fifth = mp3_frame_128k(false);
    // Baseline at 0, then start track on first title change at a frame boundary.
    session.title("Baseline", 1);
    session.audio(&[first.clone(), second.clone()].concat());
    session.title("Track One", 2);
    let crossing_start = (first.len() + second.len()) as u64;
    let boundary = crossing_start + (crossing.len() as u64 / 2);
    let before = (boundary - crossing_start) as usize;
    session.audio(&crossing[..before]);
    let mut crossing_rest = crossing.clone();
    crossing_rest.drain(..before);
    session.title("Track Two", 3);
    assert!(session.starts().is_empty(), "crossing frame is still open");
    session.audio(&crossing_rest);
    // The track one start should appear once the crossing frame completes.
    assert_eq!(session.starts().len(), 1);
    let track_one = session.starts()[0].clone();
    assert_eq!(track_one.raw_title, "Track One");
    session.audio(&[third.clone(), fourth.clone()].concat());
    session.title("Track Three", 4);
    assert_eq!(session.starts().len(), 2);
    let track_two = session.starts()[1].clone();
    assert_eq!(track_two.raw_title, "Track Two");
    session.audio(&fifth);
    session.finish(5);

    let track_one_bytes = collect_bytes(&session.events, track_one.recording_id);
    let track_two_bytes = collect_bytes(&session.events, track_two.recording_id);
    let finish = session
        .finishes()
        .into_iter()
        .find(|finish| finish.recording_id == track_one.recording_id)
        .expect("track one finished at the next boundary");
    assert_eq!(track_one_bytes, crossing);
    assert_eq!(
        track_two_bytes,
        [third, fourth].concat(),
        "track two starts at the first frame beginning at/after its boundary"
    );
    assert_eq!(finish.expected_sha256, Some(sha256(&track_one_bytes)));
}

#[test]
fn two_title_changes_before_frame_completion_discard_zero_frame_track() {
    let mut session = Session::new(config("station-1").with_min_duration_ms(10));
    let frame1 = mp3_frame_128k(false);
    let frame2 = mp3_frame_128k(false);
    let frame3 = mp3_frame_128k(false);
    session.title("Baseline", 1);
    session.audio(&[frame1.clone(), frame2.clone()].concat());
    let split = frame3.len() / 2;
    session.audio(&frame3[..split]);
    session.title("Song One", 2);
    session.title("Song Two", 3);
    session.audio(&frame3[split..]);
    session.audio(&[frame3.clone(), frame2.clone()].concat());
    session.title("Song Three", 4);
    session.finish(5);

    let track_one_discard = session.events.iter().find(|event| {
        matches!(
            event,
            RecordingEvent::Discard {
                recording_id: None,
                reason: DiscardReason::TooShort,
            }
        )
    });
    assert!(track_one_discard.is_some());
    let starts = session.starts();
    assert_eq!(starts.len(), 1);
    assert_eq!(starts[0].raw_title, "Song Two");
    let bytes = collect_bytes(&session.events, starts[0].recording_id);
    assert_eq!(bytes, [frame3, frame2].concat());
    assert_eq!(session.finishes().len(), 1);
}

#[test]
fn invalid_titles_are_handled_without_panic_and_discard_active_track() {
    let mut session = Session::new(config("station-1"));
    let frames = mp3_stream_128k(4);
    session.audio(&frames);
    session.title("Baseline", 1);
    session.audio(&frames);
    session.title("Track One", 2);
    session.audio(&frames);
    assert_eq!(session.starts().len(), 1);
    session.title("bad\0title", 4);
    let discards: Vec<_> = session
        .events
        .iter()
        .filter_map(|event| match event {
            RecordingEvent::Discard {
                recording_id,
                reason,
            } => Some((*recording_id, *reason)),
            _ => None,
        })
        .collect();
    assert_eq!(discards.len(), 1);
    assert_eq!(discards[0].0, Some(session.starts()[0].recording_id));
    assert_eq!(discards[0].1, DiscardReason::InvalidTitle);
    assert!(session.finishes().is_empty());

    // After an invalid title the next valid title becomes a fresh baseline.
    session.title("Track Two", 5);
    session.audio(&frames);
    assert_eq!(session.starts().len(), 1);
    session.title("Track Three", 6);
    session.audio(&frames);
    assert_eq!(session.starts().len(), 2);
    assert_eq!(session.starts()[1].raw_title, "Track Three");
    session.finish(7);

    let mut baseline_invalid = Session::new(config("station-1"));
    baseline_invalid.title("Baseline", 1);
    baseline_invalid.title("", 2);
    baseline_invalid.audio(&frames);
    baseline_invalid.title("Track One", 3);
    baseline_invalid.audio(&frames);
    baseline_invalid.title("Track Two", 4);
    baseline_invalid.audio(&frames);
    assert_eq!(baseline_invalid.starts().len(), 1);
    assert_eq!(baseline_invalid.starts()[0].raw_title, "Track Two");
}

#[test]
fn stale_finish_and_abort_discard_active_tracks() {
    let mut session = Session::new(config("station-1"));
    let frames = mp3_stream_128k(10);
    session.audio(&frames);
    session.title("Baseline", 1);
    session.title("Track One", 2);
    session.audio(&frames);
    assert_eq!(session.starts().len(), 1);
    session.expire(3);
    let discard = session
        .events
        .iter()
        .find_map(|event| match event {
            RecordingEvent::Discard {
                recording_id,
                reason: DiscardReason::TitleStale,
            } => Some(*recording_id),
            _ => None,
        })
        .expect("stale discard");
    assert_eq!(discard, Some(session.starts()[0].recording_id));
    assert!(session.finishes().is_empty());

    session.title("Track Two", 4);
    session.audio(&frames);
    session.title("Track Three", 5);
    session.audio(&frames);
    assert_eq!(session.starts().len(), 2);
    let active_id = session.starts()[1].recording_id;
    session.finish(6);
    assert!(session.finishes().is_empty());
    assert!(session.events.iter().any(|event| matches!(
        event,
        RecordingEvent::Discard {
            recording_id: Some(id),
            reason: DiscardReason::SessionEnded
        } if *id == active_id
    )));

    let mut aborted = Session::new(config("station-1"));
    aborted.audio(&frames);
    aborted.title("Baseline", 1);
    aborted.title("Track One", 2);
    aborted.audio(&frames);
    let start_id = aborted.starts()[0].recording_id;
    aborted
        .recorder
        .abort(DiscardReason::Interrupted, &mut aborted.events);
    assert!(aborted.events.iter().any(|event| matches!(
        event,
        RecordingEvent::Discard {
            recording_id: Some(id),
            reason: DiscardReason::Interrupted
        } if *id == start_id
    )));
}

#[test]
fn extreme_timestamps_discard_without_panicking_or_starting() {
    let underflow = Date::MAX
        .with_time(time::Time::from_hms(23, 0, 0).unwrap())
        .assume_offset(UtcOffset::from_hms(-1, 0, 0).unwrap());
    let min_utc = Date::MIN.midnight().assume_utc();
    for bad in [underflow, min_utc] {
        let mut active = Session::new(config("station-1"));
        active.audio(&mp3_stream_128k(4));
        active.title("Baseline", 1);
        active.title("Track", 2);
        active.audio(&mp3_stream_128k(4));
        let active_id = active.starts()[0].recording_id;
        active
            .recorder
            .handle_title("Next", bad, &mut active.events);
        assert!(active.finishes().is_empty());
        assert!(active.events.iter().any(|event| matches!(
            event,
            RecordingEvent::Discard {
                recording_id: Some(id),
                reason: DiscardReason::InvalidTimestamp
            } if *id == active_id
        )));

        let mut baseline = Session::new(config("station-1"));
        baseline
            .recorder
            .handle_title("Baseline", bad, &mut baseline.events);
        assert!(baseline.starts().is_empty());
        assert!(baseline.events.iter().any(|event| matches!(
            event,
            RecordingEvent::Discard {
                recording_id: None,
                reason: DiscardReason::InvalidTimestamp
            }
        )));
        baseline.finish(2);
        assert!(baseline.finishes().is_empty());
    }
    assert_eq!(
        DiscardReason::InvalidTimestamp.as_str(),
        "invalid_timestamp"
    );
}
