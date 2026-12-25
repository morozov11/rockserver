//! Unit tests for owner-scoped in-memory track-recording persistence and reads.

use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::tests::{ts, valid_passthrough};
use super::*;

fn recording(
    id: u128,
    user_id: Uuid,
    station_id: &str,
    started_at: OffsetDateTime,
) -> NewTrackRecording {
    let mut row = valid_passthrough(Uuid::from_u128(id), user_id);
    row.station_id = station_id.into();
    row.started_at = started_at;
    row.ended_at = started_at + time::Duration::seconds(60);
    row.raw_title = format!("Artist {id} - Track {id}");
    row.artist = Some(format!("Artist {id}"));
    row.title = Some(format!("Track {id}"));
    row.relative_path = format!("recordings/{station_id}/{id}.mp3");
    row
}

#[tokio::test]
async fn insert_validates_before_persistence_is_idempotent_and_owner_scoped() {
    let store = InMemoryRecordingStore::new();
    let owner = Uuid::from_u128(1);
    let stranger = Uuid::from_u128(2);
    store.create_user(owner);
    store.create_user(stranger);

    assert_eq!(
        store
            .insert_recording(recording(30, Uuid::from_u128(3), "station-a", ts(50)))
            .await
            .unwrap(),
        RecordingOutcome::Ignored,
        "unknown accounts cannot insert recordings"
    );

    let mut invalid = recording(10, owner, "station-a", ts(100));
    invalid.sha256.truncate(31);
    assert_eq!(
        store.insert_recording(invalid).await,
        Err(RecordingError::Validation("sha256"))
    );
    assert!(store.recordings().is_empty());

    let mut first = recording(10, owner, "station-a", ts(100));
    first.raw_title = "Original - Title".into();
    assert_eq!(
        store.insert_recording(first).await.unwrap(),
        RecordingOutcome::Inserted
    );

    let mut duplicate = recording(10, owner, "station-a", ts(999));
    duplicate.raw_title = "Replacement - Title".into();
    assert_eq!(
        store.insert_recording(duplicate).await.unwrap(),
        RecordingOutcome::Ignored
    );
    assert_eq!(
        store
            .insert_recording(recording(20, stranger, "station-a", ts(200)))
            .await
            .unwrap(),
        RecordingOutcome::Inserted
    );
    assert_eq!(
        store
            .insert_recording(recording(10, stranger, "station-a", ts(300)))
            .await
            .unwrap(),
        RecordingOutcome::Ignored,
        "recording identifiers are globally unique"
    );

    let rows = store.recordings();
    assert_eq!(rows.len(), 2);
    let stored = rows
        .iter()
        .find(|row| row.id == Uuid::from_u128(10))
        .unwrap();
    assert_eq!(stored.user_id, owner);
    assert_eq!(stored.station_id, "station-a");
    assert_eq!(stored.raw_title, "Original - Title");
    assert_eq!(stored.storage_mode, StorageMode::Passthrough);
    assert_eq!(stored.source_codec, SourceCodec::Mp3);
    assert_eq!(stored.output_format, OutputFormat::Mp3);
    assert_eq!(stored.bitrate_bps, 128_000);
    assert_eq!(stored.started_at, ts(100));
    assert_eq!(stored.ended_at, ts(160));
    assert_eq!(stored.duration_ms, 60_000);
    assert_eq!(stored.byte_size, 960_000);
    assert_eq!(stored.sha256, vec![7; SHA256_LEN]);
    assert_eq!(stored.relative_path, "recordings/station-a/10.mp3");
    assert!(stored.created_at > OffsetDateTime::UNIX_EPOCH);
}

#[tokio::test]
async fn deleted_account_cascades_recordings_and_settings() {
    let store = InMemoryRecordingStore::new();
    let owner = Uuid::from_u128(1);
    let other = Uuid::from_u128(2);
    store.create_user(owner);
    store.create_user(other);
    store.provision_integration(owner);
    assert!(store.set_record_tracks_enabled(owner, true).await.unwrap());
    store
        .insert_recording(recording(1, owner, "station-a", ts(100)))
        .await
        .unwrap();
    store
        .insert_recording(recording(2, other, "station-a", ts(200)))
        .await
        .unwrap();

    store.delete_user(owner);
    assert!(!store.record_tracks_enabled(owner).await.unwrap());
    assert!(!store.set_record_tracks_enabled(owner, true).await.unwrap());
    store.provision_integration(owner);
    assert!(!store.record_tracks_enabled(owner).await.unwrap());
    assert_eq!(
        store
            .insert_recording(recording(3, owner, "station-a", ts(300)))
            .await
            .unwrap(),
        RecordingOutcome::Ignored,
        "late writes must not resurrect a deleted account's recordings"
    );
    let rows = store.recordings();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].user_id, other);
    assert!(
        store
            .list_recordings_for_user(owner, None, 20, 0)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn soft_deleted_account_keeps_reads_but_rejects_settings_and_inserts() {
    let store = InMemoryRecordingStore::new();
    let owner = Uuid::from_u128(1);
    let other = Uuid::from_u128(2);
    store.create_user(owner);
    store.create_user(other);
    store.provision_integration(owner);
    assert!(store.set_record_tracks_enabled(owner, true).await.unwrap());
    assert_eq!(
        store
            .insert_recording(recording(1, owner, "station-a", ts(100)))
            .await
            .unwrap(),
        RecordingOutcome::Inserted
    );

    store.delete_account(owner);
    assert!(!store.record_tracks_enabled(owner).await.unwrap());
    assert!(!store.set_record_tracks_enabled(owner, true).await.unwrap());
    assert!(!store.set_record_tracks_enabled(owner, false).await.unwrap());
    assert_eq!(
        store
            .insert_recording(recording(2, owner, "station-a", ts(200)))
            .await
            .unwrap(),
        RecordingOutcome::Ignored
    );
    store.provision_integration(owner);
    assert!(!store.record_tracks_enabled(owner).await.unwrap());
    assert!(!store.set_record_tracks_enabled(owner, true).await.unwrap());

    let listed = store
        .list_recordings_for_user(owner, None, 20, 0)
        .await
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, Uuid::from_u128(1));
    assert_eq!(store.recordings().len(), 1);
    assert_eq!(
        store
            .insert_recording(recording(3, other, "station-a", ts(300)))
            .await
            .unwrap(),
        RecordingOutcome::Inserted,
        "soft-deleting one account leaves other active accounts untouched"
    );
}

#[tokio::test]
async fn extreme_timestamps_are_rejected_without_panicking() {
    let id = Uuid::from_u128(1);
    let user = Uuid::from_u128(2);
    let extreme = Date::MIN.midnight().assume_utc();

    let mut case = valid_passthrough(id, user);
    case.started_at = extreme;
    case.ended_at = extreme;
    assert_eq!(
        case.validate(),
        Err(RecordingError::Validation("started_at"))
    );

    let mut case = valid_passthrough(id, user);
    case.ended_at = extreme;
    assert_eq!(case.validate(), Err(RecordingError::Validation("ended_at")));

    let store = InMemoryRecordingStore::new();
    store.create_user(user);
    let mut case = valid_passthrough(id, user);
    case.started_at = extreme;
    case.ended_at = extreme;
    assert_eq!(
        store.insert_recording(case).await,
        Err(RecordingError::Validation("started_at")),
        "in-memory insert rejects unrepresentable timestamps without panicking"
    );
    assert!(store.recordings().is_empty());
}

#[tokio::test]
async fn list_is_owner_scoped_sorted_filtered_named_and_paginated() {
    let store = InMemoryRecordingStore::new();
    let owner = Uuid::from_u128(1);
    let stranger = Uuid::from_u128(2);
    store.create_user(owner);
    store.create_user(stranger);

    let mut latest = recording(0x30, owner, "station-b", ts(200));
    latest.storage_mode = StorageMode::OggTranscode;
    latest.source_codec = SourceCodec::Opus;
    latest.output_format = OutputFormat::Mp3;
    latest.bitrate_bps = OGG_TRANSCODE_BITRATE_BPS;
    latest.relative_path = "recordings/station-b/48.mp3".into();
    for row in [
        latest,
        recording(0x40, owner, "missing-station", ts(150)),
        recording(0x20, owner, "station-a", ts(100)),
        recording(0x10, owner, "station-a", ts(100)),
        recording(0x50, stranger, "station-a", ts(300)),
    ] {
        assert_eq!(
            store.insert_recording(row).await.unwrap(),
            RecordingOutcome::Inserted
        );
    }
    store.set_station_name("station-a", "Station A");
    store.set_station_name("station-b", "Station B");

    let all = store
        .list_recordings_for_user(owner, None, 10, 0)
        .await
        .unwrap();
    assert_eq!(
        all.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![
            Uuid::from_u128(0x30),
            Uuid::from_u128(0x40),
            Uuid::from_u128(0x20),
            Uuid::from_u128(0x10),
        ],
        "started_at DESC and id DESC tie-break exclude another owner's rows"
    );
    assert_eq!(all[0].station_id, "station-b");
    assert_eq!(all[0].station_name.as_deref(), Some("Station B"));
    assert_eq!(all[0].raw_title, "Artist 48 - Track 48");
    assert_eq!(all[0].artist.as_deref(), Some("Artist 48"));
    assert_eq!(all[0].title.as_deref(), Some("Track 48"));
    assert_eq!(all[0].storage_mode, StorageMode::OggTranscode);
    assert_eq!(all[0].source_codec, SourceCodec::Opus);
    assert_eq!(all[0].output_format, OutputFormat::Mp3);
    assert_eq!(all[0].bitrate_bps, OGG_TRANSCODE_BITRATE_BPS);
    assert_eq!(all[0].started_at, ts(200));
    assert_eq!(all[0].duration_ms, 60_000);
    assert_eq!(all[0].byte_size, 960_000);
    assert_eq!(all[0].relative_path, "recordings/station-b/48.mp3");
    assert_eq!(
        all[1].station_name, None,
        "missing catalog station stays nullable"
    );
    assert_eq!(all[2].station_name.as_deref(), Some("Station A"));

    let station_a = store
        .list_recordings_for_user(owner, Some("station-a"), 10, 0)
        .await
        .unwrap();
    assert_eq!(
        station_a.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![Uuid::from_u128(0x20), Uuid::from_u128(0x10)]
    );
    assert!(
        station_a
            .iter()
            .all(|row| row.station_name.as_deref() == Some("Station A"))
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
    assert_eq!(stranger_rows[0].id, Uuid::from_u128(0x50));

    let page = store
        .list_recordings_for_user(owner, None, 2, 1)
        .await
        .unwrap();
    assert_eq!(
        page.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![Uuid::from_u128(0x40), Uuid::from_u128(0x20)]
    );
    let tail = store
        .list_recordings_for_user(owner, None, 2, 3)
        .await
        .unwrap();
    assert_eq!(
        tail.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![Uuid::from_u128(0x10)]
    );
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
    assert!(
        store
            .list_recordings_for_user(
                owner,
                None,
                MAX_RECORDING_READ_ROWS,
                MAX_RECORDING_PAGE_OFFSET
            )
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        store
            .list_recordings_for_user(owner, None, 20, MAX_RECORDING_PAGE_OFFSET + 1)
            .await,
        Err(RecordingError::Validation("offset"))
    );
    for station_id in ["", "bad\nstation", &"x".repeat(MAX_STATION_ID_LEN + 1)] {
        assert_eq!(
            store
                .list_recordings_for_user(owner, Some(station_id), 20, 0)
                .await,
            Err(RecordingError::Validation("station_id"))
        );
    }

    assert!(
        InMemoryRecordingStore::new()
            .list_recordings_for_user(owner, None, 20, 0)
            .await
            .unwrap()
            .is_empty()
    );
}
