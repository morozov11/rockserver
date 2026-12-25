//! Disposable PostgreSQL tests for recording migration, CHECKs, settings, and cascades.

use std::env;

use rockserver::{
    ha_bridge::{BridgeStore, credential_hash},
    persistence::{PostgresAccountStore, PostgresHaBridgeStore, PostgresRecordingStore},
    recording::{
        NewTrackRecording, OutputFormat, RecordingOutcome, RecordingStore, SourceCodec, StorageMode,
    },
};
use sqlx::PgPool;
use time::Duration;
use uuid::Uuid;

use super::common::{RawRow, base, raw_insert};

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing to a disposable PostgreSQL database"]
async fn postgres_recording_migration_checks_and_account_cascade() {
    let url = env::var("TEST_DATABASE_URL").expect("isolated disposable database URL");
    let accounts = PostgresAccountStore::connect(&url).await.unwrap();
    let store = PostgresRecordingStore::connect(&url).await.unwrap();
    let pool = PgPool::connect(&url).await.unwrap();
    let user = Uuid::new_v4();
    accounts.create_user(user).await.unwrap();

    let table_exists: bool =
        sqlx::query_scalar("SELECT to_regclass('public.track_recordings') IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(table_exists);
    let column: Option<(String, String)> = sqlx::query_as(
        "SELECT data_type, is_nullable FROM information_schema.columns \
         WHERE table_name = 'home_assistant_integrations' AND column_name = 'record_tracks'",
    )
    .fetch_optional(&pool)
    .await
    .unwrap();
    assert_eq!(column, Some(("boolean".into(), "NO".into())));
    let index_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_indexes WHERE indexname = 'track_recordings_user_started_idx'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(index_count, 1);

    let valid = RawRow::valid(user);
    let valid_started = valid.started_at;
    let mut row = valid;
    row.ended_at = valid_started - Duration::seconds(1);
    assert!(
        raw_insert(&pool, &row).await.is_err(),
        "ended_at < started_at"
    );
    let mut row = valid;
    row.raw_title = "";
    assert!(raw_insert(&pool, &row).await.is_err(), "empty raw_title");
    let long_title = "x".repeat(513);
    row.raw_title = &long_title;
    assert!(raw_insert(&pool, &row).await.is_err(), "raw_title > 512");
    let mut row = valid;
    row.raw_title = "bad\ntitle";
    assert!(
        raw_insert(&pool, &row).await.is_err(),
        "raw_title control character CHECK"
    );
    let mut row = valid;
    row.storage_mode = "unknown";
    assert!(raw_insert(&pool, &row).await.is_err(), "storage_mode CHECK");
    let mut row = valid;
    row.source_codec = "vorbis";
    assert!(
        raw_insert(&pool, &row).await.is_err(),
        "passthrough codec CHECK"
    );
    let mut row = valid;
    row.source_codec = "aac";
    row.output_format = "mp3";
    assert!(
        raw_insert(&pool, &row).await.is_err(),
        "passthrough format CHECK"
    );
    let mut row = valid;
    row.output_format = "aac";
    assert!(
        raw_insert(&pool, &row).await.is_err(),
        "extension/format CHECK"
    );
    let mut row = valid;
    row.bitrate_bps = 0;
    assert!(raw_insert(&pool, &row).await.is_err(), "bitrate CHECK");
    let mut row = valid;
    row.duration_ms = 0;
    assert!(raw_insert(&pool, &row).await.is_err(), "duration CHECK");
    let mut row = valid;
    row.byte_size = 0;
    assert!(raw_insert(&pool, &row).await.is_err(), "byte_size CHECK");
    let short_sha = [7_u8; 31];
    let mut row = valid;
    row.sha256 = &short_sha;
    assert!(raw_insert(&pool, &row).await.is_err(), "sha256 CHECK");
    let mut row = valid;
    row.relative_path = "";
    assert!(
        raw_insert(&pool, &row).await.is_err(),
        "empty relative_path"
    );
    let long_path = format!("{}.mp3", "x".repeat(511));
    row.relative_path = &long_path;
    assert!(
        raw_insert(&pool, &row).await.is_err(),
        "relative_path > 512"
    );
    let mut row = valid;
    row.relative_path = "recordings/bad\nname.mp3";
    assert!(raw_insert(&pool, &row).await.is_err(), "control char CHECK");
    let mut row = valid;
    row.relative_path = "recordings/track.aac";
    assert!(raw_insert(&pool, &row).await.is_err(), "extension CHECK");

    let mut row = valid;
    row.storage_mode = "ogg_transcode";
    row.source_codec = "opus";
    row.output_format = "mp3";
    row.bitrate_bps = 192_000;
    // Valid vorbis/opus MP3 192000 transcode rows are accepted.
    row.source_codec = "vorbis";
    assert!(raw_insert(&pool, &row).await.is_ok());
    row.id = Uuid::new_v4();
    row.source_codec = "mp3";
    assert!(
        raw_insert(&pool, &row).await.is_err(),
        "transcode source codec CHECK"
    );
    let mut row = valid;
    row.storage_mode = "ogg_transcode";
    row.source_codec = "opus";
    row.output_format = "aac";
    row.bitrate_bps = 192_000;
    assert!(
        raw_insert(&pool, &row).await.is_err(),
        "transcode output format CHECK"
    );
    let mut row = valid;
    row.storage_mode = "ogg_transcode";
    row.source_codec = "opus";
    row.output_format = "mp3";
    row.bitrate_bps = 128_000;
    assert!(
        raw_insert(&pool, &row).await.is_err(),
        "transcode bitrate CHECK"
    );

    let stored = NewTrackRecording {
        id: Uuid::new_v4(),
        user_id: user,
        station_id: "station-cascade".into(),
        raw_title: "Artist - Cascade".into(),
        artist: Some("Artist".into()),
        title: Some("Cascade".into()),
        storage_mode: StorageMode::Passthrough,
        source_codec: SourceCodec::Mp3,
        output_format: OutputFormat::Mp3,
        bitrate_bps: 128_000,
        started_at: base(),
        ended_at: base() + Duration::seconds(60),
        duration_ms: 60_000,
        byte_size: 960_000,
        sha256: vec![7; 32],
        relative_path: "recordings/cascade/track.mp3".into(),
    };
    store.insert_recording(stored.clone()).await.unwrap();

    let bridge = PostgresHaBridgeStore::from_pool(pool.clone());
    bridge
        .provision(
            user,
            &credential_hash("ha1.recording-cascade"),
            &[],
            "weather.home",
        )
        .await
        .unwrap();
    assert!(store.set_record_tracks_enabled(user, true).await.unwrap());

    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    let remaining: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM track_recordings WHERE user_id = $1), \
                (SELECT count(*) FROM home_assistant_integrations WHERE user_id = $1)",
    )
    .bind(user)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(remaining, (0, 0));
    assert_eq!(
        store
            .insert_recording(NewTrackRecording {
                id: Uuid::new_v4(),
                user_id: user,
                ..stored
            })
            .await
            .unwrap(),
        RecordingOutcome::Ignored,
        "late inserts for a deleted account are ignored"
    );

    accounts.close().await;
    store.close().await;
    pool.close().await;
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing to a disposable PostgreSQL database"]
async fn postgres_recording_settings_follow_active_integration_and_revoke() {
    let url = env::var("TEST_DATABASE_URL").expect("isolated disposable database URL");
    let accounts = PostgresAccountStore::connect(&url).await.unwrap();
    let store = PostgresRecordingStore::connect(&url).await.unwrap();
    let pool = PgPool::connect(&url).await.unwrap();
    let owner = Uuid::new_v4();
    accounts.create_user(owner).await.unwrap();
    let bridge = PostgresHaBridgeStore::from_pool(pool.clone());

    assert!(!store.record_tracks_enabled(owner).await.unwrap());
    assert!(!store.set_record_tracks_enabled(owner, true).await.unwrap());
    assert!(!store.record_tracks_enabled(owner).await.unwrap());

    bridge
        .provision(
            owner,
            &credential_hash("ha1.recording-settings"),
            &[],
            "weather.home",
        )
        .await
        .unwrap();
    assert!(
        !store.record_tracks_enabled(owner).await.unwrap(),
        "default disabled"
    );
    assert!(store.set_record_tracks_enabled(owner, true).await.unwrap());
    assert!(store.record_tracks_enabled(owner).await.unwrap());
    assert!(
        bridge
            .update_selection(owner, &["sensor.room_temperature".into()], "weather.home")
            .await
            .unwrap()
    );
    assert!(
        store.record_tracks_enabled(owner).await.unwrap(),
        "selection changes preserve the recording opt-in"
    );

    bridge.revoke(owner).await.unwrap();
    assert!(!store.record_tracks_enabled(owner).await.unwrap());
    assert!(!store.set_record_tracks_enabled(owner, true).await.unwrap());
    assert!(!store.record_tracks_enabled(owner).await.unwrap());

    bridge
        .provision(
            owner,
            &credential_hash("ha1.recording-reprovision"),
            &[],
            "weather.home",
        )
        .await
        .unwrap();
    assert!(
        !store.record_tracks_enabled(owner).await.unwrap(),
        "re-provisioning resets the opt-in to disabled"
    );
    assert!(store.set_record_tracks_enabled(owner, true).await.unwrap());
    assert!(store.record_tracks_enabled(owner).await.unwrap());

    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    assert!(!store.record_tracks_enabled(owner).await.unwrap());
    assert!(!store.set_record_tracks_enabled(owner, true).await.unwrap());

    accounts.close().await;
    store.close().await;
    pool.close().await;
}
