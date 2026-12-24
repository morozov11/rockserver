//! Domain models, limits, validation, and storage contract for listening history.

use async_trait::async_trait;
use time::OffsetDateTime;
use uuid::Uuid;

/// Maximum opaque station identifier length accepted by listening history.
pub const MAX_STATION_ID_LEN: usize = 256;
/// Maximum raw ICY `StreamTitle` length in Unicode scalar values.
pub const MAX_RAW_TITLE_CHARS: usize = 512;
/// Default bounded event queue capacity for the background writer.
pub const DEFAULT_EVENT_QUEUE_CAPACITY: usize = 1024;
/// Minimum interval between persisted last-activity checkpoints.
pub const ACTIVITY_CHECKPOINT_INTERVAL_SECONDS: i64 = 30;
/// Age after which an open title observation is considered stale.
pub const TITLE_STALE_AFTER_SECONDS: i64 = 120;
/// Idle threshold after which the sweeper interrupts a stuck active session.
pub const SESSION_IDLE_TIMEOUT_SECONDS: i64 = 120;
/// Default page size of owner-scoped listening-history read endpoints.
pub const DEFAULT_LISTENING_PAGE_LIMIT: usize = 20;
/// Maximum page size accepted by owner-scoped listening-history read endpoints.
pub const MAX_LISTENING_PAGE_LIMIT: usize = 50;
/// Maximum offset accepted by owner-scoped listening-history read endpoints.
pub const MAX_LISTENING_PAGE_OFFSET: usize = 10_000;
/// Maximum rows a read-store query may fetch (`requested limit + 1` for `has_more`).
pub const MAX_LISTENING_READ_ROWS: usize = MAX_LISTENING_PAGE_LIMIT + 1;

/// Server-derived listener identity attached to a relay connection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ListenerIdentity {
    /// Verified owning account identifier.
    pub user_id: Uuid,
    /// Verified paired device identifier for native sessions; absent for browser sessions.
    pub device_id: Option<Uuid>,
}

/// Technical reason a relay listening session ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EndReason {
    /// The client closed or disconnected from the stream.
    Disconnected,
    /// The upstream stream ended or failed while relaying.
    UpstreamError,
    /// The server-side maximum connection lifetime expired.
    LifetimeLimit,
    /// The server interrupted or cancelled the session, or the sweeper reclaimed a stuck one.
    ServerInterrupted,
}

impl EndReason {
    /// Returns the canonical bounded storage/logging label.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Disconnected => "disconnected",
            Self::UpstreamError => "upstream_error",
            Self::LifetimeLimit => "lifetime_limit",
            Self::ServerInterrupted => "server_interrupted",
        }
    }
}

/// Owner-scoped station summary derived from observed song titles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListeningStationSummary {
    /// Opaque station identifier from the catalog.
    pub station_id: String,
    /// Current catalog station name when the station row still exists.
    pub station_name: Option<String>,
    /// Latest observed song-title instant for this owner and station.
    pub last_observed_at: OffsetDateTime,
}

/// Owner-scoped song observation returned by the listening-history read API.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListeningSongObservation {
    /// Observation identifier.
    pub id: Uuid,
    /// Opaque station identifier from the owning session.
    pub station_id: String,
    /// Current catalog station name when the station row still exists.
    pub station_name: Option<String>,
    /// Raw untrimmed ICY `StreamTitle` value.
    pub raw_title: String,
    /// Deterministic artist split, when confidently derivable.
    pub artist: Option<String>,
    /// Deterministic track title split, when confidently derivable.
    pub title: Option<String>,
    /// Instant the title interval was first observed.
    pub observed_from: OffsetDateTime,
    /// Instant the title interval closed, or `None` while still open.
    pub observed_until: Option<OffsetDateTime>,
}

/// Persisted relay listening session for one HTTP connection that delivered audio.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListeningSession {
    /// Server-generated session identifier.
    pub id: Uuid,
    /// Account that listened.
    pub user_id: Uuid,
    /// Native device that listened, when the session authenticated with a native bearer.
    pub device_id: Option<Uuid>,
    /// Opaque station identifier from the catalog.
    pub station_id: String,
    /// Instant the first audio chunk was confirmed delivered.
    pub started_at: OffsetDateTime,
    /// Most recent confirmed audio activity instant.
    pub last_activity_at: OffsetDateTime,
    /// Instant the connection closed, when known.
    pub ended_at: Option<OffsetDateTime>,
    /// Technical close reason paired with `ended_at`.
    pub end_reason: Option<EndReason>,
}

impl ListeningSession {
    /// Validates identifier bounds, time ordering, and end-state consistency.
    pub fn validate(&self) -> Result<(), ListeningError> {
        validate_station_id(&self.station_id)?;
        if self.last_activity_at < self.started_at {
            return Err(ListeningError::Validation("last_activity_at"));
        }
        match (self.ended_at, self.end_reason) {
            (None, None) => {}
            (Some(ended_at), Some(_))
                if ended_at >= self.started_at && ended_at >= self.last_activity_at => {}
            _ => return Err(ListeningError::Validation("ended_at")),
        }
        Ok(())
    }
}

/// Persisted interval of one raw ICY `StreamTitle` inside a listening session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackObservation {
    /// Server-generated observation identifier.
    pub id: Uuid,
    /// Owning relay listening session.
    pub listening_session_id: Uuid,
    /// Instant the title was first observed.
    pub observed_from: OffsetDateTime,
    /// Instant the title interval closed, or `None` while still open.
    pub observed_until: Option<OffsetDateTime>,
    /// Raw untrimmed `StreamTitle` value from the ICY block, bounded to 512 characters.
    pub raw_title: String,
    /// Deterministic artist split, when confidently derivable.
    pub artist: Option<String>,
    /// Deterministic track title split, when confidently derivable.
    pub title: Option<String>,
}

impl TrackObservation {
    /// Validates the raw title and interval ordering.
    pub fn validate(&self) -> Result<(), ListeningError> {
        validate_raw_title(&self.raw_title)?;
        if let Some(observed_until) = self.observed_until
            && observed_until < self.observed_from
        {
            return Err(ListeningError::Validation("observed_until"));
        }
        Ok(())
    }
}

/// Ordered listening-history event accepted by the bounded recorder queue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListeningEvent {
    /// A relay connection delivered its first confirmed audio chunk.
    SessionStarted {
        /// Server-generated session identifier.
        session_id: Uuid,
        /// Verified owning account identifier.
        user_id: Uuid,
        /// Verified device identifier, or `None` for browser sessions.
        device_id: Option<Uuid>,
        /// Opaque station identifier.
        station_id: String,
        /// First confirmed audio instant.
        started_at: OffsetDateTime,
    },
    /// Periodic activity checkpoint during real audio transfer.
    SessionActivity {
        /// Target session identifier.
        session_id: Uuid,
        /// Latest confirmed activity instant.
        last_activity_at: OffsetDateTime,
    },
    /// A non-empty ICY title was observed inside the connection.
    TitleObserved {
        /// Server-generated observation identifier.
        observation_id: Uuid,
        /// Owning session identifier.
        session_id: Uuid,
        /// Instant the title was observed.
        observed_from: OffsetDateTime,
        /// Bounded non-empty raw title.
        raw_title: String,
        /// Deterministically split artist, if present.
        artist: Option<String>,
        /// Deterministically split title, if present.
        title: Option<String>,
    },
    /// An open title interval expired because metadata became stale.
    TitleExpired {
        /// Owning session identifier.
        session_id: Uuid,
        /// Upper bound for the closed observation interval.
        observed_until: OffsetDateTime,
    },
    /// A relay connection ended with a technical reason.
    SessionEnded {
        /// Target session identifier.
        session_id: Uuid,
        /// Instant the connection ended.
        ended_at: OffsetDateTime,
        /// Technical end reason.
        end_reason: EndReason,
    },
}

/// Bounded event kind labels used by metrics and logs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventKind {
    /// [`ListeningEvent::SessionStarted`].
    SessionStarted,
    /// [`ListeningEvent::SessionActivity`].
    SessionActivity,
    /// [`ListeningEvent::TitleObserved`].
    TitleObserved,
    /// [`ListeningEvent::TitleExpired`].
    TitleExpired,
    /// [`ListeningEvent::SessionEnded`].
    SessionEnded,
}

impl EventKind {
    /// Returns the bounded lowercase label for metrics and safe logs.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SessionStarted => "session_started",
            Self::SessionActivity => "session_activity",
            Self::TitleObserved => "title_observed",
            Self::TitleExpired => "title_expired",
            Self::SessionEnded => "session_ended",
        }
    }
}

impl ListeningEvent {
    /// Returns the bounded kind label of this event.
    pub const fn kind(&self) -> EventKind {
        match self {
            Self::SessionStarted { .. } => EventKind::SessionStarted,
            Self::SessionActivity { .. } => EventKind::SessionActivity,
            Self::TitleObserved { .. } => EventKind::TitleObserved,
            Self::TitleExpired { .. } => EventKind::TitleExpired,
            Self::SessionEnded { .. } => EventKind::SessionEnded,
        }
    }

    /// Validates domain bounds before persistence.
    pub fn validate(&self) -> Result<(), ListeningError> {
        match self {
            Self::SessionStarted { station_id, .. } => validate_station_id(station_id),
            Self::SessionActivity { .. } => Ok(()),
            Self::TitleObserved { raw_title, .. } => validate_raw_title(raw_title),
            Self::TitleExpired { .. } => Ok(()),
            Self::SessionEnded { .. } => Ok(()),
        }
    }
}

/// Outcome of applying one event to a listening-history store.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecordOutcome {
    /// The event changed stored state.
    Applied,
    /// The event was an idempotent duplicate, stale, or referenced a missing/closed session.
    Ignored,
}

/// Counters reported by one interrupted-session sweep.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SessionSweep {
    /// Active sessions closed as `server_interrupted`.
    pub sessions: u64,
    /// Open title observations closed with their owning sessions.
    pub observations: u64,
}

/// Safe domain failure for listening history; persistence details are never exposed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ListeningError {
    /// Input failed validation; the value names the offending field.
    Validation(&'static str),
    /// The persistence backend failed without exposing raw error text.
    Database,
}

impl std::fmt::Display for ListeningError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Validation(field) => write!(f, "listening history validation failed: {field}"),
            Self::Database => f.write_str("listening history persistence unavailable"),
        }
    }
}

impl std::error::Error for ListeningError {}

/// Persistence boundary for listening history recording and maintenance.
#[async_trait]
pub trait ListeningStore: Send + Sync {
    /// Applies one ordered event with idempotent and stale-event semantics.
    async fn apply(&self, event: ListeningEvent) -> Result<RecordOutcome, ListeningError>;
    /// Closes active sessions whose last activity is older than `stale_before`.
    async fn close_stale_sessions(
        &self,
        stale_before: OffsetDateTime,
    ) -> Result<SessionSweep, ListeningError>;
    /// Returns owner-scoped stations with song observations ordered by
    /// `last_observed_at DESC, station_id ASC`, capped to `limit` rows at `offset`.
    async fn list_stations_for_user(
        &self,
        user_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<ListeningStationSummary>, ListeningError>;
    /// Returns owner-scoped song observations ordered by `observed_from DESC, id DESC`,
    /// optionally filtered to one station, capped to `limit` rows at `offset`.
    async fn list_songs_for_user(
        &self,
        user_id: Uuid,
        station_id: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<ListeningSongObservation>, ListeningError>;
}

/// Validates an internal read-store page window; handlers request `limit + 1` rows.
pub fn validate_listening_read_window(limit: usize, offset: usize) -> Result<(), ListeningError> {
    if limit == 0 || limit > MAX_LISTENING_READ_ROWS {
        return Err(ListeningError::Validation("limit"));
    }
    if offset > MAX_LISTENING_PAGE_OFFSET {
        return Err(ListeningError::Validation("offset"));
    }
    Ok(())
}

/// Validates an opaque station identifier for listening history storage.
pub fn validate_station_id(station_id: &str) -> Result<(), ListeningError> {
    (!station_id.is_empty()
        && station_id.chars().count() <= MAX_STATION_ID_LEN
        && !station_id.chars().any(char::is_control))
    .then_some(())
    .ok_or(ListeningError::Validation("station_id"))
}

/// Validates one raw ICY title for non-emptiness and the 512-character cap.
pub fn validate_raw_title(raw_title: &str) -> Result<(), ListeningError> {
    (!raw_title.is_empty() && raw_title.chars().count() <= MAX_RAW_TITLE_CHARS)
        .then_some(())
        .ok_or(ListeningError::Validation("raw_title"))
}

/// Deterministically splits `"Artist - Title"` on a confident spaced dash separator.
///
/// Only a single unambiguous separator with non-empty trimmed sides produces values;
/// every other shape returns two `None` halves.
pub fn parse_artist_title(raw_title: &str) -> (Option<String>, Option<String>) {
    for separator in [" - ", " – ", " — "] {
        if let Some((artist, title)) = raw_title.split_once(separator) {
            let artist = artist.trim();
            let title = title.trim();
            if !artist.is_empty() && !title.is_empty() {
                return (Some(artist.to_owned()), Some(title.to_owned()));
            }
        }
    }
    (None, None)
}
