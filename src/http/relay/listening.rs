//! Per-connection relay ICY tracking and listening-history event emission.

use std::{
    io,
    time::{Duration, Instant},
};

use axum::body::Bytes;
use time::OffsetDateTime;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::listening::{
    ACTIVITY_CHECKPOINT_INTERVAL_SECONDS, EndReason, ListenerIdentity, ListeningEvent,
    ListeningRecorder, TITLE_STALE_AFTER_SECONDS, parse_artist_title,
};

use super::super::recording_tap::RecordingTap;
use super::{RelayState, TitleSnapshot, icy};

/// End cause of one relay pump future, mapped to the persisted technical reason.
enum ConnectionEnd {
    ClientDisconnected,
    UpstreamEnded,
    LifetimeLimit,
}

impl ConnectionEnd {
    fn reason(self) -> EndReason {
        match self {
            Self::ClientDisconnected => EndReason::Disconnected,
            Self::UpstreamEnded => EndReason::UpstreamError,
            Self::LifetimeLimit => EndReason::LifetimeLimit,
        }
    }
}

/// Runs one spawned relay connection until disconnect, upstream end, lifetime limit, or abort.
#[allow(clippy::too_many_arguments)]
pub(super) async fn run_connection(
    mut reader: icy::Reader,
    metaint: Option<usize>,
    wants_icy: bool,
    station_id: String,
    relay: RelayState,
    sender: mpsc::Sender<Result<Bytes, io::Error>>,
    identity: ListenerIdentity,
    recorder: ListeningRecorder,
    lifetime: Duration,
    recording: Option<RecordingTap>,
) {
    let stale_after = time::Duration::new(
        i64::try_from(relay.title_stale.as_secs()).unwrap_or(i64::MAX),
        relay.title_stale.subsec_nanos() as i32,
    );
    let mut tracker = ConnectionTracker::new(identity, station_id.clone(), recorder)
        .with_title_stale(stale_after)
        .with_tap(recording);
    let outcome = {
        let pump_future = pump(
            &mut reader,
            metaint,
            wants_icy,
            &station_id,
            &relay,
            &sender,
            &mut tracker,
        );
        tokio::pin!(pump_future);
        tokio::select! {
            _ = sender.closed() => ConnectionEnd::ClientDisconnected,
            _ = tokio::time::sleep(lifetime) => ConnectionEnd::LifetimeLimit,
            outcome = &mut pump_future => outcome,
        }
    };
    tracker.finish(outcome.reason());
}

/// Keeps only one transport chunk and one ICY block while applying backpressure to a slow client.
async fn pump(
    reader: &mut icy::Reader,
    metaint: Option<usize>,
    wants_icy: bool,
    station_id: &str,
    relay: &RelayState,
    sender: &mpsc::Sender<Result<Bytes, io::Error>>,
    tracker: &mut ConnectionTracker,
) -> ConnectionEnd {
    let mut remaining = metaint.unwrap_or(usize::MAX);
    loop {
        if remaining > 0 {
            match reader.take(remaining.min(16 * 1024)).await {
                Ok(Some(bytes)) => {
                    remaining -= bytes.len();
                    let audio = bytes.clone();
                    if sender.send(Ok(bytes)).await.is_err() {
                        return ConnectionEnd::ClientDisconnected;
                    }
                    tracker.on_audio_delivered(OffsetDateTime::now_utc(), &audio);
                }
                _ => return ConnectionEnd::UpstreamEnded,
            }
            continue;
        }
        let Ok(Some(length)) = reader.exact(1).await else {
            return ConnectionEnd::UpstreamEnded;
        };
        let size = usize::from(length[0]) * 16;
        let Ok(Some(block)) = reader.exact(size).await else {
            return ConnectionEnd::UpstreamEnded;
        };
        if !block.is_empty() {
            let raw_title = icy::raw_title(&block);
            if let Some(title) = raw_title.as_deref() {
                update_snapshot(relay, station_id, title);
            }
            tracker.on_metadata_block(raw_title, OffsetDateTime::now_utc());
        }
        if wants_icy {
            if sender.send(Ok(Bytes::from(length))).await.is_err() {
                return ConnectionEnd::ClientDisconnected;
            }
            if !block.is_empty() && sender.send(Ok(Bytes::from(block))).await.is_err() {
                return ConnectionEnd::ClientDisconnected;
            }
        }
        remaining = metaint.expect("metadata interval exists when remaining reaches zero");
    }
}

/// Updates the bounded process-local latest-title snapshot used by metadata endpoints.
fn update_snapshot(relay: &RelayState, station_id: &str, raw_title: &str) {
    let snapshot = TitleSnapshot {
        raw_title: raw_title.to_owned(),
        observed_at: Instant::now(),
        updated_at: OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .expect("current time is representable"),
    };
    let mut snapshots = relay.titles.lock().expect("title mutex not poisoned");
    if snapshots.len() >= 1024
        && !snapshots.contains_key(station_id)
        && let Some(oldest) = snapshots
            .iter()
            .min_by_key(|(_, item)| item.observed_at)
            .map(|(id, _)| id.clone())
    {
        snapshots.remove(&oldest);
    }
    snapshots.insert(station_id.to_owned(), snapshot.clone());
    drop(snapshots);
    let _ = relay.changes.send((station_id.to_owned(), snapshot));
}

struct OpenTitle {
    raw_title: String,
    observed_from: OffsetDateTime,
    /// Last time this same title was confirmed by a fresh ICY metadata block.
    last_confirmed_at: OffsetDateTime,
}

/// Connection-scoped tracker that emits ordered listening-history events without blocking audio.
struct ConnectionTracker {
    session_id: Uuid,
    identity: ListenerIdentity,
    station_id: String,
    recorder: ListeningRecorder,
    started: bool,
    finalized: bool,
    last_audio_at: Option<OffsetDateTime>,
    last_checkpoint_at: Option<OffsetDateTime>,
    open_title: Option<OpenTitle>,
    tap: Option<RecordingTap>,
    stale_after: time::Duration,
}

impl ConnectionTracker {
    fn new(identity: ListenerIdentity, station_id: String, recorder: ListeningRecorder) -> Self {
        Self {
            session_id: Uuid::new_v4(),
            identity,
            station_id,
            recorder,
            started: false,
            finalized: false,
            last_audio_at: None,
            last_checkpoint_at: None,
            open_title: None,
            tap: None,
            stale_after: time::Duration::seconds(TITLE_STALE_AFTER_SECONDS),
        }
    }

    /// Attaches an optional bounded recording tap fed with the same clean audio/title events.
    fn with_tap(mut self, tap: Option<RecordingTap>) -> Self {
        self.tap = tap;
        self
    }

    /// Overrides the title staleness window (defaults to the shared 120-second window).
    fn with_title_stale(mut self, stale_after: time::Duration) -> Self {
        self.stale_after = stale_after;
        self
    }

    /// Records one delivered clean audio chunk after the listening counters/title expiry ran.
    fn on_audio_delivered(&mut self, now: OffsetDateTime, bytes: &Bytes) {
        self.on_audio_sent(now);
        if let Some(tap) = &self.tap {
            tap.on_audio(bytes);
        }
    }

    fn on_audio_sent(&mut self, now: OffsetDateTime) {
        self.last_audio_at = Some(now);
        if !self.started {
            self.started = true;
            self.last_checkpoint_at = Some(now);
            self.recorder.try_record(ListeningEvent::SessionStarted {
                session_id: self.session_id,
                user_id: self.identity.user_id,
                device_id: self.identity.device_id,
                station_id: self.station_id.clone(),
                started_at: now,
            });
        } else if self
            .last_checkpoint_at
            .is_none_or(|last| now > last && now - last >= checkpoint_interval())
        {
            self.last_checkpoint_at = Some(now);
            self.recorder.try_record(ListeningEvent::SessionActivity {
                session_id: self.session_id,
                last_activity_at: now,
            });
        }
        self.expire_title(now, now);
    }

    fn on_title(&mut self, raw_title: String, now: OffsetDateTime) {
        if !self.started {
            return;
        }
        // The title belongs to the audio segment delivered just before its metadata block.
        let observed_from = self.last_audio_at.unwrap_or(now);
        self.expire_title(now, observed_from);
        if let Some(tap) = &self.tap {
            tap.on_title(Some(raw_title.as_str()), now);
        }
        if let Some(open) = self.open_title.as_mut()
            && open.raw_title == raw_title
        {
            // Repetition confirms the continuous title; only a gap beyond staleness splits it.
            open.last_confirmed_at = now;
            return;
        }
        let (artist, title) = parse_artist_title(&raw_title);
        let observation_id = Uuid::new_v4();
        self.recorder.try_record(ListeningEvent::TitleObserved {
            observation_id,
            session_id: self.session_id,
            observed_from,
            raw_title: raw_title.clone(),
            artist,
            title,
        });
        self.open_title = Some(OpenTitle {
            raw_title,
            observed_from,
            last_confirmed_at: now,
        });
    }

    /// Handles one present metadata block; invalid/empty metadata titles reach only the tap.
    fn on_metadata_block(&mut self, raw_title: Option<String>, now: OffsetDateTime) {
        match raw_title {
            Some(title) => self.on_title(title, now),
            None if self.started => {
                if let Some(tap) = &self.tap {
                    tap.on_title(None, now);
                }
            }
            None => {}
        }
    }

    fn expire_title(&mut self, now: OffsetDateTime, activity_bound: OffsetDateTime) {
        let observed_until = {
            let Some(open) = &self.open_title else {
                return;
            };
            let deadline = open.last_confirmed_at + self.stale_after;
            if now < deadline {
                return;
            }
            deadline.min(activity_bound).max(open.observed_from)
        };
        self.recorder.try_record(ListeningEvent::TitleExpired {
            session_id: self.session_id,
            observed_until,
        });
        if let Some(tap) = &self.tap {
            tap.on_title_expired(now);
        }
        self.open_title = None;
    }

    fn finish(&mut self, end_reason: EndReason) {
        if self.finalized {
            return;
        }
        self.finalized = true;
        if !self.started {
            return;
        }
        let now = OffsetDateTime::now_utc();
        let activity_bound = self.last_audio_at.unwrap_or(now);
        self.expire_title(now, activity_bound);
        if let Some(tap) = &self.tap {
            tap.on_session_end(matches!(end_reason, EndReason::ServerInterrupted), now);
        }
        self.recorder.try_record(ListeningEvent::SessionEnded {
            session_id: self.session_id,
            ended_at: now,
            end_reason,
        });
    }
}

impl Drop for ConnectionTracker {
    fn drop(&mut self) {
        if !self.finalized && self.started {
            self.finish(EndReason::ServerInterrupted);
        }
    }
}

fn checkpoint_interval() -> time::Duration {
    time::Duration::seconds(ACTIVITY_CHECKPOINT_INTERVAL_SECONDS)
}

#[cfg(test)]
#[path = "listening/tests.rs"]
mod tests;
