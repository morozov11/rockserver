//! Disposable PostgreSQL tests for recording inserts, reads, sorting, filtering, and isolation.

use std::env;

use rockserver::{
    persistence::{PostgresAccountStore, PostgresRecordingStore},
    recording::{
        MAX_RECORDING_PAGE_OFFSET, MAX_RECORDING_READ_ROWS, OutputFormat, RecordingError,
        RecordingOutcome, RecordingStore, SourceCodec, StorageMode,
    },
};
use time::{Date, Duration};
use uuid::Uuid;

use super::common::{base, recording};

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing to a disposable PostgreSQL database"]
async fn postgres_recording_insert_list_owner_filter_sort_paging_and_names() {
    let url = env::var("TEST_DATABASE_URL").expect("isolated disposable database URL");
    let accounts = PostgresAccountStore::connect(&url).await.unwrap();
    let store = PostgresRecordingStore::connect(&url).await.unwrap();
    let pool = sqlx::PgPool::connect(&url).await.unwrap();

    let owner = Uuid::new_v4();
    let stranger = Uuid::new_v4();
    accounts.create_user(owner).await.unwrap();
    accounts.create_user(stranger).await.unwrap();

    let station_catalog = format!("rec-catalog-{}", Uuid::new_v4());
    let station_missing = format!("rec-missing-{}", Uuid::new_v4());
    sqlx::query(
        "INSERT INTO stations \
         (id, source_station_id, name, tags, language, country_code, searchable_text) \
         VALUES ($1, $1, 'Recording Catalog', '{}', 'en', 'US', 'Recording Catalog')",
    )
    .bind(&station_catalog)
    .execute(&pool)
    .await
    .unwrap();

    let late_id = Uuid::new_v4();
    let tie_a = Uuid::new_v4();
    let tie_b = Uuid::new_v4();
    let missing_id = Uuid::new_v4();
    let stranger_id = Uuid::new_v4();
    let (tie_high, tie_low) = if tie_a > tie_b {
        (tie_a, tie_b)
    } else {
        (tie_b, tie_a)
    };

    let mut late = recording(
        late_id,
        owner,
        &station_catalog,
        base() + Duration::seconds(200),
    );
    late.raw_title = "Late Artist - Late Song".into();
    late.artist = Some("Late Artist".into());
    late.title = Some("Late Song".into());
    late.storage_mode = StorageMode::OggTranscode;
    late.source_codec = SourceCodec::Opus;
    late.output_format = OutputFormat::Mp3;
    late.bitrate_bps = 192_000;
    late.relative_path = "recordings/late.mp3".into();

    let mut missing = recording(
        missing_id,
        owner,
        &station_missing,
        base() + Duration::seconds(150),
    );
    missing.raw_title = "AAC Artist - AAC Song".into();
    missing.artist = Some("AAC Artist".into());
    missing.title = Some("AAC Song".into());
    missing.source_codec = SourceCodec::Aac;
    missing.output_format = OutputFormat::Aac;
    missing.bitrate_bps = 96_000;
    missing.relative_path = "recordings/missing.aac".into();

    let tie_a_row = recording(
        tie_a,
        owner,
        &station_catalog,
        base() + Duration::seconds(100),
    );
    let tie_b_row = recording(
        tie_b,
        owner,
        &station_catalog,
        base() + Duration::seconds(100),
    );
    let stranger_row = recording(
        stranger_id,
        stranger,
        &station_catalog,
        base() + Duration::seconds(300),
    );

    let mut invalid = recording(Uuid::new_v4(), owner, &station_catalog, base());
    invalid.relative_path = "../escape.mp3".into();
    assert_eq!(
        store.insert_recording(invalid).await,
        Err(RecordingError::Validation("relative_path"))
    );
    let extreme = Date::MIN.midnight().assume_utc();
    let mut invalid = recording(Uuid::new_v4(), owner, &station_catalog, extreme);
    invalid.ended_at = extreme;
    assert_eq!(
        store.insert_recording(invalid).await,
        Err(RecordingError::Validation("started_at")),
        "extreme timestamps return validation without panicking"
    );

    for row in [late, missing, tie_a_row, tie_b_row, stranger_row] {
        assert_eq!(
            store.insert_recording(row).await.unwrap(),
            RecordingOutcome::Inserted
        );
    }
    let mut duplicate = recording(late_id, owner, &station_catalog, base());
    duplicate.raw_title = "Replacement - Title".into();
    assert_eq!(
        store.insert_recording(duplicate).await.unwrap(),
        RecordingOutcome::Ignored
    );

    let all = store
        .list_recordings_for_user(owner, None, 10, 0)
        .await
        .unwrap();
    assert_eq!(
        all.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![late_id, missing_id, tie_high, tie_low],
        "started_at DESC, id DESC tie-break and owner isolation"
    );
    assert_eq!(all[0].station_id, station_catalog);
    assert_eq!(all[0].station_name.as_deref(), Some("Recording Catalog"));
    assert_eq!(all[0].raw_title, "Late Artist - Late Song");
    assert_eq!(all[0].artist.as_deref(), Some("Late Artist"));
    assert_eq!(all[0].title.as_deref(), Some("Late Song"));
    assert_eq!(all[0].storage_mode, StorageMode::OggTranscode);
    assert_eq!(all[0].source_codec, SourceCodec::Opus);
    assert_eq!(all[0].output_format, OutputFormat::Mp3);
    assert_eq!(all[0].bitrate_bps, 192_000);
    assert_eq!(all[0].started_at, base() + Duration::seconds(200));
    assert_eq!(all[0].duration_ms, 60_000);
    assert_eq!(all[0].byte_size, 960_000);
    assert_eq!(all[0].relative_path, "recordings/late.mp3");

    assert_eq!(all[1].station_id, station_missing);
    assert_eq!(all[1].station_name, None);
    assert_eq!(all[1].raw_title, "AAC Artist - AAC Song");
    assert_eq!(all[1].storage_mode, StorageMode::Passthrough);
    assert_eq!(all[1].source_codec, SourceCodec::Aac);
    assert_eq!(all[1].output_format, OutputFormat::Aac);
    assert_eq!(all[1].bitrate_bps, 96_000);
    assert_eq!(all[1].relative_path, "recordings/missing.aac");
    assert!(
        all[2..]
            .iter()
            .all(|row| row.station_name.as_deref() == Some("Recording Catalog"))
    );
    assert!(
        all.iter()
            .any(|row| row.id == tie_a && row.raw_title == "Artist - Title")
    );
    assert!(
        all.iter()
            .any(|row| row.id == tie_b && row.raw_title == "Artist - Title")
    );

    let catalog_rows = store
        .list_recordings_for_user(owner, Some(&station_catalog), 10, 0)
        .await
        .unwrap();
    assert_eq!(
        catalog_rows.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![late_id, tie_high, tie_low]
    );
    let missing_rows = store
        .list_recordings_for_user(owner, Some(&station_missing), 10, 0)
        .await
        .unwrap();
    assert_eq!(
        missing_rows.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![missing_id]
    );
    assert!(
        store
            .list_recordings_for_user(owner, Some("unknown-station"), 10, 0)
            .await
            .unwrap()
            .is_empty()
    );

    let stranger_rows = store
        .list_recordings_for_user(stranger, None, 10, 0)
        .await
        .unwrap();
    assert_eq!(stranger_rows.len(), 1);
    assert_eq!(stranger_rows[0].id, stranger_id);
    assert_eq!(
        stranger_rows[0].station_name.as_deref(),
        Some("Recording Catalog")
    );
    let stranger_filtered = store
        .list_recordings_for_user(stranger, Some(&station_catalog), 10, 0)
        .await
        .unwrap();
    assert_eq!(stranger_filtered.len(), 1);
    assert_eq!(stranger_filtered[0].id, stranger_id);

    let page = store
        .list_recordings_for_user(owner, None, 2, 1)
        .await
        .unwrap();
    assert_eq!(
        page.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![missing_id, tie_high]
    );
    let tail = store
        .list_recordings_for_user(owner, None, 1, 3)
        .await
        .unwrap();
    assert_eq!(tail.len(), 1);
    assert_eq!(tail[0].id, tie_low);
    assert!(
        store
            .list_recordings_for_user(owner, None, 2, 4)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        store
            .list_recordings_for_user(owner, None, MAX_RECORDING_READ_ROWS, 0)
            .await
            .unwrap()
            .len(),
        4
    );
    assert_eq!(
        store.list_recordings_for_user(owner, None, 0, 0).await,
        Err(RecordingError::Validation("limit"))
    );
    assert_eq!(
        store
            .list_recordings_for_user(owner, None, MAX_RECORDING_READ_ROWS + 1, 0)
            .await,
        Err(RecordingError::Validation("limit"))
    );
    assert_eq!(
        store
            .list_recordings_for_user(owner, None, 20, MAX_RECORDING_PAGE_OFFSET + 1)
            .await,
        Err(RecordingError::Validation("offset"))
    );
    assert!(
        store
            .list_recordings_for_user(owner, None, 20, MAX_RECORDING_PAGE_OFFSET)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        store.list_recordings_for_user(owner, Some(""), 20, 0).await,
        Err(RecordingError::Validation("station_id"))
    );

    sqlx::query("DELETE FROM stations WHERE id = $1")
        .bind(&station_catalog)
        .execute(&pool)
        .await
        .unwrap();
    let after_station_delete = store
        .list_recordings_for_user(owner, None, 10, 0)
        .await
        .unwrap();
    assert_eq!(after_station_delete.len(), 4);
    assert!(
        after_station_delete
            .iter()
            .all(|row| row.station_name.is_none()),
        "deleted catalog stations keep recordings readable with a null name"
    );

    sqlx::query("DELETE FROM users WHERE id = ANY($1)")
        .bind(vec![owner, stranger])
        .execute(&pool)
        .await
        .unwrap();
    accounts.close().await;
    store.close().await;
    pool.close().await;
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing to a disposable PostgreSQL database"]
async fn postgres_recording_null_artist_and_title_round_trip() {
    let url = env::var("TEST_DATABASE_URL").expect("isolated disposable database URL");
    let accounts = PostgresAccountStore::connect(&url).await.unwrap();
    let store = PostgresRecordingStore::connect(&url).await.unwrap();
    let pool = sqlx::PgPool::connect(&url).await.unwrap();
    let owner = Uuid::new_v4();
    accounts.create_user(owner).await.unwrap();

    let station_missing = format!("rec-null-{}", Uuid::new_v4());
    let id = Uuid::new_v4();
    let mut row = recording(id, owner, &station_missing, base());
    row.raw_title = "Raw Only - Title".into();
    row.artist = None;
    row.title = None;
    row.relative_path = "recordings/null-meta/track.mp3".into();
    assert_eq!(
        store.insert_recording(row).await.unwrap(),
        RecordingOutcome::Inserted
    );
    let raw: (Option<String>, Option<String>) =
        sqlx::query_as("SELECT artist, title FROM track_recordings WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(raw, (None, None));

    let rows = store
        .list_recordings_for_user(owner, None, 10, 0)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, id);
    assert_eq!(rows[0].raw_title, "Raw Only - Title");
    assert_eq!(rows[0].artist, None);
    assert_eq!(rows[0].title, None);
    assert_eq!(rows[0].station_id, station_missing);
    assert_eq!(rows[0].station_name, None);

    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    accounts.close().await;
    store.close().await;
    pool.close().await;
}
