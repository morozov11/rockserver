//! Shared fixtures for personal-data unit tests.

use time::OffsetDateTime;
use uuid::Uuid;

use super::*;

/// Primary account identifier used by the sync tests.
pub(super) fn user() -> Uuid {
    Uuid::from_u128(0xA000_0000_0000_0000_0000_0000_0000_0001)
}

/// Secondary account identifier used by the account-isolation tests.
pub(super) fn other_user() -> Uuid {
    Uuid::from_u128(0xA000_0000_0000_0000_0000_0000_0000_0002)
}

/// Deterministic record identifier derived from `n`.
pub(super) fn record(n: u64) -> Uuid {
    Uuid::from_u128(0xB000_0000_0000_0000_0000_0000_0000_0000 + u128::from(n))
}

/// Converts an instant into the domain timestamp wrapper.
pub(super) fn ts(instant: OffsetDateTime) -> Timestamp {
    Timestamp::from_instant(instant)
}

/// Builds a complete favourite upsert for record number `n`.
pub(super) fn favourite(n: u64, updated: OffsetDateTime) -> FavouriteUpsert {
    FavouriteUpsert {
        record_id: record(n),
        station_id: format!("station-{n}"),
        added_at: ts(updated),
        updated_at: ts(updated),
    }
}

/// Builds a complete history upsert for record number `n`.
pub(super) fn history_entry(n: u64, started: OffsetDateTime) -> HistoryUpsert {
    HistoryUpsert {
        record_id: record(n),
        station_id: format!("station-{n}"),
        started_at: ts(started),
        last_played_at: ts(started),
        ended_at: None,
        play_duration_ms: None,
        metadata: None,
        updated_at: ts(started),
    }
}

/// Creates an empty in-memory personal-data store.
pub(super) fn store() -> InMemoryPersonalDataStore {
    InMemoryPersonalDataStore::default()
}
