//! Synchronization semantics: cursors, last-writer-wins merges, tombstones, and isolation.

use time::OffsetDateTime;

use super::support::*;
use super::*;

#[tokio::test]
async fn first_sync_returns_full_snapshot_and_cursor() {
    let now = OffsetDateTime::now_utc();
    let store = store();
    let request = SyncRequest {
        favourites: CollectionChanges {
            upserts: vec![favourite(1, now), favourite(2, now)],
            deletes: vec![],
        },
        ..SyncRequest::default()
    };
    let outcome = store.synchronize(user(), request).await.unwrap();
    assert_eq!(outcome.favourites.len(), 2);
    assert!(outcome.history.is_empty());
    assert!(outcome.server_revision > 0);
    let first_cursor = outcome.server_revision;

    let empty = store
        .synchronize(
            user(),
            SyncRequest {
                since_revision: first_cursor,
                ..SyncRequest::default()
            },
        )
        .await
        .unwrap();
    assert!(empty.favourites.is_empty());
    assert_eq!(empty.server_revision, first_cursor, "no changes, no drift");
}

#[tokio::test]
async fn delta_after_cursor_only_returns_newer_revisions() {
    let now = OffsetDateTime::now_utc();
    let store = store();
    let first = store
        .synchronize(
            user(),
            SyncRequest {
                favourites: CollectionChanges {
                    upserts: vec![favourite(1, now)],
                    deletes: vec![],
                },
                ..SyncRequest::default()
            },
        )
        .await
        .unwrap();
    let second = store
        .synchronize(
            user(),
            SyncRequest {
                since_revision: first.server_revision,
                favourites: CollectionChanges {
                    upserts: vec![favourite(2, now)],
                    deletes: vec![],
                },
                ..SyncRequest::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        second
            .favourites
            .iter()
            .map(|row| row.record_id)
            .collect::<Vec<_>>(),
        vec![record(2)],
        "the earlier record must stay behind the cursor"
    );
    assert!(second.server_revision > first.server_revision);
}

#[tokio::test]
async fn last_writer_wins_rejects_stale_and_equal_upserts() {
    let now = OffsetDateTime::now_utc();
    let store = store();
    let newer = now;
    let older = now - time::Duration::minutes(10);
    store
        .synchronize(
            user(),
            SyncRequest {
                favourites: CollectionChanges {
                    upserts: vec![favourite(1, newer)],
                    deletes: vec![],
                },
                ..SyncRequest::default()
            },
        )
        .await
        .unwrap();
    let outcome = store
        .synchronize(
            user(),
            SyncRequest {
                since_revision: 0,
                favourites: CollectionChanges {
                    upserts: vec![favourite(1, older)],
                    deletes: vec![],
                },
                ..SyncRequest::default()
            },
        )
        .await
        .unwrap();
    let row = &outcome.favourites[0];
    assert_eq!(row.updated_at, ts(newer), "stale push must lose");
    assert!(
        outcome
            .favourites
            .iter()
            .all(|row| row.deleted_at.is_none()),
        "the winner must survive"
    );

    // Equal instants keep the stored row so replays stay idempotent.
    let same = store
        .synchronize(
            user(),
            SyncRequest {
                favourites: CollectionChanges {
                    upserts: vec![FavouriteUpsert {
                        record_id: record(1),
                        station_id: "renamed".to_owned(),
                        added_at: ts(older),
                        updated_at: ts(newer),
                    }],
                    deletes: vec![],
                },
                ..SyncRequest::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(same.favourites[0].station_id.as_deref(), Some("station-1"));
}

#[tokio::test]
async fn deletes_tombstone_and_newer_upserts_resurrect() {
    let now = OffsetDateTime::now_utc();
    let store = store();
    let delete_at = now - time::Duration::minutes(5);
    let outcome = store
        .synchronize(
            user(),
            SyncRequest {
                favourites: CollectionChanges {
                    upserts: vec![],
                    deletes: vec![RecordDelete {
                        record_id: record(7),
                        updated_at: ts(delete_at),
                    }],
                },
                ..SyncRequest::default()
            },
        )
        .await
        .unwrap();
    let row = &outcome.favourites[0];
    assert_eq!(row.record_id, record(7));
    assert!(row.deleted_at.is_some());
    assert!(row.station_id.is_none(), "bare tombstones carry no station");

    // An older upsert replayed after the deletion must not resurrect the record.
    let stale = store
        .synchronize(
            user(),
            SyncRequest {
                favourites: CollectionChanges {
                    upserts: vec![favourite(7, delete_at - time::Duration::minutes(1))],
                    deletes: vec![],
                },
                ..SyncRequest::default()
            },
        )
        .await
        .unwrap();
    assert!(stale.favourites[0].deleted_at.is_some());

    let resurrected = store
        .synchronize(
            user(),
            SyncRequest {
                favourites: CollectionChanges {
                    upserts: vec![favourite(7, now)],
                    deletes: vec![],
                },
                ..SyncRequest::default()
            },
        )
        .await
        .unwrap();
    let row = &resurrected.favourites[0];
    assert!(row.deleted_at.is_none());
    assert_eq!(row.station_id.as_deref(), Some("station-7"));
}

#[tokio::test]
async fn pushed_loser_is_echoed_without_advancing_the_cursor() {
    let now = OffsetDateTime::now_utc();
    let store = store();
    let winner = store
        .synchronize(
            user(),
            SyncRequest {
                favourites: CollectionChanges {
                    upserts: vec![favourite(1, now)],
                    deletes: vec![],
                },
                ..SyncRequest::default()
            },
        )
        .await
        .unwrap();
    let loser = store
        .synchronize(other_user(), SyncRequest::default())
        .await
        .unwrap();
    assert!(loser.favourites.is_empty());

    let stale = store
        .synchronize(
            user(),
            SyncRequest {
                since_revision: winner.server_revision,
                favourites: CollectionChanges {
                    upserts: vec![favourite(1, now - time::Duration::minutes(30))],
                    deletes: vec![],
                },
                ..SyncRequest::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        stale.favourites.len(),
        1,
        "the pushed loser must be echoed back"
    );
    assert_eq!(
        stale.server_revision, winner.server_revision,
        "an echoed loser must not advance the cursor"
    );
    assert_eq!(stale.favourites[0].updated_at, ts(now));
}

#[tokio::test]
async fn accounts_are_isolated() {
    let now = OffsetDateTime::now_utc();
    let store = store();
    store
        .synchronize(
            user(),
            SyncRequest {
                favourites: CollectionChanges {
                    upserts: vec![favourite(1, now)],
                    deletes: vec![],
                },
                ..SyncRequest::default()
            },
        )
        .await
        .unwrap();
    let other = store
        .synchronize(other_user(), SyncRequest::default())
        .await
        .unwrap();
    assert!(
        other.favourites.is_empty(),
        "one account must never see another account's records"
    );
}
