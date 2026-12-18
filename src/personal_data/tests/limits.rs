//! Collection limits, history expiry, and tombstone retention sweeps.

use time::OffsetDateTime;

use super::super::in_memory::{history_retention, tombstone_retention};
use super::support::*;
use super::*;

#[tokio::test]
async fn collection_limits_reject_the_batch() {
    let now = OffsetDateTime::now_utc();
    let store = store();
    let first: Vec<FavouriteUpsert> = (1..=MAX_SYNC_BATCH_ITEMS)
        .map(|n| favourite(u64::try_from(n).expect("positive"), now))
        .collect();
    store
        .synchronize(
            user(),
            SyncRequest {
                favourites: CollectionChanges {
                    upserts: first,
                    deletes: vec![],
                },
                ..SyncRequest::default()
            },
        )
        .await
        .unwrap();
    let overflowing: Vec<FavouriteUpsert> = (0..MAX_SYNC_BATCH_ITEMS as u64)
        .map(|n| favourite(5000 + n, now))
        .collect();
    let error = store
        .synchronize(
            user(),
            SyncRequest {
                favourites: CollectionChanges {
                    upserts: overflowing,
                    deletes: vec![],
                },
                ..SyncRequest::default()
            },
        )
        .await
        .unwrap_err();
    assert_eq!(error, PersonalDataError::FavouriteLimitExceeded);
}

#[tokio::test]
async fn history_expires_past_retention_and_sweep_removes_old_tombstones() {
    let now = OffsetDateTime::now_utc();
    let store = store();
    assert_history_expires_past_retention(&store, now).await;
    assert_sweep_removes_aged_tombstones(&store, now).await;
}

/// Checks that an ancient history row is echoed as expired while a fresh row survives.
async fn assert_history_expires_past_retention(
    store: &InMemoryPersonalDataStore,
    now: OffsetDateTime,
) {
    let ancient = now - history_retention() - time::Duration::days(1);
    let fresh = now;
    store
        .synchronize(
            user(),
            SyncRequest {
                history: CollectionChanges {
                    upserts: vec![history_entry(1, ancient), history_entry(2, fresh)],
                    deletes: vec![],
                },
                ..SyncRequest::default()
            },
        )
        .await
        .unwrap();
    let outcome = store
        .synchronize(user(), SyncRequest::default())
        .await
        .unwrap();
    let expired = outcome
        .history
        .iter()
        .find(|row| row.record_id == record(1))
        .expect("expired row must be echoed after retention");
    assert!(expired.deleted_at.is_some(), "ancient history must expire");
    assert!(
        outcome
            .history
            .iter()
            .find(|row| row.record_id == record(2))
            .expect("fresh row must be echoed")
            .deleted_at
            .is_none()
    );
}

/// Checks that the retention sweep removes tombstones older than the GC window.
async fn assert_sweep_removes_aged_tombstones(
    store: &InMemoryPersonalDataStore,
    now: OffsetDateTime,
) {
    // Force a tombstone past the GC window, then sweep.
    let ancient_deletion = now - tombstone_retention() - time::Duration::days(1);
    store
        .synchronize(
            user(),
            SyncRequest {
                favourites: CollectionChanges {
                    upserts: vec![favourite(9, now - time::Duration::days(200))],
                    deletes: vec![],
                },
                ..SyncRequest::default()
            },
        )
        .await
        .unwrap();
    store
        .synchronize(
            user(),
            SyncRequest {
                favourites: CollectionChanges {
                    upserts: vec![],
                    deletes: vec![RecordDelete {
                        record_id: record(9),
                        updated_at: ts(ancient_deletion),
                    }],
                },
                ..SyncRequest::default()
            },
        )
        .await
        .unwrap();
    let sweep = store.sweep_retention().await.unwrap();
    assert!(sweep.tombstones_removed >= 1, "old tombstones must be GC'd");
    let after = store
        .synchronize(user(), SyncRequest::default())
        .await
        .unwrap();
    assert!(
        after
            .favourites
            .iter()
            .all(|row| row.record_id != record(9)),
        "GC'd tombstones must stop being returned"
    );
}
