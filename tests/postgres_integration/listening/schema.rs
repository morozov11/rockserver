//! PostgreSQL listening-history schema, cascade, and late-write tests.

use std::env;

use rockserver::{
    auth::OwnedDevice,
    listening::{EndReason, ListeningEvent, ListeningStore, RecordOutcome},
    persistence::{PostgresAccountStore, PostgresListeningStore},
};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::common::{stamp, title_event};

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing to a disposable PostgreSQL database"]
async fn postgres_listening_history_migration_cascades_and_unique_open_observation() {
    let database_url = env::var("TEST_DATABASE_URL")
        .expect("set TEST_DATABASE_URL to an isolated PostgreSQL database");
    let accounts = PostgresAccountStore::connect(&database_url).await.unwrap();
    let store = PostgresListeningStore::connect(&database_url)
        .await
        .unwrap();
    let pool = sqlx::PgPool::connect(&database_url).await.unwrap();

    let tables: (bool, bool) = sqlx::query_as(
        "SELECT to_regclass('public.relay_listening_sessions') IS NOT NULL, \
                to_regclass('public.listening_track_observations') IS NOT NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(tables, (true, true));
    let index_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM pg_indexes WHERE indexname = ANY($1)")
            .bind(vec![
                "relay_listening_sessions_user_started_idx",
                "relay_listening_sessions_station_started_idx",
                "relay_listening_sessions_active_idx",
                "listening_track_observations_session_observed_idx",
                "listening_track_observations_one_open_idx",
            ])
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(index_count, 5);

    let user = Uuid::new_v4();
    accounts.create_user(user).await.unwrap();
    let device = Uuid::new_v4();
    accounts
        .create_device(&OwnedDevice {
            id: device,
            user_id: user,
            device_display_name: "Listening test device".into(),
            device_type: "rockcast_windows".into(),
            created_at: "unused".into(),
            last_seen_at: None,
        })
        .await
        .unwrap();

    let session = Uuid::new_v4();
    let now = OffsetDateTime::now_utc();
    let started = now - Duration::minutes(5);
    assert_eq!(
        store
            .apply(ListeningEvent::SessionStarted {
                session_id: session,
                user_id: user,
                device_id: Some(device),
                station_id: "station-cascade".into(),
                started_at: started,
            })
            .await
            .unwrap(),
        RecordOutcome::Applied
    );
    assert_eq!(
        store
            .apply(title_event(
                session,
                started + Duration::seconds(1),
                "A - B"
            ))
            .await
            .unwrap(),
        RecordOutcome::Applied
    );

    // The partial unique index rejects a second open observation for one session.
    let second_open = sqlx::query(
        "INSERT INTO listening_track_observations \
         (id, listening_session_id, observed_from, raw_title) \
         VALUES ($1, $2, $3::timestamptz, 'Second')",
    )
    .bind(Uuid::new_v4())
    .bind(session)
    .bind(stamp(started + Duration::seconds(2)))
    .execute(&pool)
    .await;
    assert!(
        second_open.is_err(),
        "two open observations must violate the partial unique index"
    );

    // Deleting a device sets the session device_id to NULL, keeping history.
    sqlx::query("DELETE FROM devices WHERE id = $1")
        .bind(device)
        .execute(&pool)
        .await
        .unwrap();
    let device_id: Option<Uuid> =
        sqlx::query_scalar("SELECT device_id FROM relay_listening_sessions WHERE id = $1")
            .bind(session)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(device_id, None);

    // Deleting the account cascades through sessions and observations.
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    let remaining: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM relay_listening_sessions WHERE id = $1), \
                (SELECT count(*) FROM listening_track_observations WHERE listening_session_id = $1)",
    )
    .bind(session)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(remaining, (0, 0));

    // Late events for the deleted account cannot resurrect rows.
    let late_session = Uuid::new_v4();
    assert_eq!(
        store
            .apply(ListeningEvent::SessionStarted {
                session_id: late_session,
                user_id: user,
                device_id: None,
                station_id: "station-late".into(),
                started_at: now,
            })
            .await
            .unwrap(),
        RecordOutcome::Ignored
    );
    assert_eq!(
        store
            .apply(ListeningEvent::SessionActivity {
                session_id: session,
                last_activity_at: now,
            })
            .await
            .unwrap(),
        RecordOutcome::Ignored
    );
    assert_eq!(
        store
            .apply(title_event(session, now, "Late - Title"))
            .await
            .unwrap(),
        RecordOutcome::Ignored
    );
    assert_eq!(
        store
            .apply(ListeningEvent::SessionEnded {
                session_id: session,
                ended_at: now,
                end_reason: EndReason::Disconnected,
            })
            .await
            .unwrap(),
        RecordOutcome::Ignored
    );
    let late_count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM relay_listening_sessions WHERE id = ANY($1)")
            .bind(vec![session, late_session])
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(late_count, 0);
    accounts.close().await;
    store.close().await;
    pool.close().await;
}
