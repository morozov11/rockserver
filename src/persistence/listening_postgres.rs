//! PostgreSQL persistence for relay listening sessions and ICY track observations.

use async_trait::async_trait;
use sqlx::{PgPool, postgres::PgPoolOptions};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::listening::{
    ListeningError, ListeningEvent, ListeningSongObservation, ListeningStationSummary,
    ListeningStore, RecordOutcome, SessionSweep, validate_listening_read_window,
    validate_station_id,
};

static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!();

/// PostgreSQL listening-history store sharing the migrated account database pool.
#[derive(Clone, Debug)]
pub struct PostgresListeningStore {
    pool: PgPool,
}

impl PostgresListeningStore {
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

fn rfc3339(instant: OffsetDateTime) -> String {
    instant
        .format(&Rfc3339)
        .expect("current server timestamps are representable")
}

fn database(_: sqlx::Error) -> ListeningError {
    ListeningError::Database
}

fn parse_timestamp(value: &str) -> Result<OffsetDateTime, ListeningError> {
    OffsetDateTime::parse(value, &Rfc3339).map_err(|_| ListeningError::Database)
}

#[async_trait]
impl ListeningStore for PostgresListeningStore {
    async fn apply(&self, event: ListeningEvent) -> Result<RecordOutcome, ListeningError> {
        event.validate()?;
        match event {
            ListeningEvent::SessionStarted {
                session_id,
                user_id,
                device_id,
                station_id,
                started_at,
            } => {
                let started = rfc3339(started_at);
                let inserted = sqlx::query(
                    "INSERT INTO relay_listening_sessions \
                     (id, user_id, device_id, station_id, started_at, last_activity_at) \
                     SELECT $1, u.id, $3, $4, $5::timestamptz, $5::timestamptz \
                     FROM users u WHERE u.id = $2 AND u.status = 'active' \
                     ON CONFLICT (id) DO NOTHING",
                )
                .bind(session_id)
                .bind(user_id)
                .bind(device_id)
                .bind(&station_id)
                .bind(&started)
                .execute(&self.pool)
                .await
                .map_err(database)?;
                Ok(applied_if(inserted.rows_affected()))
            }
            ListeningEvent::SessionActivity {
                session_id,
                last_activity_at,
            } => {
                let activity = rfc3339(last_activity_at);
                let updated = sqlx::query(
                    "UPDATE relay_listening_sessions \
                     SET last_activity_at = GREATEST(last_activity_at, $2::timestamptz) \
                     WHERE id = $1 AND ended_at IS NULL \
                       AND last_activity_at < $2::timestamptz",
                )
                .bind(session_id)
                .bind(&activity)
                .execute(&self.pool)
                .await
                .map_err(database)?;
                Ok(applied_if(updated.rows_affected()))
            }
            ListeningEvent::TitleObserved {
                observation_id,
                session_id,
                observed_from,
                raw_title,
                artist,
                title,
            } => {
                let observed = rfc3339(observed_from);
                let mut tx = self.pool.begin().await.map_err(database)?;
                let active: Option<bool> = sqlx::query_scalar(
                    "SELECT ended_at IS NULL FROM relay_listening_sessions \
                     WHERE id = $1 FOR UPDATE",
                )
                .bind(session_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(database)?;
                if active != Some(true) {
                    return Ok(RecordOutcome::Ignored);
                }
                let open: Option<(Uuid, String, bool)> = sqlx::query_as(
                    "SELECT id, raw_title, observed_from <= $2::timestamptz \
                     FROM listening_track_observations \
                     WHERE listening_session_id = $1 AND observed_until IS NULL \
                     FOR UPDATE",
                )
                .bind(session_id)
                .bind(&observed)
                .fetch_optional(&mut *tx)
                .await
                .map_err(database)?;
                if let Some((open_id, open_title, not_after)) = open {
                    if open_title == raw_title || !not_after {
                        return Ok(RecordOutcome::Ignored);
                    }
                    sqlx::query(
                        "UPDATE listening_track_observations \
                         SET observed_until = $2::timestamptz WHERE id = $1",
                    )
                    .bind(open_id)
                    .bind(&observed)
                    .execute(&mut *tx)
                    .await
                    .map_err(database)?;
                }
                sqlx::query(
                    "INSERT INTO listening_track_observations \
                     (id, listening_session_id, observed_from, raw_title, artist, title) \
                     VALUES ($1, $2, $3::timestamptz, $4, $5, $6)",
                )
                .bind(observation_id)
                .bind(session_id)
                .bind(&observed)
                .bind(&raw_title)
                .bind(&artist)
                .bind(&title)
                .execute(&mut *tx)
                .await
                .map_err(database)?;
                tx.commit().await.map_err(database)?;
                Ok(RecordOutcome::Applied)
            }
            ListeningEvent::TitleExpired {
                session_id,
                observed_until,
            } => {
                let until = rfc3339(observed_until);
                let closed = sqlx::query(
                    "UPDATE listening_track_observations o \
                     SET observed_until = GREATEST(o.observed_from, $2::timestamptz) \
                     FROM relay_listening_sessions s \
                     WHERE o.listening_session_id = $1 AND o.observed_until IS NULL \
                       AND s.id = o.listening_session_id AND s.ended_at IS NULL",
                )
                .bind(session_id)
                .bind(&until)
                .execute(&self.pool)
                .await
                .map_err(database)?;
                Ok(applied_if(closed.rows_affected()))
            }
            ListeningEvent::SessionEnded {
                session_id,
                ended_at,
                end_reason,
            } => {
                let ended = rfc3339(ended_at);
                let mut tx = self.pool.begin().await.map_err(database)?;
                let updated = sqlx::query(
                    "UPDATE relay_listening_sessions \
                     SET ended_at = GREATEST($2::timestamptz, last_activity_at), \
                         end_reason = $3 \
                     WHERE id = $1 AND ended_at IS NULL",
                )
                .bind(session_id)
                .bind(&ended)
                .bind(end_reason.as_str())
                .execute(&mut *tx)
                .await
                .map_err(database)?;
                if updated.rows_affected() == 0 {
                    return Ok(RecordOutcome::Ignored);
                }
                sqlx::query(
                    "UPDATE listening_track_observations o \
                     SET observed_until = GREATEST(o.observed_from, LEAST(s.ended_at, s.last_activity_at)) \
                     FROM relay_listening_sessions s \
                     WHERE o.listening_session_id = $1 AND o.observed_until IS NULL \
                       AND s.id = o.listening_session_id",
                )
                .bind(session_id)
                .execute(&mut *tx)
                .await
                .map_err(database)?;
                tx.commit().await.map_err(database)?;
                Ok(RecordOutcome::Applied)
            }
        }
    }

    async fn close_stale_sessions(
        &self,
        stale_before: OffsetDateTime,
    ) -> Result<SessionSweep, ListeningError> {
        let cutoff = rfc3339(stale_before);
        let (sessions, observations): (i64, i64) = sqlx::query_as(
            "WITH affected AS ( \
                 UPDATE relay_listening_sessions \
                 SET ended_at = last_activity_at, end_reason = 'server_interrupted' \
                 WHERE ended_at IS NULL AND last_activity_at < $1::timestamptz \
                 RETURNING id, last_activity_at \
             ), closed AS ( \
                 UPDATE listening_track_observations o \
                 SET observed_until = GREATEST(o.observed_from, a.last_activity_at) \
                 FROM affected a \
                 WHERE o.listening_session_id = a.id AND o.observed_until IS NULL \
                 RETURNING 1 \
             ) \
             SELECT (SELECT count(*) FROM affected)::bigint, \
                    (SELECT count(*) FROM closed)::bigint",
        )
        .bind(&cutoff)
        .fetch_one(&self.pool)
        .await
        .map_err(database)?;
        Ok(SessionSweep {
            sessions: count_u64(sessions),
            observations: count_u64(observations),
        })
    }

    async fn list_stations_for_user(
        &self,
        user_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<ListeningStationSummary>, ListeningError> {
        validate_listening_read_window(limit, offset)?;
        let limit = i64::try_from(limit).map_err(|_| ListeningError::Validation("limit"))?;
        let offset = i64::try_from(offset).map_err(|_| ListeningError::Validation("offset"))?;
        let rows: Vec<(String, Option<String>, String)> = sqlx::query_as(
            r#"SELECT s.station_id,
                      st.name,
                      to_char((MAX(o.observed_from) AT TIME ZONE 'UTC'),
                              'YYYY-MM-DD"T"HH24:MI:SS.US"Z"')
               FROM listening_track_observations o
               JOIN relay_listening_sessions s ON s.id = o.listening_session_id
               LEFT JOIN stations st ON st.id = s.station_id
               WHERE s.user_id = $1
               GROUP BY s.station_id, st.name
               ORDER BY MAX(o.observed_from) DESC, s.station_id ASC
               LIMIT $2 OFFSET $3"#,
        )
        .bind(user_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(database)?;
        rows.into_iter()
            .map(|(station_id, station_name, observed)| {
                Ok(ListeningStationSummary {
                    station_id,
                    station_name,
                    last_observed_at: parse_timestamp(&observed)?,
                })
            })
            .collect()
    }

    async fn list_songs_for_user(
        &self,
        user_id: Uuid,
        station_id: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<ListeningSongObservation>, ListeningError> {
        validate_listening_read_window(limit, offset)?;
        if let Some(station_id) = station_id {
            validate_station_id(station_id)?;
        }
        let limit = i64::try_from(limit).map_err(|_| ListeningError::Validation("limit"))?;
        let offset = i64::try_from(offset).map_err(|_| ListeningError::Validation("offset"))?;
        let rows: Vec<(
            Uuid,
            String,
            Option<String>,
            String,
            Option<String>,
            Option<String>,
            String,
            Option<String>,
        )> = sqlx::query_as(
            r#"SELECT o.id,
                      s.station_id,
                      st.name,
                      o.raw_title,
                      o.artist,
                      o.title,
                      to_char((o.observed_from AT TIME ZONE 'UTC'),
                              'YYYY-MM-DD"T"HH24:MI:SS.US"Z"'),
                      CASE WHEN o.observed_until IS NULL THEN NULL
                           ELSE to_char((o.observed_until AT TIME ZONE 'UTC'),
                                        'YYYY-MM-DD"T"HH24:MI:SS.US"Z"')
                      END
               FROM listening_track_observations o
               JOIN relay_listening_sessions s ON s.id = o.listening_session_id
               LEFT JOIN stations st ON st.id = s.station_id
               WHERE s.user_id = $1
                 AND ($2::text IS NULL OR s.station_id = $2::text)
               ORDER BY o.observed_from DESC, o.id DESC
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
            .map(
                |(
                    id,
                    station_id,
                    station_name,
                    raw_title,
                    artist,
                    title,
                    observed_from,
                    observed_until,
                )| {
                    Ok(ListeningSongObservation {
                        id,
                        station_id,
                        station_name,
                        raw_title,
                        artist,
                        title,
                        observed_from: parse_timestamp(&observed_from)?,
                        observed_until: observed_until
                            .as_deref()
                            .map(parse_timestamp)
                            .transpose()?,
                    })
                },
            )
            .collect()
    }
}

/// Maps one affected-row count to the idempotent domain outcome.
fn applied_if(rows: u64) -> RecordOutcome {
    if rows > 0 {
        RecordOutcome::Applied
    } else {
        RecordOutcome::Ignored
    }
}

/// Converts a non-negative SQL count to an unsigned counter safely.
fn count_u64(value: i64) -> u64 {
    u64::try_from(value).unwrap_or_default()
}
