//! Unit tests for owner-scoped in-memory listening-history reads.

use time::{Duration as TimeDuration, OffsetDateTime};
use uuid::Uuid;

use super::*;

fn ts(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::UNIX_EPOCH + TimeDuration::seconds(seconds)
}

fn uuid(value: u128) -> Uuid {
    Uuid::from_u128(value)
}

fn start(session: Uuid, user: Uuid, station: &str, at: OffsetDateTime) -> ListeningEvent {
    ListeningEvent::SessionStarted {
        session_id: session,
        user_id: user,
        device_id: None,
        station_id: station.into(),
        started_at: at,
    }
}

fn title(observation: Uuid, session: Uuid, at: OffsetDateTime, raw_title: &str) -> ListeningEvent {
    let (artist, track) = parse_artist_title(raw_title);
    ListeningEvent::TitleObserved {
        observation_id: observation,
        session_id: session,
        observed_from: at,
        raw_title: raw_title.into(),
        artist,
        title: track,
    }
}

async fn seed_owner_histories() -> (InMemoryListeningStore, Uuid, Uuid) {
    let store = InMemoryListeningStore::new();
    let owner = uuid(1);
    let stranger = uuid(2);
    let s1 = uuid(10);
    let s2 = uuid(11);
    let s3 = uuid(12);
    let other = uuid(13);

    store
        .apply(start(s1, owner, "station-a", ts(100)))
        .await
        .unwrap();
    store
        .apply(title(uuid(101), s1, ts(110), "Artist - One"))
        .await
        .unwrap();
    store
        .apply(start(s2, owner, "station-b", ts(200)))
        .await
        .unwrap();
    store
        .apply(title(uuid(102), s2, ts(210), "Raw Two"))
        .await
        .unwrap();
    store
        .apply(start(s3, owner, "station-a", ts(300)))
        .await
        .unwrap();
    store
        .apply(title(uuid(103), s3, ts(310), "Repeat - One"))
        .await
        .unwrap();
    store
        .apply(start(other, stranger, "station-c", ts(400)))
        .await
        .unwrap();
    store
        .apply(title(uuid(104), other, ts(410), "Other - Song"))
        .await
        .unwrap();
    store.set_station_name("station-a", "Station A");
    store.set_station_name("station-c", "Station C");
    (store, owner, stranger)
}

#[tokio::test]
async fn in_memory_stations_are_owner_scoped_sorted_and_paginated() {
    let (store, owner, stranger) = seed_owner_histories().await;

    let owner_stations = store.list_stations_for_user(owner, 10, 0).await.unwrap();
    assert_eq!(owner_stations.len(), 2);
    assert_eq!(owner_stations[0].station_id, "station-a");
    assert_eq!(owner_stations[0].last_observed_at, ts(310));
    assert_eq!(owner_stations[0].station_name.as_deref(), Some("Station A"));
    assert_eq!(owner_stations[1].station_id, "station-b");
    assert_eq!(owner_stations[1].last_observed_at, ts(210));
    assert_eq!(owner_stations[1].station_name, None);

    let first_page = store.list_stations_for_user(owner, 1, 0).await.unwrap();
    assert_eq!(first_page.len(), 1);
    assert_eq!(first_page[0].station_id, "station-a");
    let second_page = store.list_stations_for_user(owner, 1, 1).await.unwrap();
    assert_eq!(second_page.len(), 1);
    assert_eq!(second_page[0].station_id, "station-b");
    assert!(
        store
            .list_stations_for_user(owner, 1, 2)
            .await
            .unwrap()
            .is_empty()
    );

    let stranger_stations = store.list_stations_for_user(stranger, 10, 0).await.unwrap();
    assert_eq!(stranger_stations.len(), 1);
    assert_eq!(stranger_stations[0].station_id, "station-c");
    assert_eq!(
        stranger_stations[0].station_name.as_deref(),
        Some("Station C")
    );

    assert_eq!(
        store.list_stations_for_user(owner, 0, 0).await,
        Err(ListeningError::Validation("limit"))
    );
    assert_eq!(
        store
            .list_stations_for_user(owner, MAX_LISTENING_READ_ROWS + 1, 0)
            .await,
        Err(ListeningError::Validation("limit"))
    );
    assert_eq!(
        store
            .list_stations_for_user(owner, 1, MAX_LISTENING_PAGE_OFFSET + 1)
            .await,
        Err(ListeningError::Validation("offset"))
    );
}

#[tokio::test]
async fn in_memory_songs_respect_owner_station_filter_and_newest_order() {
    let (store, owner, stranger) = seed_owner_histories().await;

    let owner_songs = store.list_songs_for_user(owner, None, 10, 0).await.unwrap();
    assert_eq!(
        owner_songs.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![uuid(103), uuid(102), uuid(101)],
        "newest observed_from first and no rows from another owner"
    );
    assert_eq!(owner_songs[0].station_id, "station-a");
    assert_eq!(owner_songs[0].artist.as_deref(), Some("Repeat"));
    assert_eq!(owner_songs[0].title.as_deref(), Some("One"));
    assert_eq!(owner_songs[0].station_name.as_deref(), Some("Station A"));
    assert_eq!(owner_songs[1].station_name, None);
    assert_eq!(owner_songs[1].raw_title, "Raw Two");
    assert_eq!(owner_songs[1].artist, None);
    assert_eq!(owner_songs[1].title, None);
    assert_eq!(owner_songs[1].observed_until, None);

    let station_songs = store
        .list_songs_for_user(owner, Some("station-a"), 10, 0)
        .await
        .unwrap();
    assert_eq!(
        station_songs.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![uuid(103), uuid(101)],
        "repeat observations from separate sessions stay separate intervals"
    );
    assert!(
        store
            .list_songs_for_user(owner, Some("unknown-station"), 10, 0)
            .await
            .unwrap()
            .is_empty()
    );

    let paged = store.list_songs_for_user(owner, None, 2, 1).await.unwrap();
    assert_eq!(
        paged.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![uuid(102), uuid(101)]
    );

    let stranger_songs = store
        .list_songs_for_user(stranger, None, 10, 0)
        .await
        .unwrap();
    assert_eq!(stranger_songs.len(), 1);
    assert_eq!(stranger_songs[0].station_id, "station-c");

    assert_eq!(
        store.list_songs_for_user(owner, Some(""), 10, 0).await,
        Err(ListeningError::Validation("station_id"))
    );
    assert_eq!(
        store
            .list_songs_for_user(owner, Some("bad\nstation"), 10, 0)
            .await,
        Err(ListeningError::Validation("station_id"))
    );
}

#[tokio::test]
async fn in_memory_reads_are_empty_without_observations_and_tie_break_by_id() {
    let empty = InMemoryListeningStore::new();
    let user = uuid(3);
    assert!(
        empty
            .list_stations_for_user(user, 20, 0)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        empty
            .list_songs_for_user(user, None, 20, 0)
            .await
            .unwrap()
            .is_empty()
    );

    let store = InMemoryListeningStore::new();
    let session_a = uuid(20);
    let session_b = uuid(21);
    let silent = uuid(22);
    store
        .apply(start(session_a, user, "station", ts(1)))
        .await
        .unwrap();
    store
        .apply(start(session_b, user, "station", ts(1)))
        .await
        .unwrap();
    store
        .apply(start(silent, user, "station-silent", ts(1)))
        .await
        .unwrap();
    store
        .apply(title(uuid(0x10), session_a, ts(5), "Low - Id"))
        .await
        .unwrap();
    store
        .apply(title(uuid(0x20), session_b, ts(5), "High - Id"))
        .await
        .unwrap();

    let songs = store.list_songs_for_user(user, None, 10, 0).await.unwrap();
    assert_eq!(
        songs.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![uuid(0x20), uuid(0x10)],
        "equal observed_from ties order by id descending"
    );
    let stations = store.list_stations_for_user(user, 10, 0).await.unwrap();
    assert_eq!(
        stations.len(),
        1,
        "a session without ICY titles yields no station row"
    );
    assert_eq!(stations[0].station_id, "station");
    assert!(
        stations
            .iter()
            .all(|row| row.station_id != "station-silent")
    );
}
