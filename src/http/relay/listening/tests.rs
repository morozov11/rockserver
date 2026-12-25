//! Regression tests for per-connection ICY title freshness tracking.

use std::sync::Arc;

use time::{Duration as TimeDuration, OffsetDateTime};
use uuid::Uuid;

use super::*;
use crate::listening::{InMemoryListeningStore, TITLE_STALE_AFTER_SECONDS};
use crate::metrics::Registry;

fn ts(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::UNIX_EPOCH + TimeDuration::seconds(seconds)
}

async fn wait_for_two_observations(
    store: &InMemoryListeningStore,
) -> Vec<crate::listening::TrackObservation> {
    for _ in 0..500 {
        let observations = store.observations();
        if observations.len() >= 2 {
            return observations;
        }
        tokio::task::yield_now().await;
    }
    panic!("listening observations were not applied before timeout");
}

#[tokio::test]
async fn server_interrupt_finish_and_drop_emit_interrupted_session_end_to_tap() {
    let store = Arc::new(InMemoryListeningStore::new());
    let recorder = ListeningRecorder::spawn(store.clone(), 64, Registry::global());
    let identity = ListenerIdentity {
        user_id: Uuid::from_u128(1),
        device_id: None,
    };

    let (tap, mut receiver) = RecordingTap::test_pair(true, 8);
    let mut tracker =
        ConnectionTracker::new(identity, "station".into(), recorder.clone()).with_tap(Some(tap));
    tracker.on_audio_delivered(ts(1), &Bytes::from_static(b"audio"));
    assert!(matches!(
        receiver.try_recv(),
        Ok(super::super::super::recording_tap::TapEvent::Audio(_))
    ));
    tracker.finish(EndReason::ServerInterrupted);
    assert!(matches!(
        receiver.try_recv(),
        Ok(super::super::super::recording_tap::TapEvent::SessionEnd {
            interrupted: true,
            ..
        })
    ));

    let (tap, mut receiver) = RecordingTap::test_pair(true, 8);
    let mut tracker =
        ConnectionTracker::new(identity, "station".into(), recorder).with_tap(Some(tap));
    tracker.on_audio_delivered(ts(1), &Bytes::from_static(b"audio"));
    assert!(receiver.try_recv().is_ok());
    drop(tracker);
    assert!(matches!(
        receiver.try_recv(),
        Ok(super::super::super::recording_tap::TapEvent::SessionEnd {
            interrupted: true,
            ..
        })
    ));
}

#[tokio::test]
async fn repeated_title_confirmation_keeps_one_interval_until_metadata_stales() {
    let store = Arc::new(InMemoryListeningStore::new());
    let recorder = ListeningRecorder::spawn(store.clone(), 64, Registry::global());
    let mut tracker = ConnectionTracker::new(
        ListenerIdentity {
            user_id: Uuid::from_u128(1),
            device_id: None,
        },
        "station".into(),
        recorder,
    );

    // Confirm the same title repeatedly while audio continues past the original 120s deadline.
    tracker.on_audio_sent(ts(1));
    tracker.on_title("Artist - Song".into(), ts(2));
    tracker.on_audio_sent(ts(60));
    tracker.on_title("Artist - Song".into(), ts(61));
    tracker.on_audio_sent(ts(130));
    tracker.on_title("Artist - Song".into(), ts(131));
    tracker.on_audio_sent(ts(200));
    tracker.on_title("Artist - Song".into(), ts(201));

    let mut waited = false;
    for _ in 0..500 {
        let observations = store.observations();
        if observations.len() == 1 {
            assert_eq!(observations[0].observed_until, None);
            assert_eq!(observations[0].raw_title, "Artist - Song");
            waited = true;
            break;
        }
        tokio::task::yield_now().await;
    }
    assert!(waited, "first title observation was not applied");

    // Stop confirming metadata for longer than the stale window; ongoing audio closes the interval.
    tracker.on_audio_sent(ts(201 + TITLE_STALE_AFTER_SECONDS + 1));
    tracker.on_audio_sent(ts(201 + TITLE_STALE_AFTER_SECONDS + 2));
    tracker.on_audio_sent(ts(201 + TITLE_STALE_AFTER_SECONDS + 3));
    // A title seen again after staleness opens a fresh interval, even if identical.
    tracker.on_title(
        "Artist - Song".into(),
        ts(201 + TITLE_STALE_AFTER_SECONDS + 4),
    );

    let mut observations = wait_for_two_observations(&store).await;
    assert_eq!(observations.len(), 2);
    observations.sort_by_key(|row| row.observed_from);
    assert_eq!(observations[0].raw_title, "Artist - Song");
    assert_eq!(
        observations[0].observed_until,
        Some(ts(201 + TITLE_STALE_AFTER_SECONDS))
    );
    assert_eq!(observations[1].raw_title, "Artist - Song");
    assert_eq!(
        observations[1].observed_from,
        ts(201 + TITLE_STALE_AFTER_SECONDS + 3)
    );
    assert_eq!(observations[1].observed_until, None);
}
