//! PostgreSQL owner-scoped listening-history read tests.

use std::env;

use rockserver::{
    listening::{ListeningEvent, ListeningStore, parse_artist_title},
    persistence::{PostgresAccountStore, PostgresListeningStore},
};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing to a disposable PostgreSQL database"]
async fn postgres_listening_reads_are_owner_scoped_sorted_filtered_and_named() {
    let database_url = env::var("TEST_DATABASE_URL")
        .expect("set TEST_DATABASE_URL to an isolated PostgreSQL database");
    let accounts = PostgresAccountStore::connect(&database_url).await.unwrap();
    let store = PostgresListeningStore::connect(&database_url)
        .await
        .unwrap();
    let pool = sqlx::PgPool::connect(&database_url).await.unwrap();

    let owner = Uuid::new_v4();
    let stranger = Uuid::new_v4();
    accounts.create_user(owner).await.unwrap();
    accounts.create_user(stranger).await.unwrap();

    let base = OffsetDateTime::UNIX_EPOCH + Duration::days(20_000);
    let station_catalog = format!("listen-catalog-{}", Uuid::new_v4());
    let station_missing = format!("listen-missing-{}", Uuid::new_v4());
    let station_other = format!("listen-other-{}", Uuid::new_v4());
    sqlx::query(
        "INSERT INTO stations \
         (id, source_station_id, name, tags, language, country_code, searchable_text) \
         VALUES ($1, $1, 'Catalog Rock', '{}', 'en', 'US', 'Catalog Rock')",
    )
    .bind(&station_catalog)
    .execute(&pool)
    .await
    .unwrap();

    let make_title = |session: Uuid, id: Uuid, at: OffsetDateTime, raw: &str| {
        let (artist, title) = parse_artist_title(raw);
        ListeningEvent::TitleObserved {
            observation_id: id,
            session_id: session,
            observed_from: at,
            raw_title: raw.into(),
            artist,
            title,
        }
    };

    let session_one = Uuid::new_v4();
    let session_two = Uuid::new_v4();
    let session_three = Uuid::new_v4();
    let session_stranger = Uuid::new_v4();
    store
        .apply(ListeningEvent::SessionStarted {
            session_id: session_one,
            user_id: owner,
            device_id: None,
            station_id: station_catalog.clone(),
            started_at: base,
        })
        .await
        .unwrap();
    store
        .apply(ListeningEvent::SessionStarted {
            session_id: session_two,
            user_id: owner,
            device_id: None,
            station_id: station_catalog.clone(),
            started_at: base + Duration::seconds(10),
        })
        .await
        .unwrap();
    store
        .apply(ListeningEvent::SessionStarted {
            session_id: session_three,
            user_id: owner,
            device_id: None,
            station_id: station_missing.clone(),
            started_at: base + Duration::seconds(100),
        })
        .await
        .unwrap();
    let obs_one = Uuid::new_v4();
    let obs_two = Uuid::new_v4();
    let obs_three = Uuid::new_v4();
    let obs_stranger = Uuid::new_v4();
    let tie_instant = base + Duration::seconds(20);
    store
        .apply(make_title(
            session_one,
            obs_one,
            tie_instant,
            "Artist - First",
        ))
        .await
        .unwrap();
    store
        .apply(make_title(session_two, obs_two, tie_instant, "Raw Second"))
        .await
        .unwrap();
    store
        .apply(make_title(
            session_three,
            obs_three,
            base + Duration::seconds(120),
            "Artist Three - Latest",
        ))
        .await
        .unwrap();
    store
        .apply(ListeningEvent::TitleExpired {
            session_id: session_three,
            observed_until: base + Duration::seconds(150),
        })
        .await
        .unwrap();
    store
        .apply(ListeningEvent::SessionStarted {
            session_id: session_stranger,
            user_id: stranger,
            device_id: None,
            station_id: station_other.clone(),
            started_at: base + Duration::seconds(200),
        })
        .await
        .unwrap();
    store
        .apply(make_title(
            session_stranger,
            obs_stranger,
            base + Duration::seconds(220),
            "Other - Song",
        ))
        .await
        .unwrap();

    let stations = store.list_stations_for_user(owner, 10, 0).await.unwrap();
    assert_eq!(stations.len(), 2);
    assert_eq!(stations[0].station_id, station_missing);
    assert_eq!(stations[0].station_name, None);
    assert_eq!(stations[0].last_observed_at, base + Duration::seconds(120));
    assert_eq!(stations[1].station_id, station_catalog);
    assert_eq!(stations[1].station_name.as_deref(), Some("Catalog Rock"));
    assert_eq!(stations[1].last_observed_at, tie_instant);

    let first_page = store.list_stations_for_user(owner, 1, 0).await.unwrap();
    assert_eq!(first_page.len(), 1);
    assert_eq!(first_page[0].station_id, station_missing);
    let second_page = store.list_stations_for_user(owner, 1, 1).await.unwrap();
    assert_eq!(second_page.len(), 1);
    assert_eq!(second_page[0].station_id, station_catalog);
    assert!(
        store
            .list_stations_for_user(owner, 1, 2)
            .await
            .unwrap()
            .is_empty()
    );

    let stranger_stations = store.list_stations_for_user(stranger, 10, 0).await.unwrap();
    assert_eq!(stranger_stations.len(), 1);
    assert_eq!(stranger_stations[0].station_id, station_other);
    assert_eq!(stranger_stations[0].station_name, None);

    let songs = store.list_songs_for_user(owner, None, 10, 0).await.unwrap();
    assert_eq!(songs.len(), 3);
    assert_eq!(songs[0].id, obs_three);
    assert_eq!(songs[0].station_name, None);
    assert_eq!(songs[0].artist.as_deref(), Some("Artist Three"));
    assert_eq!(songs[0].title.as_deref(), Some("Latest"));
    assert_eq!(songs[0].observed_until, Some(base + Duration::seconds(150)));
    let tied: Vec<Uuid> = songs[1..].iter().map(|row| row.id).collect();
    let mut expected_tied = [obs_one, obs_two];
    expected_tied.sort();
    expected_tied.reverse();
    assert_eq!(
        tied, expected_tied,
        "same observed_from breaks ties by id DESC"
    );
    assert!(
        songs[1..]
            .iter()
            .all(|row| row.station_name.as_deref() == Some("Catalog Rock"),)
    );
    assert!(
        songs[1..]
            .iter()
            .any(|row| row.raw_title == "Raw Second" && row.artist.is_none())
    );

    let filtered = store
        .list_songs_for_user(owner, Some(&station_catalog), 10, 0)
        .await
        .unwrap();
    assert_eq!(filtered.len(), 2);
    assert!(filtered.iter().all(|row| row.station_id == station_catalog));
    assert!(
        store
            .list_songs_for_user(owner, Some("unknown-station"), 10, 0)
            .await
            .unwrap()
            .is_empty()
    );

    let limited = store.list_songs_for_user(owner, None, 2, 0).await.unwrap();
    assert_eq!(limited.len(), 2);
    let next = store.list_songs_for_user(owner, None, 2, 2).await.unwrap();
    assert_eq!(next.len(), 1);

    let stranger_songs = store
        .list_songs_for_user(stranger, None, 10, 0)
        .await
        .unwrap();
    assert_eq!(stranger_songs.len(), 1);
    assert_eq!(stranger_songs[0].id, obs_stranger);
    assert_eq!(stranger_songs[0].station_id, station_other);

    // Removing the catalog station leaves history readable with a null name.
    sqlx::query("DELETE FROM stations WHERE id = $1")
        .bind(&station_catalog)
        .execute(&pool)
        .await
        .unwrap();
    let after_delete = store
        .list_songs_for_user(owner, Some(&station_catalog), 10, 0)
        .await
        .unwrap();
    assert_eq!(after_delete.len(), 2);
    assert!(after_delete.iter().all(|row| row.station_name.is_none()));

    sqlx::query("DELETE FROM users WHERE id = ANY($1)")
        .bind(vec![owner, stranger])
        .execute(&pool)
        .await
        .unwrap();
    accounts.close().await;
    store.close().await;
    pool.close().await;
}
