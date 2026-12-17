//! Proxy session tests against a trait-level fake of the `stt.v1` contract:
//! the request/response cycle, half-close, cancel, backpressure, and typed errors.
//! Unit tests for the STT client, breaker rules, and the WebSocket proxy session.

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use async_trait::async_trait;
use tokio_stream::{StreamExt, wrappers::ReceiverStream};
use tonic::Status;

use crate::grpc::stt::v1::{
    Error as ErrorEvent, ErrorCode, Ready, ServerEvent, Start, Transcript,
    client_event::Event as ClientEventKind, server_event::Event as ServerEventKind,
};
use crate::providers::stt::SttClientError;
use crate::providers::stt::proxy::{FinishOutcome, ProxyEvent, SttVoiceSession};
use crate::providers::stt::traits::{ClientStream, ServerStream, SttService};

/// Increments a counter when the owned request stream is released.
struct DropCounter(Arc<AtomicUsize>);

impl Drop for DropCounter {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// Trait-level fake of the `stt.v1` service for proxy session tests.
#[derive(Clone)]
struct FakeSttService {
    transcript: Option<String>,
    reject_start: Option<ErrorCode>,
    fail_after_ready: Option<ErrorCode>,
    emit_partials: bool,
    /// Streaming-provider shape: the final arrives on the first audio, before commit.
    final_before_commit: bool,
    consume_requests: bool,
    starts: Arc<Mutex<Vec<Start>>>,
    commits: Arc<Mutex<Vec<i64>>>,
    cancels: Arc<AtomicUsize>,
    stream_drops: Arc<AtomicUsize>,
}

impl FakeSttService {
    fn new(transcript: Option<&str>) -> Self {
        Self {
            transcript: transcript.map(str::to_owned),
            reject_start: None,
            fail_after_ready: None,
            emit_partials: false,
            final_before_commit: false,
            consume_requests: true,
            starts: Arc::new(Mutex::new(Vec::new())),
            commits: Arc::new(Mutex::new(Vec::new())),
            cancels: Arc::new(AtomicUsize::new(0)),
            stream_drops: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn service(self) -> Arc<dyn SttService> {
        Arc::new(self)
    }
}

#[async_trait]
impl SttService for FakeSttService {
    async fn recognize(&self, requests: ClientStream) -> Result<ServerStream, SttClientError> {
        let (tx, rx) = tokio::sync::mpsc::channel::<Result<ServerEvent, Status>>(8);
        let mut requests = Some(requests);
        let this = self.clone();
        tokio::spawn(async move {
            let _release = DropCounter(Arc::clone(&this.stream_drops));
            let server_event = |event| ServerEvent { event: Some(event) };
            if let Some(code) = this.reject_start {
                let _ = tx
                    .send(Ok(server_event(ServerEventKind::Error(ErrorEvent {
                        code: code as i32,
                        message: "language not loaded".to_owned(),
                    }))))
                    .await;
                return;
            }
            let _ = tx
                .send(Ok(server_event(ServerEventKind::Ready(Ready {}))))
                .await;
            if let Some(code) = this.fail_after_ready {
                let _ = tx
                    .send(Ok(server_event(ServerEventKind::Error(ErrorEvent {
                        code: code as i32,
                        message: "providers failed".to_owned(),
                    }))))
                    .await;
                return;
            }
            if !this.consume_requests {
                // Backpressure scenario: the request stream is never polled, so
                // queued audio accumulates only up to the bounded channel.
                std::future::pending::<()>().await;
            }
            let mut final_sent = false;
            if let Some(stream) = requests.as_mut() {
                while let Some(event) = stream.next().await {
                    match event.event {
                        Some(ClientEventKind::Start(start)) => {
                            this.starts.lock().unwrap().push(start);
                        }
                        Some(ClientEventKind::Audio(_))
                            if this.final_before_commit && !final_sent =>
                        {
                            final_sent = true;
                            let _ = tx
                                .send(Ok(server_event(ServerEventKind::Transcript(Transcript {
                                    text: this.transcript.clone().unwrap_or_default(),
                                    is_final: true,
                                    source: None,
                                }))))
                                .await;
                        }
                        Some(ClientEventKind::Commit(commit)) => {
                            this.commits.lock().unwrap().push(commit.deadline_unix_ms);
                            break;
                        }
                        Some(ClientEventKind::Cancel(_)) => {
                            this.cancels.fetch_add(1, Ordering::SeqCst);
                            return;
                        }
                        _ => {}
                    }
                }
            }
            // The contract allows exactly one final per session.
            if let Some(text) = this.transcript.clone()
                && !final_sent
            {
                if this.emit_partials {
                    let _ = tx
                        .send(Ok(server_event(ServerEventKind::Transcript(Transcript {
                            text: format!("{text}…"),
                            is_final: false,
                            source: None,
                        }))))
                        .await;
                }
                let _ = tx
                    .send(Ok(server_event(ServerEventKind::Transcript(Transcript {
                        text,
                        is_final: true,
                        source: None,
                    }))))
                    .await;
            }
        });
        Ok(ServerStream::new(ReceiverStream::new(rx)))
    }

    async fn languages(&self) -> Result<Vec<String>, SttClientError> {
        Ok(vec!["en".to_owned(), "ru".to_owned()])
    }
}

#[tokio::test]
async fn proxy_full_cycle_sends_start_audio_commit_and_half_closes() {
    let fake = FakeSttService::new(Some("calm jazz"));
    let starts = Arc::clone(&fake.starts);
    let commits = Arc::clone(&fake.commits);
    let mut session = SttVoiceSession::start(
        fake.service(),
        "ru".to_owned(),
        16_000,
        Duration::from_secs(10),
    )
    .await
    .unwrap();

    session.push_audio(&[1u8; 32]).await.unwrap();
    session.push_audio(&[2u8; 32]).await.unwrap();
    match session.finish().await {
        FinishOutcome::Completed(updates) => {
            assert_eq!(updates.len(), 1);
            assert!(updates[0].is_final);
            assert_eq!(updates[0].transcript, "calm jazz");
        }
        other => panic!("expected completion, got {other:?}"),
    }

    let start = &starts.lock().unwrap()[0];
    assert_eq!(start.language, "ru");
    assert_eq!(start.sample_rate_hz, 16_000);
    let deadline = commits.lock().unwrap()[0];
    assert!(deadline > 0, "commit carries an absolute unix deadline");
}

#[tokio::test]
async fn proxy_silence_completes_with_an_empty_final_transcript() {
    let fake = FakeSttService::new(Some(""));
    let mut session = SttVoiceSession::start(
        fake.service(),
        "en".to_owned(),
        16_000,
        Duration::from_secs(10),
    )
    .await
    .unwrap();
    session.push_audio(&[0u8; 64]).await.unwrap();
    match session.finish().await {
        FinishOutcome::Completed(updates) => {
            assert_eq!(updates.len(), 1);
            assert!(updates[0].is_final);
            assert!(updates[0].transcript.is_empty());
        }
        other => panic!("expected completion, got {other:?}"),
    }
}

#[tokio::test]
async fn proxy_forwards_partials_then_the_final() {
    let mut fake = FakeSttService::new(Some("jazz"));
    fake.emit_partials = true;
    let mut session = SttVoiceSession::start(
        fake.service(),
        "en".to_owned(),
        16_000,
        Duration::from_secs(10),
    )
    .await
    .unwrap();
    match session.finish().await {
        FinishOutcome::Completed(updates) => {
            assert_eq!(updates.len(), 2);
            assert!(!updates[0].is_final);
            assert!(updates[1].is_final);
        }
        other => panic!("expected completion, got {other:?}"),
    }
}

#[tokio::test]
async fn proxy_start_rejection_surfaces_the_typed_error() {
    let mut fake = FakeSttService::new(None);
    fake.reject_start = Some(ErrorCode::LanguageUnsupported);
    let error = match SttVoiceSession::start(
        fake.service(),
        "de".to_owned(),
        16_000,
        Duration::from_secs(10),
    )
    .await
    {
        Err(error) => error,
        Ok(_) => panic!("expected the session start to fail"),
    };
    assert_eq!(error.event_code(), Some(ErrorCode::LanguageUnsupported));
    assert!(!error.is_transient());
}

#[tokio::test]
async fn proxy_mid_session_error_is_delivered_without_a_final() {
    let mut fake = FakeSttService::new(None);
    fake.fail_after_ready = Some(ErrorCode::ProviderUnavailable);
    let mut session = SttVoiceSession::start(
        fake.service(),
        "en".to_owned(),
        16_000,
        Duration::from_secs(10),
    )
    .await
    .unwrap();
    match session.next_event().await {
        Some(ProxyEvent::Failed(error)) => {
            assert_eq!(error.event_code(), Some(ErrorCode::ProviderUnavailable));
        }
        other => panic!("expected typed failure, got {other:?}"),
    }
    // The stream ends without a final after a typed error.
    assert_eq!(session.next_event().await, None);
}

#[tokio::test]
async fn proxy_cancel_cancels_the_stream_without_a_final() {
    let fake = FakeSttService::new(Some("never delivered"));
    let cancels = Arc::clone(&fake.cancels);
    let drops = Arc::clone(&fake.stream_drops);
    let mut session = SttVoiceSession::start(
        fake.service(),
        "en".to_owned(),
        16_000,
        Duration::from_secs(10),
    )
    .await
    .unwrap();
    session.push_audio(&[0u8; 16]).await.unwrap();
    let before = drops.load(Ordering::SeqCst);
    session.cancel();

    // The service observes the cancel and releases the stream asynchronously.
    tokio::time::timeout(Duration::from_secs(2), async {
        while cancels.load(Ordering::SeqCst) < 1 || drops.load(Ordering::SeqCst) <= before {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("cancel must reach the service and release the recognition stream");
}

#[tokio::test]
async fn proxy_backpressure_bounds_the_request_queue() {
    let mut fake = FakeSttService::new(Some("late"));
    fake.consume_requests = false;
    let mut session = SttVoiceSession::start(
        fake.service(),
        "en".to_owned(),
        16_000,
        Duration::from_secs(10),
    )
    .await
    .unwrap();
    // The bounded queue swallows a bounded number of chunks...
    for _ in 0..8 {
        session.push_audio(&[0u8; 32]).await.unwrap();
    }
    // ...and then applies backpressure instead of buffering unbounded audio.
    let blocked =
        tokio::time::timeout(Duration::from_millis(50), session.push_audio(&[0u8; 32])).await;
    assert!(
        blocked.is_err(),
        "push_audio must block once the queue is full"
    );
}

#[tokio::test]
async fn proxy_early_final_completes_on_commit_without_a_second_final() {
    let mut fake = FakeSttService::new(Some("calm jazz"));
    fake.final_before_commit = true;
    let commits = Arc::clone(&fake.commits);
    let mut session = SttVoiceSession::start(
        fake.service(),
        "en".to_owned(),
        16_000,
        Duration::from_secs(10),
    )
    .await
    .unwrap();

    session.push_audio(&[0u8; 32]).await.unwrap();
    // A streaming provider finalizes by itself while the client is still recording.
    let early = session.next_event().await;
    let ProxyEvent::Transcript {
        text,
        is_final: true,
        source: None,
    } = early.expect("the early final arrives")
    else {
        panic!("expected a final transcript event");
    };
    assert_eq!(text, "calm jazz");

    // Committing later must not wait for a final the contract will never repeat.
    let finished = tokio::time::timeout(Duration::from_millis(500), session.finish()).await;
    match finished.expect("commit completes without waiting for the service") {
        FinishOutcome::Completed(updates) => {
            assert_eq!(updates.len(), 1);
            assert_eq!(updates[0].transcript, "calm jazz");
            assert!(updates[0].is_final);
        }
        other => panic!("expected completion, got {other:?}"),
    }
    // The service reads the queued commit asynchronously.
    tokio::time::timeout(Duration::from_secs(2), async {
        while commits.lock().unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the commit is still forwarded");
}

#[tokio::test]
async fn proxy_cancel_never_blocks_on_a_full_request_queue() {
    let mut fake = FakeSttService::new(Some("late"));
    fake.consume_requests = false;
    let mut session = SttVoiceSession::start(
        fake.service(),
        "en".to_owned(),
        16_000,
        Duration::from_secs(10),
    )
    .await
    .unwrap();
    for _ in 0..8 {
        session.push_audio(&[0u8; 32]).await.unwrap();
    }
    // The queue is full and the service is not reading: a blocking send would hang.
    let started = std::time::Instant::now();
    session.cancel();
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "cancel must return promptly even when the service stalled"
    );
}

/// The commit deadline is computed from the recognition budget at call time.
#[tokio::test]
async fn proxy_commit_deadline_uses_the_recognition_budget() {
    let fake = FakeSttService::new(Some("x"));
    let commits = Arc::clone(&fake.commits);
    let before_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    let mut session = SttVoiceSession::start(
        fake.service(),
        "en".to_owned(),
        16_000,
        Duration::from_secs(10),
    )
    .await
    .unwrap();
    session.finish().await.unwrap_completed();
    let deadline = commits.lock().unwrap()[0];
    assert!(deadline >= before_ms + 9_500, "deadline ≈ now + budget");
    assert!(deadline <= before_ms + 11_000);
}

/// Panics unless the outcome is a completed session; test-only assertion sugar.
trait CompletedOutcome {
    fn unwrap_completed(self);
}

impl CompletedOutcome for FinishOutcome {
    fn unwrap_completed(self) {
        assert!(
            matches!(self, FinishOutcome::Completed(_)),
            "expected completion, got {self:?}"
        );
    }
}
