//! Disposable PostgreSQL test for soft-deleted account recording semantics.

use std::env;

use rockserver::{
    ha_bridge::{BridgeStore, credential_hash},
    persistence::{PostgresAccountStore, PostgresHaBridgeStore, PostgresRecordingStore},
    recording::{RecordingOutcome, RecordingStore},
};
use time::Duration;
use uuid::Uuid;

use super::common::{base, recording};

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing to a disposable PostgreSQL database"]
async fn postgres_recording_soft_deleted_account_semantics() {
    let url = env::var("TEST_DATABASE_URL").expect("isolated disposable database URL");
    let accounts = PostgresAccountStore::connect(&url).await.unwrap();
    let store = PostgresRecordingStore::connect(&url).await.unwrap();
    let pool = sqlx::PgPool::connect(&url).await.unwrap();
    let owner = Uuid::new_v4();
    accounts.create_user(owner).await.unwrap();
    let bridge = PostgresHaBridgeStore::from_pool(pool.clone());

    assert!(
        bridge
            .provision(
                owner,
                &credential_hash("ha1.recording-soft-delete"),
                &[],
                "weather.home",
            )
            .await
            .unwrap()
    );
    assert!(store.set_record_tracks_enabled(owner, true).await.unwrap());
    let id = Uuid::new_v4();
    assert_eq!(
        store
            .insert_recording(recording(id, owner, "station-soft", base()))
            .await
            .unwrap(),
        RecordingOutcome::Inserted
    );

    assert!(accounts.delete_account(owner).await.unwrap());
    assert!(
        !accounts.delete_account(owner).await.unwrap(),
        "second production soft-delete is a no-op"
    );
    assert!(!store.record_tracks_enabled(owner).await.unwrap());
    assert!(!store.set_record_tracks_enabled(owner, true).await.unwrap());
    assert!(!store.set_record_tracks_enabled(owner, false).await.unwrap());
    assert!(
        !bridge
            .provision(
                owner,
                &credential_hash("ha1.recording-soft-delete-two"),
                &[],
                "weather.home",
            )
            .await
            .unwrap(),
        "soft-deleted accounts cannot be re-provisioned"
    );
    assert_eq!(
        store
            .insert_recording(recording(
                Uuid::new_v4(),
                owner,
                "station-soft",
                base() + Duration::seconds(60),
            ))
            .await
            .unwrap(),
        RecordingOutcome::Ignored
    );

    let rows = store
        .list_recordings_for_user(owner, None, 10, 0)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, id);
    let stored: i64 =
        sqlx::query_scalar("SELECT count(*) FROM track_recordings WHERE user_id = $1")
            .bind(owner)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored, 1);

    // The production soft-delete writes an audit event without a cascade, so remove it before
    // the disposable-test hard cleanup to also verify FK cascades on recordings.
    sqlx::query("DELETE FROM account_audit_events WHERE user_id = $1")
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    let remaining: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM track_recordings WHERE user_id = $1), \
                (SELECT count(*) FROM home_assistant_integrations WHERE user_id = $1)",
    )
    .bind(owner)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(remaining, (0, 0));

    accounts.close().await;
    store.close().await;
    pool.close().await;
}
