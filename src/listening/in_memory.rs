//! Deterministic in-memory listening-history store for unit and relay tests.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use time::OffsetDateTime;
use uuid::Uuid;

use super::domain::{
    EndReason, ListeningError, ListeningEvent, ListeningSession, ListeningSongObservation,
    ListeningStationSummary, ListeningStore, RecordOutcome, SessionSweep, TrackObservation,
    validate_listening_read_window, validate_station_id,
};

#[derive(Default)]
struct State {
    sessions: BTreeMap<Uuid, ListeningSession>,
    observations: BTreeMap<Uuid, TrackObservation>,
    deleted_users: BTreeSet<Uuid>,
    station_names: BTreeMap<String, String>,
}

/// Cloneable deterministic [`ListeningStore`] mirroring the PostgreSQL semantics in memory.
#[derive(Clone, Default)]
pub struct InMemoryListeningStore {
    state: Arc<Mutex<State>>,
}

impl InMemoryListeningStore {
    /// Creates an empty in-memory store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns a snapshot of all stored sessions ordered by identifier.
    pub fn sessions(&self) -> Vec<ListeningSession> {
        self.state
            .lock()
            .expect("listening state mutex is not poisoned")
            .sessions
            .values()
            .cloned()
            .collect()
    }

    /// Returns a snapshot of all stored observations ordered by identifier.
    pub fn observations(&self) -> Vec<TrackObservation> {
        self.state
            .lock()
            .expect("listening state mutex is not poisoned")
            .observations
            .values()
            .cloned()
            .collect()
    }

    /// Sets the catalog name exposed for one station in read results.
    pub fn set_station_name(&self, station_id: impl Into<String>, name: impl Into<String>) {
        let mut state = self
            .state
            .lock()
            .expect("listening state mutex is not poisoned");
        state.station_names.insert(station_id.into(), name.into());
    }

    /// Simulates account hard deletion cascades and blocks late session creation for it.
    pub fn delete_user(&self, user_id: Uuid) {
        let mut state = self
            .state
            .lock()
            .expect("listening state mutex is not poisoned");
        let removed_sessions: BTreeSet<Uuid> = state
            .sessions
            .iter()
            .filter(|(_, session)| session.user_id == user_id)
            .map(|(id, _)| *id)
            .collect();
        state
            .sessions
            .retain(|id, _| !removed_sessions.contains(id));
        state
            .observations
            .retain(|_, observation| !removed_sessions.contains(&observation.listening_session_id));
        state.deleted_users.insert(user_id);
    }
}

#[async_trait]
impl ListeningStore for InMemoryListeningStore {
    async fn apply(&self, event: ListeningEvent) -> Result<RecordOutcome, ListeningError> {
        event.validate()?;
        let mut state = self
            .state
            .lock()
            .expect("listening state mutex is not poisoned");
        let outcome = match event {
            ListeningEvent::SessionStarted {
                session_id,
                user_id,
                device_id,
                station_id,
                started_at,
            } => {
                if state.sessions.contains_key(&session_id)
                    || state.deleted_users.contains(&user_id)
                {
                    RecordOutcome::Ignored
                } else {
                    state.sessions.insert(
                        session_id,
                        ListeningSession {
                            id: session_id,
                            user_id,
                            device_id,
                            station_id,
                            started_at,
                            last_activity_at: started_at,
                            ended_at: None,
                            end_reason: None,
                        },
                    );
                    RecordOutcome::Applied
                }
            }
            ListeningEvent::SessionActivity {
                session_id,
                last_activity_at,
            } => {
                let Some(session) = state.sessions.get_mut(&session_id) else {
                    return Ok(RecordOutcome::Ignored);
                };
                if session.ended_at.is_some() || last_activity_at <= session.last_activity_at {
                    RecordOutcome::Ignored
                } else {
                    session.last_activity_at = last_activity_at;
                    RecordOutcome::Applied
                }
            }
            ListeningEvent::TitleObserved {
                observation_id,
                session_id,
                observed_from,
                raw_title,
                artist,
                title,
            } => {
                let session_active = state
                    .sessions
                    .get(&session_id)
                    .is_some_and(|session| session.ended_at.is_none());
                if !session_active || state.observations.contains_key(&observation_id) {
                    return Ok(RecordOutcome::Ignored);
                }
                let open = state
                    .observations
                    .iter()
                    .find(|(_, observation)| {
                        observation.listening_session_id == session_id
                            && observation.observed_until.is_none()
                    })
                    .map(|(id, observation)| (*id, observation.clone()));
                if let Some((open_id, open_observation)) = open {
                    if open_observation.raw_title == raw_title
                        || observed_from < open_observation.observed_from
                    {
                        return Ok(RecordOutcome::Ignored);
                    }
                    if let Some(current) = state.observations.get_mut(&open_id) {
                        current.observed_until = Some(observed_from);
                    }
                }
                state.observations.insert(
                    observation_id,
                    TrackObservation {
                        id: observation_id,
                        listening_session_id: session_id,
                        observed_from,
                        observed_until: None,
                        raw_title,
                        artist,
                        title,
                    },
                );
                RecordOutcome::Applied
            }
            ListeningEvent::TitleExpired {
                session_id,
                observed_until,
            } => {
                let session_active = state
                    .sessions
                    .get(&session_id)
                    .is_some_and(|session| session.ended_at.is_none());
                if !session_active {
                    return Ok(RecordOutcome::Ignored);
                }
                let open_id = state
                    .observations
                    .iter()
                    .find(|(_, observation)| {
                        observation.listening_session_id == session_id
                            && observation.observed_until.is_none()
                    })
                    .map(|(id, _)| *id);
                let Some(open_id) = open_id else {
                    return Ok(RecordOutcome::Ignored);
                };
                if let Some(observation) = state.observations.get_mut(&open_id) {
                    observation.observed_until =
                        Some(observed_until.max(observation.observed_from));
                }
                RecordOutcome::Applied
            }
            ListeningEvent::SessionEnded {
                session_id,
                ended_at,
                end_reason,
            } => {
                let Some(session_snapshot) = state.sessions.get(&session_id).cloned() else {
                    return Ok(RecordOutcome::Ignored);
                };
                if session_snapshot.ended_at.is_some() {
                    return Ok(RecordOutcome::Ignored);
                }
                let ended_at = ended_at.max(session_snapshot.last_activity_at);
                if let Some(session) = state.sessions.get_mut(&session_id) {
                    session.ended_at = Some(ended_at);
                    session.end_reason = Some(end_reason);
                }
                let close_at = ended_at
                    .min(session_snapshot.last_activity_at)
                    .max(session_snapshot.started_at);
                for observation in state.observations.values_mut() {
                    if observation.listening_session_id == session_id
                        && observation.observed_until.is_none()
                    {
                        observation.observed_until = Some(close_at.max(observation.observed_from));
                    }
                }
                RecordOutcome::Applied
            }
        };
        Ok(outcome)
    }

    async fn close_stale_sessions(
        &self,
        stale_before: OffsetDateTime,
    ) -> Result<SessionSweep, ListeningError> {
        let mut state = self
            .state
            .lock()
            .expect("listening state mutex is not poisoned");
        let stale: Vec<(Uuid, OffsetDateTime)> = state
            .sessions
            .iter()
            .filter(|(_, session)| {
                session.ended_at.is_none() && session.last_activity_at < stale_before
            })
            .map(|(id, session)| (*id, session.last_activity_at))
            .collect();
        let mut sweep = SessionSweep::default();
        for (session_id, last_activity_at) in stale {
            if let Some(session) = state.sessions.get_mut(&session_id) {
                session.ended_at = Some(last_activity_at);
                session.end_reason = Some(EndReason::ServerInterrupted);
                sweep.sessions += 1;
            }
            for observation in state.observations.values_mut() {
                if observation.listening_session_id == session_id
                    && observation.observed_until.is_none()
                {
                    observation.observed_until =
                        Some(last_activity_at.max(observation.observed_from));
                    sweep.observations += 1;
                }
            }
        }
        Ok(sweep)
    }

    async fn list_stations_for_user(
        &self,
        user_id: Uuid,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<ListeningStationSummary>, ListeningError> {
        validate_listening_read_window(limit, offset)?;
        let state = self
            .state
            .lock()
            .expect("listening state mutex is not poisoned");
        let mut latest: BTreeMap<String, OffsetDateTime> = BTreeMap::new();
        for observation in state.observations.values() {
            let Some(session) = state.sessions.get(&observation.listening_session_id) else {
                continue;
            };
            if session.user_id != user_id {
                continue;
            }
            latest
                .entry(session.station_id.clone())
                .and_modify(|instant| {
                    if observation.observed_from > *instant {
                        *instant = observation.observed_from;
                    }
                })
                .or_insert(observation.observed_from);
        }
        let mut rows: Vec<ListeningStationSummary> = latest
            .into_iter()
            .map(|(station_id, last_observed_at)| ListeningStationSummary {
                station_name: state.station_names.get(&station_id).cloned(),
                station_id,
                last_observed_at,
            })
            .collect();
        rows.sort_by(|left, right| {
            right
                .last_observed_at
                .cmp(&left.last_observed_at)
                .then_with(|| left.station_id.cmp(&right.station_id))
        });
        Ok(rows.into_iter().skip(offset).take(limit).collect())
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
        let state = self
            .state
            .lock()
            .expect("listening state mutex is not poisoned");
        let mut rows: Vec<ListeningSongObservation> = state
            .observations
            .values()
            .filter_map(|observation| {
                let session = state.sessions.get(&observation.listening_session_id)?;
                if session.user_id != user_id {
                    return None;
                }
                if let Some(filter) = station_id
                    && session.station_id != filter
                {
                    return None;
                }
                Some(ListeningSongObservation {
                    id: observation.id,
                    station_id: session.station_id.clone(),
                    station_name: state.station_names.get(&session.station_id).cloned(),
                    raw_title: observation.raw_title.clone(),
                    artist: observation.artist.clone(),
                    title: observation.title.clone(),
                    observed_from: observation.observed_from,
                    observed_until: observation.observed_until,
                })
            })
            .collect();
        rows.sort_by(|left, right| {
            right
                .observed_from
                .cmp(&left.observed_from)
                .then_with(|| right.id.cmp(&left.id))
        });
        Ok(rows.into_iter().skip(offset).take(limit).collect())
    }
}
