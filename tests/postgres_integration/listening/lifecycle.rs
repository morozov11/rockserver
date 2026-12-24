//! PostgreSQL listening-history ordering, title, and sweeper tests.

use std::env;

use rockserver::{
    listening::{EndReason, ListeningEvent, ListeningStore, RecordOutcome},
    persistence::{PostgresAccountStore, PostgresListeningStore},
};
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

use super::common::{stamp, title_event};

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing to a disposable PostgreSQL database"]
async fn postgres_listening_history_order_titles_sweeper_and_replay() {
    let database_url = env::var("TEST_DATABASE_URL")
        .expect("set TEST_DATABASE_URL to an isolated PostgreSQL database");
    let accounts = PostgresAccountStore::connect(&database_url).await.unwrap();
    let store = PostgresListeningStore::connect(&database_url)
        .await
        .unwrap();
    let pool = sqlx::PgPool::connect(&database_url).await.unwrap();
    let user = Uuid::new_v4();
    accounts.create_user(user).await.unwrap();

    let now = OffsetDateTime::now_utc();
    let t0 = now - Duration::minutes(10);
    let session = Uuid::new_v4();
    let start = ListeningEvent::SessionStarted {
        session_id: session,
        user_id: user,
        device_id: None,
        station_id: "station-order".into(),
        started_at: t0,
    };
    assert_eq!(
        store.apply(start.clone()).await.unwrap(),
        RecordOutcome::Applied
    );
    assert_eq!(
        store.apply(start).await.unwrap(),
        RecordOutcome::Ignored,
        "repeated SessionStarted with the same id is idempotent"
    );
    assert_eq!(
        store
            .apply(ListeningEvent::SessionActivity {
                session_id: session,
                last_activity_at: t0 + Duration::seconds(5),
            })
            .await
            .unwrap(),
        RecordOutcome::Applied
    );
    assert_eq!(
        store
            .apply(ListeningEvent::SessionActivity {
                session_id: session,
                last_activity_at: t0 + Duration::seconds(4),
            })
            .await
            .unwrap(),
        RecordOutcome::Ignored
    );

    let first = title_event(session, t0 + Duration::seconds(6), "Artist - First");
    assert_eq!(store.apply(first).await.unwrap(), RecordOutcome::Applied);
    assert_eq!(
        store
            .apply(title_event(
                session,
                t0 + Duration::seconds(7),
                "Artist - First"
            ))
            .await
            .unwrap(),
        RecordOutcome::Ignored,
        "repeated raw title does not create another observation"
    );
    let second_at = t0 + Duration::seconds(8);
    assert_eq!(
        store
            .apply(title_event(session, second_at, "Second"))
            .await
            .unwrap(),
        RecordOutcome::Applied
    );
    let closed_first: Option<String> = sqlx::query_scalar(
        "SELECT to_char(observed_until AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') \
         FROM listening_track_observations \
         WHERE listening_session_id = $1 AND raw_title = 'Artist - First'",
    )
    .bind(session)
    .fetch_one(&pool)
    .await
    .unwrap();
    let second_from: String = sqlx::query_scalar(
        "SELECT to_char(observed_from AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') \
         FROM listening_track_observations \
         WHERE listening_session_id = $1 AND raw_title = 'Second' AND observed_until IS NULL",
    )
    .bind(session)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(closed_first.as_deref(), Some(second_from.as_str()));
    let parsed = time::OffsetDateTime::parse(&second_from, &Rfc3339).unwrap();
    assert!(
        (parsed - second_at).whole_nanoseconds().abs() <= 1_000,
        "atomic switch closes the previous interval at the new start"
    );

    assert_eq!(
        store
            .apply(ListeningEvent::TitleExpired {
                session_id: session,
                observed_until: t0 + Duration::seconds(9),
            })
            .await
            .unwrap(),
        RecordOutcome::Applied
    );
    assert_eq!(
        store
            .apply(title_event(session, t0 + Duration::seconds(10), "Second"))
            .await
            .unwrap(),
        RecordOutcome::Applied,
        "title after staleness opens a fresh interval"
    );
    assert_eq!(
        store
            .apply(ListeningEvent::SessionActivity {
                session_id: session,
                last_activity_at: t0 + Duration::seconds(11),
            })
            .await
            .unwrap(),
        RecordOutcome::Applied
    );
    assert_eq!(
        store
            .apply(ListeningEvent::SessionEnded {
                session_id: session,
                ended_at: t0 + Duration::seconds(12),
                end_reason: EndReason::Disconnected,
            })
            .await
            .unwrap(),
        RecordOutcome::Applied
    );
    let (reason, ended_matches, open_count): (String, bool, i64) = sqlx::query_as(
        "SELECT end_reason, ended_at = $2::timestamptz, \
                (SELECT count(*) FROM listening_track_observations \
                 WHERE listening_session_id = $1 AND observed_until IS NULL) \
         FROM relay_listening_sessions WHERE id = $1",
    )
    .bind(session)
    .bind(stamp(t0 + Duration::seconds(12)))
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(reason, "disconnected");
    assert!(ended_matches);
    assert_eq!(open_count, 0);

    // Late/replayed events never reopen a closed session.
    assert_eq!(
        store
            .apply(ListeningEvent::SessionActivity {
                session_id: session,
                last_activity_at: t0 + Duration::seconds(20),
            })
            .await
            .unwrap(),
        RecordOutcome::Ignored
    );
    assert_eq!(
        store
            .apply(title_event(
                session,
                t0 + Duration::seconds(21),
                "Late - Title"
            ))
            .await
            .unwrap(),
        RecordOutcome::Ignored
    );
    assert_eq!(
        store
            .apply(ListeningEvent::SessionEnded {
                session_id: session,
                ended_at: t0 + Duration::seconds(22),
                end_reason: EndReason::UpstreamError,
            })
            .await
            .unwrap(),
        RecordOutcome::Ignored
    );
    let still_disconnected: String =
        sqlx::query_scalar("SELECT end_reason FROM relay_listening_sessions WHERE id = $1")
            .bind(session)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(still_disconnected, "disconnected");

    // Stuck sessions close at their last confirmed activity, not at sweep time.
    let stuck = Uuid::new_v4();
    let stuck_at = now - Duration::minutes(20);
    store
        .apply(ListeningEvent::SessionStarted {
            session_id: stuck,
            user_id: user,
            device_id: None,
            station_id: "station-stuck".into(),
            started_at: stuck_at,
        })
        .await
        .unwrap();
    store
        .apply(title_event(
            stuck,
            stuck_at + Duration::seconds(1),
            "Stuck - Title",
        ))
        .await
        .unwrap();
    store
        .apply(ListeningEvent::SessionActivity {
            session_id: stuck,
            last_activity_at: stuck_at + Duration::seconds(2),
        })
        .await
        .unwrap();
    let fresh = Uuid::new_v4();
    store
        .apply(ListeningEvent::SessionStarted {
            session_id: fresh,
            user_id: user,
            device_id: None,
            station_id: "station-fresh".into(),
            started_at: now - Duration::seconds(5),
        })
        .await
        .unwrap();
    let sweep = store
        .close_stale_sessions(now - Duration::seconds(120))
        .await
        .unwrap();
    assert!(sweep.sessions >= 1 && sweep.observations >= 1);
    let stuck_state: (String, bool, bool) = sqlx::query_as(
        "SELECT s.end_reason, s.ended_at = s.last_activity_at, \
                (SELECT observed_until = GREATEST(o.observed_from, s.last_activity_at) \
                 FROM listening_track_observations o \
                 WHERE o.listening_session_id = s.id) \
         FROM relay_listening_sessions s WHERE s.id = $1",
    )
    .bind(stuck)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stuck_state, ("server_interrupted".into(), true, true));
    let fresh_open: bool =
        sqlx::query_scalar("SELECT ended_at IS NULL FROM relay_listening_sessions WHERE id = $1")
            .bind(fresh)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(fresh_open);

    accounts.close().await;
    store.close().await;
    pool.close().await;
}
