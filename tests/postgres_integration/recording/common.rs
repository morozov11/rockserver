//! Shared builders for disposable PostgreSQL track-recording integration tests.

use rockserver::recording::{NewTrackRecording, OutputFormat, SourceCodec, StorageMode};
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

/// Formats one instant as RFC 3339 for SQL timestamp casts.
pub(super) fn stamp(instant: OffsetDateTime) -> String {
    instant.format(&Rfc3339).unwrap()
}

/// Shared reference timestamp for deterministic ordering checks.
pub(super) fn base() -> OffsetDateTime {
    OffsetDateTime::UNIX_EPOCH + Duration::days(20_000)
}

/// Builds one valid passthrough MP3 recording for store tests.
pub(super) fn recording(
    id: Uuid,
    user_id: Uuid,
    station_id: &str,
    started_at: OffsetDateTime,
) -> NewTrackRecording {
    NewTrackRecording {
        id,
        user_id,
        station_id: station_id.into(),
        raw_title: "Artist - Title".into(),
        artist: Some("Artist".into()),
        title: Some("Title".into()),
        storage_mode: StorageMode::Passthrough,
        source_codec: SourceCodec::Mp3,
        output_format: OutputFormat::Mp3,
        bitrate_bps: 128_000,
        started_at,
        ended_at: started_at + Duration::seconds(60),
        duration_ms: 60_000,
        byte_size: 960_000,
        sha256: vec![7; 32],
        relative_path: "recordings/catalog/track.mp3".into(),
    }
}

/// Raw SQL row that bypasses domain validation to exercise database CHECK constraints.
#[derive(Clone, Copy)]
pub(super) struct RawRow<'a> {
    pub(super) id: Uuid,
    pub(super) user_id: Uuid,
    pub(super) station_id: &'a str,
    pub(super) raw_title: &'a str,
    pub(super) storage_mode: &'a str,
    pub(super) source_codec: &'a str,
    pub(super) output_format: &'a str,
    pub(super) bitrate_bps: i32,
    pub(super) started_at: OffsetDateTime,
    pub(super) ended_at: OffsetDateTime,
    pub(super) duration_ms: i32,
    pub(super) byte_size: i64,
    pub(super) sha256: &'a [u8],
    pub(super) relative_path: &'a str,
}

impl RawRow<'_> {
    /// Creates a row satisfying every database CHECK constraint.
    pub(super) fn valid(user_id: Uuid) -> Self {
        Self {
            id: Uuid::new_v4(),
            user_id,
            station_id: "station-raw",
            raw_title: "Artist - Title",
            storage_mode: "passthrough",
            source_codec: "mp3",
            output_format: "mp3",
            bitrate_bps: 128_000,
            started_at: base(),
            ended_at: base() + Duration::seconds(60),
            duration_ms: 60_000,
            byte_size: 960_000,
            sha256: &[7; 32],
            relative_path: "recordings/raw/track.mp3",
        }
    }
}

/// Executes a raw insert that bypasses domain validation.
pub(super) async fn raw_insert(
    pool: &sqlx::PgPool,
    row: &RawRow<'_>,
) -> Result<sqlx::postgres::PgQueryResult, sqlx::Error> {
    let started = stamp(row.started_at);
    let ended = stamp(row.ended_at);
    sqlx::query(
        "INSERT INTO track_recordings \
         (id, user_id, station_id, raw_title, storage_mode, source_codec, output_format, \
          bitrate_bps, started_at, ended_at, duration_ms, byte_size, sha256, relative_path) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::timestamptz, $10::timestamptz, $11, $12, $13, $14)",
    )
    .bind(row.id)
    .bind(row.user_id)
    .bind(row.station_id)
    .bind(row.raw_title)
    .bind(row.storage_mode)
    .bind(row.source_codec)
    .bind(row.output_format)
    .bind(row.bitrate_bps)
    .bind(&started)
    .bind(&ended)
    .bind(row.duration_ms)
    .bind(row.byte_size)
    .bind(row.sha256)
    .bind(row.relative_path)
    .execute(pool)
    .await
}
