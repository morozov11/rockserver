//! Account-favourite voice intent tests.

use std::sync::Arc;

use rockserver::personal_data::{
    CollectionChanges, FavouriteUpsert, InMemoryPersonalDataStore, PersonalDataStore, SyncRequest,
};
use uuid::Uuid;

use super::common::*;

#[tokio::test]
async fn voice_like_adds_the_current_station_to_account_favourites() {
    for (transcript, status) in [("лайк", "playing"), ("like", "paused")] {
        let personal = Arc::new(InMemoryPersonalDataStore::default());
        let harness = Harness::with_favourites(
            transcript,
            Some(personal.clone()),
            Some((status, "station-9")),
        );
        let result = harness.run_direct_result().await;
        assert_eq!(result["type"], "result");
        assert_eq!(result["status"], "succeeded");
        assert_eq!(result["intent"], "add_favorite");
        let outcome = personal
            .synchronize(harness.owner_id, SyncRequest::default())
            .await
            .unwrap();
        let live: Vec<_> = outcome
            .favourites
            .iter()
            .filter(|record| record.deleted_at.is_none())
            .collect();
        assert_eq!(live.len(), 1);
        assert_eq!(live[0].station_id.as_deref(), Some("station-9"));
    }
}

#[tokio::test]
async fn voice_like_is_idempotent_for_an_already_favourited_station() {
    let personal = Arc::new(InMemoryPersonalDataStore::default());
    let harness = Harness::with_favourites(
        "лайк",
        Some(personal.clone()),
        Some(("playing", "station-9")),
    );
    let added_at = rockserver::personal_data::Timestamp::parse("2026-10-24T00:00:00Z").unwrap();
    personal
        .synchronize(
            harness.owner_id,
            SyncRequest {
                since_revision: 0,
                favourites: CollectionChanges {
                    upserts: vec![FavouriteUpsert {
                        record_id: Uuid::new_v4(),
                        station_id: "station-9".to_owned(),
                        added_at: added_at.clone(),
                        updated_at: added_at,
                    }],
                    deletes: Vec::new(),
                },
                history: CollectionChanges::default(),
            },
        )
        .await
        .unwrap();
    let result = harness.run_direct_result().await;
    assert_eq!(result["type"], "result");
    assert_eq!(result["status"], "succeeded");
    assert_eq!(result["intent"], "add_favorite");
    let outcome = personal
        .synchronize(harness.owner_id, SyncRequest::default())
        .await
        .unwrap();
    let live: Vec<_> = outcome
        .favourites
        .iter()
        .filter(|record| record.deleted_at.is_none())
        .collect();
    assert_eq!(live.len(), 1);
}

#[tokio::test]
async fn voice_like_without_a_current_station_changes_nothing() {
    let personal = Arc::new(InMemoryPersonalDataStore::default());
    let harness = Harness::with_favourites("лайк", Some(personal.clone()), None);
    assert_eq!(harness.run_error().await, "station_not_found");
    let outcome = personal
        .synchronize(harness.owner_id, SyncRequest::default())
        .await
        .unwrap();
    assert!(outcome.favourites.is_empty());
}

#[tokio::test]
async fn voice_like_without_a_personal_store_is_persistence_unavailable() {
    let harness = Harness::with_favourites("лайк", None, Some(("playing", "station-9")));
    assert_eq!(harness.run_error().await, "persistence_unavailable");
}
