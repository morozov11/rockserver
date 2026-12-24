//! Shared event builders for PostgreSQL listening-history integration tests.

use rockserver::listening::{ListeningEvent, parse_artist_title};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

/// Formats one instant as RFC 3339 for SQL timestamp casts.
pub(super) fn stamp(instant: OffsetDateTime) -> String {
    instant.format(&Rfc3339).unwrap()
}

/// Builds a `TitleObserved` event with the deterministic domain split.
pub(super) fn title_event(session_id: Uuid, at: OffsetDateTime, raw_title: &str) -> ListeningEvent {
    let (artist, title) = parse_artist_title(raw_title);
    ListeningEvent::TitleObserved {
        observation_id: Uuid::new_v4(),
        session_id,
        observed_from: at,
        raw_title: raw_title.into(),
        artist,
        title,
    }
}
