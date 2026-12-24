//! Bounded event recorder and background writer for listening history.

use std::sync::Arc;

use tokio::sync::mpsc;

use crate::metrics::{
    LISTENING_EVENTS, LISTENING_EVENTS_DROPPED, LISTENING_RECORD_ERRORS, Registry,
};

use super::domain::{
    DEFAULT_EVENT_QUEUE_CAPACITY, ListeningError, ListeningEvent, ListeningStore, RecordOutcome,
};

/// Cloneable producer handle that never blocks the audio path on listening-history persistence.
#[derive(Clone)]
pub struct ListeningRecorder {
    sender: Option<mpsc::Sender<ListeningEvent>>,
    metrics: Arc<Registry>,
}

impl ListeningRecorder {
    /// Creates a no-op recorder used when no durable listening store is configured.
    pub fn noop(metrics: Arc<Registry>) -> Self {
        Self {
            sender: None,
            metrics,
        }
    }

    /// Spawns the single ordered background writer over a bounded queue.
    ///
    /// Must be called from within a Tokio runtime; `capacity` is clamped to at least one.
    /// Queue overflow is recorded in metrics and never blocks or fails the caller.
    pub fn spawn(store: Arc<dyn ListeningStore>, capacity: usize, metrics: Arc<Registry>) -> Self {
        let capacity = capacity.max(1);
        let (sender, receiver) = mpsc::channel(capacity);
        let writer_metrics = Arc::clone(&metrics);
        tokio::spawn(async move {
            writer_loop(store, receiver, writer_metrics).await;
        });
        Self {
            sender: Some(sender),
            metrics,
        }
    }

    /// Enqueues one event without waiting; returns `false` when the bounded queue rejected it.
    ///
    /// A full or closed queue increments the dropped counter and lets audio continue.
    pub fn try_record(&self, event: ListeningEvent) -> bool {
        let kind = event.kind();
        let Some(sender) = &self.sender else {
            return true;
        };
        match sender.try_send(event) {
            Ok(()) => true,
            Err(_) => {
                record_result(&self.metrics, kind.as_str(), "dropped");
                self.metrics.record_counter(
                    &LISTENING_EVENTS_DROPPED,
                    &[("event", kind.as_str())],
                    1,
                );
                false
            }
        }
    }

    /// Returns the default bounded queue capacity used by production wiring.
    pub const fn default_capacity() -> usize {
        DEFAULT_EVENT_QUEUE_CAPACITY
    }
}

async fn writer_loop(
    store: Arc<dyn ListeningStore>,
    mut receiver: mpsc::Receiver<ListeningEvent>,
    metrics: Arc<Registry>,
) {
    while let Some(event) = receiver.recv().await {
        let kind = event.kind().as_str();
        match store.apply(event).await {
            Ok(RecordOutcome::Applied) => record_result(&metrics, kind, "applied"),
            Ok(RecordOutcome::Ignored) => record_result(&metrics, kind, "ignored"),
            Err(error) => {
                record_result(&metrics, kind, "error");
                metrics.record_counter(&LISTENING_RECORD_ERRORS, &[("event", kind)], 1);
                let reason = match error {
                    ListeningError::Validation(_) => "validation",
                    ListeningError::Database => "database",
                };
                // Only bounded enum labels are logged; titles, identities, and URLs never reach logs.
                tracing::warn!(
                    event = kind,
                    reason,
                    "listening history event persistence failed"
                );
            }
        }
    }
}

fn record_result(metrics: &Registry, event: &'static str, result: &'static str) {
    metrics.record_counter(
        &LISTENING_EVENTS,
        &[("event", event), ("result", result)],
        1,
    );
}
