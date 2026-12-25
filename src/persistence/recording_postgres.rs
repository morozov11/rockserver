//! PostgreSQL persistence for track-recording settings and finalized recording metadata.

use async_trait::async_trait;
use sqlx::{PgPool, postgres::PgPoolOptions};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

use crate::recording::{
    NewTrackRecording, OutputFormat, RecordingError, RecordingOutcome, RecordingStore, SourceCodec,
    StorageMode, TrackRecordingListItem, validate_recording_read_window, validate_station_id,
};

static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!();

/// PostgreSQL track-recording store sharing the migrated account database pool.
#[derive(Clone, Debug)]
pub struct PostgresRecordingStore {
    pool: PgPool,
}

impl PostgresRecordingStore {
    /// Connects a dedicated pool and applies the shared migration sequence.
    pub async fn connect(database_url: &str) -> Result<Self, sqlx::Error> {
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .connect(database_url)
            .await?;
        if let Err(error) = MIGRATOR.run(&pool).await {
            pool.close().await;
            return Err(error.into());
        }
        Ok(Self { pool })
    }

    /// Reuses the account store's already migrated PostgreSQL pool.
    pub fn from_pool(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Closes the underlying pool.
    pub async fn close(&self) {
        self.pool.close().await;
    }
}

#[derive(sqlx::FromRow)]
struct RecordingListRow {
    id: Uuid,
    station_id: String,
    station_name: Option<String>,
    raw_title: String,
    artist: Option<String>,
    title: Option<String>,
    storage_mode: String,
    source_codec: String,
    output_format: String,
    bitrate_bps: i32,
    started_at: String,
    duration_ms: i32,
    byte_size: i64,
    relative_path: String,
}

fn rfc3339(field: &'static str, instant: OffsetDateTime) -> Result<String, RecordingError> {
    instant
        .format(&Rfc3339)
        .map_err(|_| RecordingError::Validation(field))
}

fn database(_: sqlx::Error) -> RecordingError {
    RecordingError::Database
}

fn parse_timestamp(value: &str) -> Result<OffsetDateTime, RecordingError> {
    OffsetDateTime::parse(value, &Rfc3339).map_err(|_| RecordingError::Database)
}

fn parse_storage_mode(value: &str) -> Result<StorageMode, RecordingError> {
    match value {
        "passthrough" => Ok(StorageMode::Passthrough),
        "ogg_transcode" => Ok(StorageMode::OggTranscode),
        _ => Err(RecordingError::Database),
    }
}

fn parse_source_codec(value: &str) -> Result<SourceCodec, RecordingError> {
    match value {
        "mp3" => Ok(SourceCodec::Mp3),
        "aac" => Ok(SourceCodec::Aac),
        "vorbis" => Ok(SourceCodec::Vorbis),
        "opus" => Ok(SourceCodec::Opus),
        _ => Err(RecordingError::Database),
    }
}

fn parse_output_format(value: &str) -> Result<OutputFormat, RecordingError> {
    match value {
        "mp3" => Ok(OutputFormat::Mp3),
        "aac" => Ok(OutputFormat::Aac),
        _ => Err(RecordingError::Database),
    }
}

#[async_trait]
impl RecordingStore for PostgresRecordingStore {
    async fn record_tracks_enabled(&self, user_id: Uuid) -> Result<bool, RecordingError> {
        let enabled: Option<bool> = sqlx::query_scalar(
            "SELECT i.record_tracks FROM home_assistant_integrations i \
             JOIN users u ON u.id = i.user_id \
             WHERE i.user_id = $1 AND i.revoked_at IS NULL AND u.status = 'active'",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(database)?;
        Ok(enabled.unwrap_or(false))
    }

    async fn set_record_tracks_enabled(
        &self,
        user_id: Uuid,
        enabled: bool,
    ) -> Result<bool, RecordingError> {
        let updated = sqlx::query(
            "UPDATE home_assistant_integrations i SET record_tracks = $2 \
             FROM users u WHERE i.user_id = $1 AND i.user_id = u.id \
               AND i.revoked_at IS NULL AND u.status = 'active'",
        )
        .bind(user_id)
        .bind(enabled)
        .execute(&self.pool)
        .await
        .map_err(database)?;
        Ok(updated.rows_affected() == 1)
    }

    async fn insert_recording(
        &self,
        recording: NewTrackRecording,
    ) -> Result<RecordingOutcome, RecordingError> {
        recording.validate()?;
        let started = rfc3339("started_at", recording.started_at)?;
        let ended = rfc3339("ended_at", recording.ended_at)?;
        let inserted = sqlx::query(
            "INSERT INTO track_recordings \
             (id, user_id, station_id, raw_title, artist, title, storage_mode, source_codec, \
              output_format, bitrate_bps, started_at, ended_at, duration_ms, byte_size, sha256, \
              relative_path) \
             SELECT $1, u.id, $3, $4, $5, $6, $7, $8, $9, $10, $11::timestamptz, $12::timestamptz, \
                    $13, $14, $15, $16 \
             FROM users u WHERE u.id = $2 AND u.status = 'active' \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(recording.id)
        .bind(recording.user_id)
        .bind(&recording.station_id)
        .bind(&recording.raw_title)
        .bind(recording.artist.as_deref())
        .bind(recording.title.as_deref())
        .bind(recording.storage_mode.as_str())
        .bind(recording.source_codec.as_str())
        .bind(recording.output_format.as_str())
        .bind(recording.bitrate_bps)
        .bind(&started)
        .bind(&ended)
        .bind(recording.duration_ms)
        .bind(recording.byte_size)
        .bind(recording.sha256.as_slice())
        .bind(&recording.relative_path)
        .execute(&self.pool)
        .await
        .map_err(database)?;
        Ok(if inserted.rows_affected() > 0 {
            RecordingOutcome::Inserted
        } else {
            RecordingOutcome::Ignored
        })
    }

    async fn list_recordings_for_user(
        &self,
        user_id: Uuid,
        station_id: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<TrackRecordingListItem>, RecordingError> {
        validate_recording_read_window(limit, offset)?;
        if let Some(station_id) = station_id {
            validate_station_id(station_id)?;
        }
        let limit = i64::try_from(limit).map_err(|_| RecordingError::Validation("limit"))?;
        let offset = i64::try_from(offset).map_err(|_| RecordingError::Validation("offset"))?;
        let rows: Vec<RecordingListRow> = sqlx::query_as(
            r#"SELECT r.id,
                      r.station_id,
                      st.name AS station_name,
                      r.raw_title,
                      r.artist,
                      r.title,
                      r.storage_mode,
                      r.source_codec,
                      r.output_format,
                      r.bitrate_bps,
                      to_char((r.started_at AT TIME ZONE 'UTC'),
                              'YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS started_at,
                      r.duration_ms,
                      r.byte_size,
                      r.relative_path
               FROM track_recordings r
               LEFT JOIN stations st ON st.id = r.station_id
               WHERE r.user_id = $1
                 AND ($2::text IS NULL OR r.station_id = $2::text)
               ORDER BY r.started_at DESC, r.id DESC
               LIMIT $3 OFFSET $4"#,
        )
        .bind(user_id)
        .bind(station_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(database)?;
        rows.into_iter()
            .map(|row| {
                Ok(TrackRecordingListItem {
                    id: row.id,
                    station_id: row.station_id,
                    station_name: row.station_name,
                    raw_title: row.raw_title,
                    artist: row.artist,
                    title: row.title,
                    storage_mode: parse_storage_mode(&row.storage_mode)?,
                    source_codec: parse_source_codec(&row.source_codec)?,
                    output_format: parse_output_format(&row.output_format)?,
                    bitrate_bps: row.bitrate_bps,
                    started_at: parse_timestamp(&row.started_at)?,
                    duration_ms: row.duration_ms,
                    byte_size: row.byte_size,
                    relative_path: row.relative_path,
                })
            })
            .collect()
    }
}
