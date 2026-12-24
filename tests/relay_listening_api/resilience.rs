//! Audio resilience tests for failing stores and an overflowing listening queue.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use axum::http::StatusCode;
use rockserver::{
    listening::{ListeningError, ListeningEvent, ListeningStore, RecordOutcome, SessionSweep},
    metrics::{LISTENING_EVENTS_DROPPED, Registry, SnapshotValue},
};
use time::OffsetDateTime;
use tokio::sync::{Mutex, mpsc};
use uuid::Uuid;

use super::common::*;

struct FailingStore;

#[async_trait]
impl ListeningStore for FailingStore {
    async fn apply(&self, _: ListeningEvent) -> Result<RecordOutcome, ListeningError> {
        Err(ListeningError::Database)
    }

    async fn close_stale_sessions(
        &self,
        _: OffsetDateTime,
    ) -> Result<SessionSweep, ListeningError> {
        Ok(SessionSweep::default())
    }

    async fn list_stations_for_user(
        &self,
        _: Uuid,
        _: usize,
        _: usize,
    ) -> Result<Vec<rockserver::listening::ListeningStationSummary>, ListeningError> {
        Ok(vec![])
    }

    async fn list_songs_for_user(
        &self,
        _: Uuid,
        _: Option<&str>,
        _: usize,
        _: usize,
    ) -> Result<Vec<rockserver::listening::ListeningSongObservation>, ListeningError> {
        Ok(vec![])
    }
}

struct BlockingStore {
    entered: mpsc::UnboundedSender<()>,
    release: Mutex<mpsc::Receiver<()>>,
}

#[async_trait]
impl ListeningStore for BlockingStore {
    async fn apply(&self, event: ListeningEvent) -> Result<RecordOutcome, ListeningError> {
        event.validate()?;
        let _ = self.entered.send(());
        let mut release = self.release.lock().await;
        let _ = release.recv().await;
        Ok(RecordOutcome::Applied)
    }

    async fn close_stale_sessions(
        &self,
        _: OffsetDateTime,
    ) -> Result<SessionSweep, ListeningError> {
        Ok(SessionSweep::default())
    }

    async fn list_stations_for_user(
        &self,
        _: Uuid,
        _: usize,
        _: usize,
    ) -> Result<Vec<rockserver::listening::ListeningStationSummary>, ListeningError> {
        Ok(vec![])
    }

    async fn list_songs_for_user(
        &self,
        _: Uuid,
        _: Option<&str>,
        _: usize,
        _: usize,
    ) -> Result<Vec<rockserver::listening::ListeningSongObservation>, ListeningError> {
        Ok(vec![])
    }
}

#[tokio::test]
async fn failing_store_never_interrupts_audio_or_icy_forwarding() {
    let body = {
        let mut bytes = icy_title_segment(b"ABCD", "Artist - Failing Store");
        bytes.extend_from_slice(b"EFGH\x00");
        bytes
    };
    let expected = body.clone();
    let (url, _connections, task) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 4\r\nConnection: close\r\n\r\n",
        body,
        Duration::ZERO,
    )
    .await;
    let router = router_builder_with_listening_store(url, Arc::new(FailingStore)).build();
    let (status, forwarded) = stream_body(&router, Auth::Native, true).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(forwarded, expected);
    tokio::time::sleep(Duration::from_millis(50)).await;
    task.abort();
}

#[tokio::test]
async fn full_queue_drops_events_but_audio_still_reaches_client() {
    let mut body = Vec::new();
    for index in 0..12 {
        body.extend(icy_title_segment(
            b"ABCD",
            &format!("Artist - Track {index}"),
        ));
    }
    let expected_audio = b"ABCD".repeat(12);
    let (url, _connections, task) = scripted_upstream(
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 4\r\nConnection: close\r\n\r\n",
        body,
        Duration::ZERO,
    )
    .await;
    let (entered_tx, _entered_rx) = mpsc::unbounded_channel();
    let (release_tx, release_rx) = mpsc::channel(2);
    let store = Arc::new(BlockingStore {
        entered: entered_tx,
        release: Mutex::new(release_rx),
    });
    let router = router_builder_with_listening_store(url, store)
        .with_listening_queue_capacity(1)
        .build();
    let (status, received) = stream_body(&router, Auth::Native, false).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(received, expected_audio);
    drop(release_tx);
    let dropped = Registry::global()
        .snapshot()
        .into_iter()
        .find(|row| *row.metric == LISTENING_EVENTS_DROPPED)
        .map(|row| row.value);
    assert!(
        matches!(dropped, Some(SnapshotValue::Counter(count)) if count > 0),
        "overflowing bounded queue must be counted in dropped metrics"
    );
    task.abort();
}
