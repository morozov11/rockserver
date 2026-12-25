//! Unit tests for the non-blocking relay recording tap producer and overflow poisoning.

use std::sync::Arc;

use axum::body::Bytes;
use time::OffsetDateTime;
use tokio::sync::mpsc;

use super::types::{RecordingTap, TapEvent, TapShared};

#[test]
fn inactive_tap_drops_events_without_queueing() {
    let shared = Arc::new(TapShared::new(false));
    let (sender, mut receiver) = mpsc::channel(4);
    let tap = RecordingTap::new(sender, Arc::clone(&shared));
    tap.on_audio(&Bytes::from_static(b"audio"));
    tap.on_title(Some("Title"), OffsetDateTime::UNIX_EPOCH);
    tap.on_title_expired(OffsetDateTime::UNIX_EPOCH);
    tap.on_session_end(false, OffsetDateTime::UNIX_EPOCH);
    assert!(receiver.try_recv().is_err());
    assert!(!shared.failed());
}

#[test]
fn active_tap_preserves_order_and_poisons_on_full_queue() {
    let shared = Arc::new(TapShared::new(true));
    let (sender, mut receiver) = mpsc::channel(2);
    let tap = RecordingTap::new(sender, Arc::clone(&shared));
    tap.on_audio(&Bytes::from_static(b"one"));
    tap.on_title(Some("Artist - Song"), OffsetDateTime::UNIX_EPOCH);
    assert!(matches!(receiver.try_recv(), Ok(TapEvent::Audio(bytes)) if bytes == "one"));
    match receiver.try_recv() {
        Ok(TapEvent::Title { raw_title, .. }) => {
            assert_eq!(raw_title.as_deref(), Some("Artist - Song"));
        }
        _ => panic!("expected title event"),
    }

    // Two queued events fill capacity 2; the next send poisons the tap without waiting.
    tap.on_audio(&Bytes::from_static(b"two"));
    tap.on_title_expired(OffsetDateTime::UNIX_EPOCH);
    tap.on_audio(&Bytes::from_static(b"overflow"));
    assert!(shared.failed());
    assert!(!shared.is_active());
    tap.on_session_end(false, OffsetDateTime::UNIX_EPOCH);
    assert!(receiver.try_recv().is_ok());
    assert!(matches!(receiver.try_recv(), Ok(TapEvent::TitleExpired(_))));
    assert!(receiver.try_recv().is_err());
}

#[test]
fn dropping_tap_closes_channel() {
    let shared = Arc::new(TapShared::new(true));
    let (sender, mut receiver) = mpsc::channel(1);
    let tap = RecordingTap::new(sender, shared);
    tap.on_session_end(true, OffsetDateTime::UNIX_EPOCH);
    drop(tap);
    assert!(matches!(
        receiver.try_recv(),
        Ok(TapEvent::SessionEnd {
            interrupted: true,
            ..
        })
    ));
    assert!(receiver.try_recv().is_err());
}
