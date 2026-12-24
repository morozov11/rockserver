//! Unit tests for listening-history validation, transitions, recorder overflow, and maintenance.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use time::{Duration as TimeDuration, OffsetDateTime};
use tokio::sync::{Mutex, mpsc};
use uuid::Uuid;

use crate::metrics::{LISTENING_EVENTS, LISTENING_EVENTS_DROPPED, Registry, SnapshotValue};

use super::*;

fn ts(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::UNIX_EPOCH + TimeDuration::seconds(seconds)
}

fn identity() -> ListenerIdentity {
    ListenerIdentity {
        user_id: Uuid::from_u128(1),
        device_id: Some(Uuid::from_u128(2)),
    }
}

fn started_event(session_id: Uuid, at: OffsetDateTime) -> ListeningEvent {
    let identity = identity();
    ListeningEvent::SessionStarted {
        session_id,
        user_id: identity.user_id,
        device_id: identity.device_id,
        station_id: "station".into(),
        started_at: at,
    }
}

fn title_event(session_id: Uuid, at: OffsetDateTime, raw_title: &str) -> ListeningEvent {
    let (artist, title) = parse_artist_title(raw_title);
    ListeningEvent::TitleObserved {
        observation_id: Uuid::new_v4(),
        session_id,
        observed_from: at,
        raw_title: raw_title.into(),
        artist,
        title,
    }
}

#[test]
fn domain_limits_and_title_parsing_are_deterministic() {
    assert!(validate_station_id("station").is_ok());
    assert!(validate_station_id("").is_err());
    assert!(validate_station_id(&"x".repeat(MAX_STATION_ID_LEN + 1)).is_err());
    assert!(validate_raw_title("title").is_ok());
    assert!(validate_raw_title("").is_err());
    assert!(validate_raw_title(&"x".repeat(MAX_RAW_TITLE_CHARS + 1)).is_err());
    assert!(validate_raw_title(&"я".repeat(MAX_RAW_TITLE_CHARS)).is_ok());

    assert_eq!(
        parse_artist_title("Artist - Title"),
        (Some("Artist".into()), Some("Title".into()))
    );
    assert_eq!(
        parse_artist_title("Artist – Title"),
        (Some("Artist".into()), Some("Title".into()))
    );
    assert_eq!(parse_artist_title("Just a title"), (None, None));
    assert_eq!(parse_artist_title(" - Title"), (None, None));
    assert_eq!(parse_artist_title("Artist - "), (None, None));

    let mut session = ListeningSession {
        id: Uuid::new_v4(),
        user_id: Uuid::new_v4(),
        device_id: None,
        station_id: "station".into(),
        started_at: ts(10),
        last_activity_at: ts(5),
        ended_at: None,
        end_reason: None,
    };
    assert_eq!(
        session.validate(),
        Err(ListeningError::Validation("last_activity_at"))
    );
    session.last_activity_at = ts(10);
    session.ended_at = Some(ts(11));
    assert_eq!(
        session.validate(),
        Err(ListeningError::Validation("ended_at"))
    );
    session.end_reason = Some(EndReason::Disconnected);
    assert_eq!(session.validate(), Ok(()));
}

#[tokio::test]
async fn in_memory_title_transitions_stale_reconnect_and_late_events() {
    let store = InMemoryListeningStore::new();
    let session = Uuid::new_v4();
    assert_eq!(
        store.apply(started_event(session, ts(100))).await.unwrap(),
        RecordOutcome::Applied
    );
    assert_eq!(
        store.apply(started_event(session, ts(999))).await.unwrap(),
        RecordOutcome::Ignored,
        "duplicate session start is idempotent"
    );
    assert_eq!(
        store
            .apply(ListeningEvent::SessionActivity {
                session_id: session,
                last_activity_at: ts(99),
            })
            .await
            .unwrap(),
        RecordOutcome::Ignored,
        "activity never moves backwards"
    );
    assert_eq!(
        store
            .apply(title_event(session, ts(105), "Artist - Song"))
            .await
            .unwrap(),
        RecordOutcome::Applied
    );
    assert_eq!(
        store
            .apply(title_event(session, ts(106), "Artist - Song"))
            .await
            .unwrap(),
        RecordOutcome::Ignored,
        "repeated title does not open another row"
    );
    assert_eq!(
        store
            .apply(title_event(session, ts(110), "Next - Track"))
            .await
            .unwrap(),
        RecordOutcome::Applied
    );
    let observations = store.observations();
    assert_eq!(observations.len(), 2);
    let first = observations
        .iter()
        .find(|row| row.raw_title == "Artist - Song")
        .unwrap();
    assert_eq!(first.artist.as_deref(), Some("Artist"));
    assert_eq!(first.title.as_deref(), Some("Song"));
    assert_eq!(first.observed_until, Some(ts(110)));
    let second = observations
        .iter()
        .find(|row| row.raw_title == "Next - Track")
        .unwrap();
    assert_eq!(second.observed_until, None);

    assert_eq!(
        store
            .apply(ListeningEvent::TitleExpired {
                session_id: session,
                observed_until: ts(230),
            })
            .await
            .unwrap(),
        RecordOutcome::Applied
    );
    assert_eq!(
        store
            .apply(title_event(session, ts(231), "Next - Track"))
            .await
            .unwrap(),
        RecordOutcome::Applied,
        "a title returning after staleness opens a new interval"
    );
    assert_eq!(
        store
            .apply(ListeningEvent::SessionEnded {
                session_id: session,
                ended_at: ts(240),
                end_reason: EndReason::Disconnected,
            })
            .await
            .unwrap(),
        RecordOutcome::Applied
    );
    assert_eq!(
        store
            .apply(ListeningEvent::SessionActivity {
                session_id: session,
                last_activity_at: ts(250),
            })
            .await
            .unwrap(),
        RecordOutcome::Ignored
    );
    assert_eq!(
        store
            .apply(title_event(session, ts(251), "Late - Song"))
            .await
            .unwrap(),
        RecordOutcome::Ignored,
        "ended sessions never reopen"
    );
    assert_eq!(
        store
            .apply(ListeningEvent::SessionEnded {
                session_id: session,
                ended_at: ts(252),
                end_reason: EndReason::UpstreamError,
            })
            .await
            .unwrap(),
        RecordOutcome::Ignored
    );
    let stored = store.sessions();
    assert_eq!(stored[0].ended_at, Some(ts(240)));
    assert_eq!(stored[0].end_reason, Some(EndReason::Disconnected));
    assert!(
        store
            .observations()
            .iter()
            .all(|row| row.observed_until.is_some())
    );
}

#[tokio::test]
async fn in_memory_sweeper_and_deleted_user_cascade() {
    let store = InMemoryListeningStore::new();
    let stale = Uuid::new_v4();
    let fresh = Uuid::new_v4();
    store.apply(started_event(stale, ts(100))).await.unwrap();
    store
        .apply(title_event(stale, ts(101), "A - B"))
        .await
        .unwrap();
    store.apply(started_event(fresh, ts(180))).await.unwrap();
    store
        .apply(ListeningEvent::SessionActivity {
            session_id: stale,
            last_activity_at: ts(130),
        })
        .await
        .unwrap();

    let sweep = store.close_stale_sessions(ts(160)).await.unwrap();
    assert_eq!(
        sweep,
        SessionSweep {
            sessions: 1,
            observations: 1
        }
    );
    let sessions = store.sessions();
    let closed = sessions.iter().find(|row| row.id == stale).unwrap();
    assert_eq!(closed.ended_at, Some(ts(130)));
    assert_eq!(closed.end_reason, Some(EndReason::ServerInterrupted));
    assert_eq!(
        sessions
            .iter()
            .find(|row| row.id == fresh)
            .unwrap()
            .ended_at,
        None
    );
    let observation = store
        .observations()
        .into_iter()
        .find(|row| row.listening_session_id == stale)
        .unwrap();
    assert_eq!(observation.observed_until, Some(ts(130)));

    let user = Uuid::new_v4();
    let doomed = Uuid::new_v4();
    store
        .apply(ListeningEvent::SessionStarted {
            session_id: doomed,
            user_id: user,
            device_id: None,
            station_id: "station".into(),
            started_at: ts(300),
        })
        .await
        .unwrap();
    store.delete_user(user);
    assert!(store.sessions().iter().all(|row| row.id != doomed));
    assert_eq!(
        store
            .apply(ListeningEvent::SessionStarted {
                session_id: Uuid::new_v4(),
                user_id: user,
                device_id: None,
                station_id: "station".into(),
                started_at: ts(301),
            })
            .await
            .unwrap(),
        RecordOutcome::Ignored,
        "late writes must not resurrect a deleted account session"
    );
}

struct BlockingStore {
    entered: mpsc::UnboundedSender<()>,
    release: Mutex<mpsc::Receiver<()>>,
    applied: Arc<AtomicUsize>,
}

#[async_trait::async_trait]
impl ListeningStore for BlockingStore {
    async fn apply(&self, event: ListeningEvent) -> Result<RecordOutcome, ListeningError> {
        event.validate()?;
        let _ = self.entered.send(());
        let mut release = self.release.lock().await;
        let _ = release.recv().await;
        self.applied.fetch_add(1, Ordering::SeqCst);
        Ok(RecordOutcome::Applied)
    }

    async fn close_stale_sessions(
        &self,
        _: OffsetDateTime,
    ) -> Result<SessionSweep, ListeningError> {
        Ok(SessionSweep::default())
    }

    async fn list_stations_for_user(
        &self,
        _: Uuid,
        _: usize,
        _: usize,
    ) -> Result<Vec<ListeningStationSummary>, ListeningError> {
        Ok(vec![])
    }

    async fn list_songs_for_user(
        &self,
        _: Uuid,
        _: Option<&str>,
        _: usize,
        _: usize,
    ) -> Result<Vec<ListeningSongObservation>, ListeningError> {
        Ok(vec![])
    }
}

#[tokio::test]
async fn recorder_overflow_is_non_blocking_and_counted_in_metrics() {
    let registry = Arc::new(Registry::new());
    let (entered_tx, mut entered_rx) = mpsc::unbounded_channel();
    let (release_tx, release_rx) = mpsc::channel(4);
    let applied = Arc::new(AtomicUsize::new(0));
    let store = Arc::new(BlockingStore {
        entered: entered_tx,
        release: Mutex::new(release_rx),
        applied: Arc::clone(&applied),
    });
    let recorder = ListeningRecorder::spawn(store, 1, Arc::clone(&registry));
    let session = Uuid::new_v4();
    assert!(recorder.try_record(started_event(session, ts(1))));
    entered_rx.recv().await.unwrap();
    assert!(recorder.try_record(ListeningEvent::SessionActivity {
        session_id: session,
        last_activity_at: ts(2),
    }));
    assert!(
        !recorder.try_record(ListeningEvent::SessionActivity {
            session_id: session,
            last_activity_at: ts(3),
        }),
        "full queue rejects without blocking"
    );
    release_tx.send(()).await.unwrap();
    release_tx.send(()).await.unwrap();
    for _ in 0..50 {
        if applied.load(Ordering::SeqCst) == 2 {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert_eq!(applied.load(Ordering::SeqCst), 2);

    let rows = registry.snapshot();
    let dropped = rows
        .iter()
        .find(|row| *row.metric == LISTENING_EVENTS_DROPPED)
        .expect("dropped metric recorded");
    assert_eq!(dropped.value, SnapshotValue::Counter(1));
    let event_rows: Vec<_> = rows
        .iter()
        .filter(|row| *row.metric == LISTENING_EVENTS)
        .collect();
    assert!(event_rows.iter().any(|row| {
        row.labels
            .iter()
            .any(|(name, value)| *name == "result" && value == "dropped")
    }));
}

#[tokio::test]
async fn writer_records_database_errors_without_failing_callers() {
    struct FailingStore;
    #[async_trait::async_trait]
    impl ListeningStore for FailingStore {
        async fn apply(&self, _: ListeningEvent) -> Result<RecordOutcome, ListeningError> {
            Err(ListeningError::Database)
        }
        async fn close_stale_sessions(
            &self,
            _: OffsetDateTime,
        ) -> Result<SessionSweep, ListeningError> {
            Ok(SessionSweep::default())
        }
        async fn list_stations_for_user(
            &self,
            _: Uuid,
            _: usize,
            _: usize,
        ) -> Result<Vec<ListeningStationSummary>, ListeningError> {
            Ok(vec![])
        }
        async fn list_songs_for_user(
            &self,
            _: Uuid,
            _: Option<&str>,
            _: usize,
            _: usize,
        ) -> Result<Vec<ListeningSongObservation>, ListeningError> {
            Ok(vec![])
        }
    }
    let registry = Arc::new(Registry::new());
    let recorder = ListeningRecorder::spawn(Arc::new(FailingStore), 4, Arc::clone(&registry));
    assert!(recorder.try_record(started_event(Uuid::new_v4(), ts(1))));
    for _ in 0..50 {
        if registry
            .snapshot()
            .iter()
            .any(|row| row.labels.iter().any(|(_, value)| value == "error"))
        {
            return;
        }
        tokio::task::yield_now().await;
    }
    panic!("database error metric was not recorded");
}
