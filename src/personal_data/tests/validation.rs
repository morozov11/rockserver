//! Request validation rejects malformed, oversized, and duplicate records.

use time::OffsetDateTime;

use super::support::*;
use super::*;

/// Asserts `request` fails validation on `field`.
fn assert_validation_error(request: SyncRequest, now: OffsetDateTime, field: &'static str) {
    assert_eq!(
        request.validate(now),
        Err(PersonalDataError::Validation(field))
    );
}

/// Builds a sync request carrying one favourite upsert.
fn request_with_favourite(upsert: FavouriteUpsert) -> SyncRequest {
    SyncRequest {
        favourites: CollectionChanges {
            upserts: vec![upsert],
            deletes: vec![],
        },
        ..SyncRequest::default()
    }
}

/// Builds a sync request carrying one history upsert.
fn request_with_history(upsert: HistoryUpsert) -> SyncRequest {
    SyncRequest {
        history: CollectionChanges {
            upserts: vec![upsert],
            deletes: vec![],
        },
        ..SyncRequest::default()
    }
}

#[test]
fn validation_rejects_bad_batches_and_records() {
    let now = OffsetDateTime::now_utc();
    let oversized = SyncRequest {
        favourites: CollectionChanges {
            upserts: (0..=MAX_SYNC_BATCH_ITEMS)
                .map(|n| favourite(u64::try_from(n).expect("positive"), now))
                .collect(),
            deletes: vec![],
        },
        ..SyncRequest::default()
    };
    assert_validation_error(oversized, now, "favourites.upserts");

    let blank_station = request_with_favourite(FavouriteUpsert {
        record_id: record(1),
        station_id: String::new(),
        added_at: ts(now),
        updated_at: ts(now),
    });
    assert_validation_error(blank_station, now, "station_id");

    let future_timestamp = request_with_favourite(FavouriteUpsert {
        record_id: record(1),
        station_id: "station-1".to_owned(),
        added_at: ts(now),
        updated_at: ts(now
            + time::Duration::seconds(MAX_CLIENT_CLOCK_SKEW_SECONDS)
            + time::Duration::seconds(1)),
    });
    assert_validation_error(future_timestamp, now, "timestamp");

    let last_played_before_started = request_with_history(HistoryUpsert {
        record_id: record(1),
        station_id: "station-1".to_owned(),
        started_at: ts(now),
        last_played_at: ts(now - time::Duration::minutes(1)),
        ended_at: None,
        play_duration_ms: None,
        metadata: None,
        updated_at: ts(now),
    });
    assert_validation_error(last_played_before_started, now, "history.last_played_at");

    let non_object_metadata = request_with_history(HistoryUpsert {
        record_id: record(1),
        station_id: "station-1".to_owned(),
        started_at: ts(now),
        last_played_at: ts(now),
        ended_at: None,
        play_duration_ms: None,
        metadata: Some(serde_json::json!([1, 2])),
        updated_at: ts(now),
    });
    assert_validation_error(non_object_metadata, now, "history.metadata");

    let duplicated = SyncRequest {
        favourites: CollectionChanges {
            upserts: vec![favourite(1, now)],
            deletes: vec![RecordDelete {
                record_id: record(1),
                updated_at: ts(now),
            }],
        },
        ..SyncRequest::default()
    };
    assert_validation_error(duplicated, now, "favourites");
}
