//! WebSocket-to-`Recognize` proxy session with bounded queues and half-close semantics.
//!
//! One [`SttVoiceSession`] drives a single bidirectional `stt.v1` stream on behalf of
//! one public voice WebSocket: audio chunks flow through a bounded request queue
//! (backpressure propagates to the socket reader), service events flow back through a
//! bounded event queue, `Commit` half-closes the request side while the service still
//! delivers the final transcript, and [`SttVoiceSession::cancel`] tears the stream down
//! without waiting for a final.

use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use tokio::sync::mpsc;
use tokio_stream::{StreamExt, wrappers::ReceiverStream};

use crate::grpc::stt::v1::{
    ClientEvent, Commit, ServerEvent, Start, client_event::Event as ClientEventKind,
    server_event::Event as ServerEventKind,
};
use crate::voice::TranscriptUpdate;

use super::error::SttClientError;
use super::traits::{ClientStream, ServerStream, SttService};

/// Bounded pending-audio queue: at most 8 public chunks (32 KiB each) may sit between
/// the WebSocket reader and the service before the reader is slowed down.
const REQUEST_QUEUE_CAPACITY: usize = 8;
/// Bounded pending-event queue between the service and the WebSocket writer.
const EVENT_QUEUE_CAPACITY: usize = 16;
/// Upper bound for draining a failure the forwarder may have queued on a dead stream.
const FAILURE_DRAIN_TIMEOUT: Duration = Duration::from_millis(500);

/// One service event surfaced to the public voice transport.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProxyEvent {
    /// The service accepted `Start` and is ready to receive audio.
    Ready,
    /// Partial (`is_final == false`) or final transcript from the service.
    Transcript {
        /// Recognized text accumulated so far.
        text: String,
        /// Whether the service considers this utterance complete.
        is_final: bool,
        /// Recognition source the service attached to this transcript.
        source: Option<RecognitionSource>,
    },
    /// The service rejected the session or the transport failed mid-stream.
    Failed(SttClientError),
}

/// Provider/model label the STT service attached to one transcript.
///
/// Bounded copies of the service-reported `Source` fields; the recognition
/// origin is always the service (`stt_service`), unlike client-claimed
/// transcripts of the JSON endpoint.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecognitionSource {
    /// Provider identifier, for example `yandex_speechkit_v1`.
    pub provider: String,
    /// Model identifier the provider recognized with.
    pub model: String,
    /// Whether the service used its fallback provider.
    pub fallback_used: bool,
}

/// Bounds and copies one service-reported source; `None` fields stay unreported.
fn recognition_source(source: Option<crate::grpc::stt::v1::Source>) -> Option<RecognitionSource> {
    let source = source?;
    let bounded = |value: &str| -> String { value.chars().take(64).collect() };
    Some(RecognitionSource {
        provider: bounded(&source.provider),
        model: bounded(&source.model),
        fallback_used: source.fallback_used,
    })
}

/// Terminal outcome of a committed session (`Commit` + half-close + await final).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FinishOutcome {
    /// The service delivered its single final transcript; earlier partials included.
    Completed(Vec<TranscriptUpdate>),
    /// The service failed, or the stream ended without delivering a final.
    Failed(SttClientError),
}

/// Live proxy session over one `Recognize` stream.
///
/// Finish or cancel a session explicitly. Dropping it without either also
/// releases the recognition stream without a final, so every transport exit path
/// (client disconnect, protocol error, limit breach) cancels the service call.
pub struct SttVoiceSession {
    requests: Option<mpsc::Sender<ClientEvent>>,
    events: mpsc::Receiver<ProxyEvent>,
    /// Forward-task handle, aborted when the session is released without a final.
    forwarder: Option<tokio::task::JoinHandle<()>>,
    recognition_budget: Duration,
    /// The contract's single final, when it already arrived before `Commit`.
    final_transcript: Option<String>,
    /// Recognition source the service attached to the final transcript.
    final_source: Option<RecognitionSource>,
}

impl SttVoiceSession {
    /// Opens a session: sends `Start`, establishes the stream, and waits for `Ready`.
    ///
    /// Contract §4: the first client event must be `Start`; the service answers `Ready`,
    /// or rejects the session with a typed `Error` (for example `LANGUAGE_UNSUPPORTED`),
    /// which is surfaced here so callers fail fast before streaming audio.
    pub async fn start(
        service: Arc<dyn SttService>,
        language: String,
        sample_rate_hz: u32,
        recognition_budget: Duration,
    ) -> Result<Self, SttClientError> {
        let start = ClientEvent {
            event: Some(ClientEventKind::Start(Start {
                language,
                sample_rate_hz,
            })),
        };
        let (request_tx, request_rx) = mpsc::channel::<ClientEvent>(REQUEST_QUEUE_CAPACITY);
        let requests = tokio_stream::once(start).chain(ReceiverStream::new(request_rx));
        let server_stream = service.recognize(ClientStream::new(requests)).await?;
        let (event_tx, event_rx) = mpsc::channel::<ProxyEvent>(EVENT_QUEUE_CAPACITY);
        let forwarder = tokio::spawn(forward_server_events(server_stream, event_tx));
        let mut session = Self {
            requests: Some(request_tx),
            events: event_rx,
            forwarder: Some(forwarder),
            recognition_budget,
            final_transcript: None,
            final_source: None,
        };
        match session.next_event().await {
            Some(ProxyEvent::Ready) => Ok(session),
            // A streaming provider may emit a transcript ahead of `Ready`.
            Some(ProxyEvent::Transcript { .. }) => Ok(session),
            Some(ProxyEvent::Failed(error)) => Err(error),
            None => Err(SttClientError::transient("STT stream ended before Ready")),
        }
    }

    /// Queues one already size-validated PCM chunk; blocks while the request queue is full.
    ///
    /// Backpressure is the bounded queue itself: audio never accumulates in the proxy
    /// beyond [`REQUEST_QUEUE_CAPACITY`] chunks, so the caller's operation timeout
    /// bounds how long a stalled service can hold the socket reader.
    pub async fn push_audio(&mut self, audio: &[u8]) -> Result<(), SttClientError> {
        let request = ClientEvent {
            event: Some(ClientEventKind::Audio(audio.to_vec())),
        };
        match &self.requests {
            Some(sender) if sender.send(request).await.is_ok() => Ok(()),
            // The request side is already closed or the stream is gone: prefer the
            // failure the forwarder queued over the generic description.
            _ => Err(self
                .pending_failure()
                .await
                .unwrap_or_else(|| SttClientError::transient("STT stream ended before commit"))),
        }
    }

    /// Waits for the next service event; `None` once the stream has ended.
    ///
    /// A final transcript is remembered (with its recognition source) so a
    /// streaming provider's early final still completes the session when the
    /// caller commits later.
    pub async fn next_event(&mut self) -> Option<ProxyEvent> {
        let event = self.events.recv().await;
        if let Some(ProxyEvent::Transcript {
            text,
            is_final: true,
            source,
        }) = &event
        {
            self.final_transcript = Some(text.clone());
            self.final_source = source.clone();
        }
        event
    }

    /// Finalizes the session: sends `Commit`, half-closes the request stream (the
    /// contract expects the client to stop sending after `Commit`), and awaits the
    /// single final transcript, a typed error, or stream end.
    pub async fn finish(&mut self) -> FinishOutcome {
        let early_final = self.final_transcript.clone();
        let committed = match &self.requests {
            Some(sender) => {
                let commit = ClientEvent {
                    event: Some(ClientEventKind::Commit(Commit {
                        deadline_unix_ms: unix_ms_after(self.recognition_budget),
                    })),
                };
                sender.send(commit).await.is_ok()
            }
            None => true,
        };
        if !committed && early_final.is_none() {
            // The service already ended the stream, usually right after a typed
            // error: report that reason instead of the generic description.
            return FinishOutcome::Failed(
                self.pending_failure()
                    .await
                    .unwrap_or_else(|| SttClientError::transient("STT stream ended before commit")),
            );
        }
        // Half-close: dropping the only sender ends the request stream; the service
        // still delivers its final on the response stream (fixed in E7-S).
        self.requests = None;
        // A streaming provider may finalize before the client commits; the contract
        // allows exactly one final, so waiting for a second one would only time out.
        if let Some(transcript) = early_final {
            return FinishOutcome::Completed(vec![TranscriptUpdate {
                transcript,
                is_final: true,
            }]);
        }
        let mut updates = Vec::new();
        loop {
            match self.next_event().await {
                Some(ProxyEvent::Transcript {
                    text,
                    is_final,
                    source: _,
                }) => {
                    updates.push(TranscriptUpdate {
                        transcript: text,
                        is_final,
                    });
                    if is_final {
                        return FinishOutcome::Completed(updates);
                    }
                }
                Some(ProxyEvent::Failed(error)) => return FinishOutcome::Failed(error),
                Some(ProxyEvent::Ready) => {}
                None => {
                    return FinishOutcome::Failed(SttClientError::transient(
                        "STT stream ended without a final transcript",
                    ));
                }
            }
        }
    }

    /// Recognition source the service attached to the final transcript of this
    /// session; `None` until a final arrived or when the service did not report
    /// one. Read after [`Self::finish`] returned `Completed`.
    pub fn last_final_source(&self) -> Option<RecognitionSource> {
        self.final_source.clone()
    }

    /// Cancels the session without a final: a best-effort `Cancel` event, then an
    /// immediate release of the stream.
    ///
    /// The `Cancel` is only queued when the request queue has room, so a stalled
    /// service can never delay the call; the release then drops the response
    /// stream, which cancels the gRPC call just like a client disconnect.
    pub fn cancel(self) {
        let mut this = self;
        if let Some(sender) = &this.requests {
            let cancel = ClientEvent {
                event: Some(ClientEventKind::Cancel(Default::default())),
            };
            let _ = sender.try_send(cancel);
        }
        this.release();
    }

    /// Closes both proxy queues and stops the forwarder, ending the service call.
    fn release(&mut self) {
        self.requests = None;
        self.events.close();
        if let Some(forwarder) = self.forwarder.take() {
            forwarder.abort();
        }
    }

    /// Waits briefly for a failure event queued by the forward task.
    ///
    /// Events queued ahead of the failure on an already-dead stream carry no usable
    /// result and are skipped.
    async fn pending_failure(&mut self) -> Option<SttClientError> {
        tokio::time::timeout(FAILURE_DRAIN_TIMEOUT, async {
            loop {
                match self.events.recv().await {
                    Some(ProxyEvent::Failed(error)) => return Some(error),
                    Some(_) => continue,
                    None => return None,
                }
            }
        })
        .await
        .unwrap_or_default()
    }
}

impl Drop for SttVoiceSession {
    fn drop(&mut self) {
        self.release();
    }
}

/// Current wall-clock time plus `budget`, as the contract's absolute unix deadline in ms.
fn unix_ms_after(budget: Duration) -> i64 {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or_default();
    now_ms.saturating_add(budget.as_millis() as i64)
}

/// Pumps the service response stream into the bounded event queue.
///
/// The task exits when the stream ends, on the first typed error, or as soon as the
/// session stops reading events (the send fails); dropping the stream cancels the
/// gRPC call, so no transcript can arrive after the session is released.
async fn forward_server_events(mut stream: ServerStream, events: mpsc::Sender<ProxyEvent>) {
    while let Some(item) = stream.next().await {
        let event = match item {
            Ok(ServerEvent {
                event: Some(ServerEventKind::Ready(_)),
            }) => ProxyEvent::Ready,
            Ok(ServerEvent {
                event: Some(ServerEventKind::Transcript(transcript)),
            }) => ProxyEvent::Transcript {
                text: transcript.text,
                is_final: transcript.is_final,
                source: recognition_source(transcript.source),
            },
            Ok(ServerEvent {
                event: Some(ServerEventKind::Error(error)),
            }) => {
                let code = crate::grpc::stt::v1::ErrorCode::try_from(error.code)
                    .unwrap_or(crate::grpc::stt::v1::ErrorCode::Unspecified);
                let _ = events
                    .send(ProxyEvent::Failed(SttClientError::from_event_error(code)))
                    .await;
                break;
            }
            // Events added by a newer contract are skipped; the contract is additive here.
            Ok(_) => continue,
            Err(status) => {
                let _ = events
                    .send(ProxyEvent::Failed(SttClientError::from_status(
                        "Recognize stream",
                        &status,
                    )))
                    .await;
                break;
            }
        };
        if events.send(event).await.is_err() {
            break;
        }
    }
}
