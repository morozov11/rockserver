//! Client tests against an in-process tonic server of `stt.v1`: authentication,
//! deadlines, circuit-breaker rules, and error classification.
//! Unit tests for the STT client, breaker rules, and the WebSocket proxy session.

use std::{
    net::SocketAddr,
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use async_trait::async_trait;
use tokio_stream::{
    Stream, StreamExt,
    wrappers::{ReceiverStream, TcpListenerStream},
};
use tonic::{Request, Response, Status, transport::Server};

use crate::grpc::stt::v1::{
    ClientEvent, Error as ErrorEvent, ErrorCode, LanguagesRequest, LanguagesResponse, Ready,
    ServerEvent, Transcript,
    client_event::Event as ClientEventKind,
    recognizer_server::{Recognizer, RecognizerServer},
    server_event::Event as ServerEventKind,
};
use crate::providers::stt::SttClientError;
use crate::providers::stt::client::SttClient;
use crate::providers::stt::config::SttConfig;
use crate::providers::stt::error::SttFailure;
use crate::providers::stt::proxy::{FinishOutcome, SttVoiceSession};
use crate::providers::stt::traits::SttService;

const TEST_TOKEN: &str = "test-stt-token";

// ---------------------------------------------------------------------------
// In-process tonic service (client tests)
// ---------------------------------------------------------------------------

/// Scripted `stt.v1` server exercising auth, deadlines, and breaker rules.
#[derive(Clone, Default)]
struct ScriptedSttServer {
    /// Raw statuses returned at stream establishment, one per call.
    establishment_failures: Arc<Mutex<Vec<Status>>>,
    /// When set, the first response event is a typed `Error` instead of `Ready`.
    reject_with_event: Arc<Mutex<Option<ErrorCode>>>,
    /// When set, the stream yields `Ready` and then a raw transport error.
    midstream_failure: Arc<Mutex<Option<Status>>>,
    /// When set, every stream yields `Ready` and then this typed `Error` event.
    typed_after_ready: Arc<Mutex<Option<ErrorCode>>>,
    recognize_calls: Arc<AtomicUsize>,
    observed_grpc_timeouts: Arc<AtomicUsize>,
}

impl ScriptedSttServer {
    fn check_auth(metadata: &tonic::metadata::MetadataMap) -> Result<(), Status> {
        let expected = format!("Bearer {TEST_TOKEN}");
        let auth = metadata.get("authorization").and_then(|v| v.to_str().ok());
        if auth != Some(expected.as_str()) {
            return Err(Status::unauthenticated("unauthorized"));
        }
        if metadata.get("x-correlation-id").is_none() {
            return Err(Status::internal("missing correlation id"));
        }
        Ok(())
    }
}

type RecognizeStream = Pin<Box<dyn Stream<Item = Result<ServerEvent, Status>> + Send + 'static>>;

#[async_trait]
impl Recognizer for ScriptedSttServer {
    type RecognizeStream = RecognizeStream;

    async fn recognize(
        &self,
        request: Request<tonic::Streaming<ClientEvent>>,
    ) -> Result<Response<RecognizeStream>, Status> {
        self.recognize_calls.fetch_add(1, Ordering::SeqCst);
        Self::check_auth(request.metadata())?;
        if request.metadata().get("grpc-timeout").is_some() {
            self.observed_grpc_timeouts.fetch_add(1, Ordering::SeqCst);
        }
        if let Some(status) = self.establishment_failures.lock().unwrap().pop() {
            return Err(status);
        }
        if let Some(code) = *self.reject_with_event.lock().unwrap() {
            let event = ServerEvent {
                event: Some(ServerEventKind::Error(ErrorEvent {
                    code: code as i32,
                    message: "rejected".to_owned(),
                })),
            };
            return Ok(Response::new(Box::pin(tokio_stream::iter(vec![Ok(event)]))));
        }
        if let Some(code) = *self.typed_after_ready.lock().unwrap() {
            let ready = ServerEvent {
                event: Some(ServerEventKind::Ready(Ready {})),
            };
            let error = ServerEvent {
                event: Some(ServerEventKind::Error(ErrorEvent {
                    code: code as i32,
                    message: "typed".to_owned(),
                })),
            };
            return Ok(Response::new(Box::pin(tokio_stream::iter(vec![
                Ok(ready),
                Ok(error),
            ]))));
        }
        if let Some(status) = self.midstream_failure.lock().unwrap().clone() {
            let ready = ServerEvent {
                event: Some(ServerEventKind::Ready(Ready {})),
            };
            return Ok(Response::new(Box::pin(tokio_stream::iter(vec![
                Ok(ready),
                Err(status),
            ]))));
        }
        // Happy path: drain the request stream and answer the final after Commit.
        let mut inbound = request.into_inner();
        let (tx, rx) = tokio::sync::mpsc::channel::<Result<ServerEvent, Status>>(8);
        tokio::spawn(async move {
            while let Some(event) = inbound.next().await {
                let Ok(event) = event else { break };
                match event.event {
                    Some(ClientEventKind::Commit(_)) => {
                        let final_event = ServerEvent {
                            event: Some(ServerEventKind::Transcript(Transcript {
                                text: "rock on".to_owned(),
                                is_final: true,
                                source: None,
                            })),
                        };
                        let _ = tx.send(Ok(final_event)).await;
                        break;
                    }
                    Some(ClientEventKind::Cancel(_)) => break,
                    _ => {}
                }
            }
        });
        let ready = ServerEvent {
            event: Some(ServerEventKind::Ready(Ready {})),
        };
        let stream = tokio_stream::once(Ok(ready)).chain(ReceiverStream::new(rx));
        Ok(Response::new(Box::pin(stream)))
    }

    async fn languages(
        &self,
        request: Request<LanguagesRequest>,
    ) -> Result<Response<LanguagesResponse>, Status> {
        Self::check_auth(request.metadata())?;
        if request.metadata().get("grpc-timeout").is_some() {
            self.observed_grpc_timeouts.fetch_add(1, Ordering::SeqCst);
        }
        Ok(Response::new(LanguagesResponse {
            languages: vec!["ru".to_owned(), "en".to_owned(), "en".to_owned()],
        }))
    }
}

async fn start_fake_server(
    server: ScriptedSttServer,
) -> (SocketAddr, tokio::sync::oneshot::Sender<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    tokio::spawn(async move {
        Server::builder()
            .add_service(RecognizerServer::new(server))
            .serve_with_incoming_shutdown(TcpListenerStream::new(listener), async {
                let _ = rx.await;
            })
            .await
            .unwrap();
    });
    (addr, tx)
}

fn make_config(addr: SocketAddr) -> SttConfig {
    SttConfig::new(
        addr.to_string(),
        TEST_TOKEN.to_owned(),
        Duration::from_secs(70),
        Duration::from_secs(5),
    )
}

/// Drives one proxy session against the real tonic client for recognizer tests.
async fn open_session(client: Arc<SttClient>) -> SttVoiceSession {
    SttVoiceSession::start(client, "en".to_owned(), 16_000, Duration::from_secs(10))
        .await
        .unwrap()
}

#[tokio::test]
async fn auth_correlation_and_deadlines_are_propagated() {
    let server = ScriptedSttServer::default();
    let (addr, _shutdown) = start_fake_server(server.clone()).await;
    let client = Arc::new(SttClient::lazy(make_config(addr)).unwrap());

    let languages = client.languages().await.unwrap();
    assert_eq!(languages, vec!["en", "ru"]);

    let session = open_session(Arc::clone(&client)).await;
    session.cancel();

    assert!(
        server.observed_grpc_timeouts.load(Ordering::SeqCst) >= 2,
        "grpc-timeout must be set on Recognize and Languages"
    );
}

#[tokio::test]
async fn full_recognize_cycle_completes_after_commit() {
    let server = ScriptedSttServer::default();
    let (addr, _shutdown) = start_fake_server(server).await;
    let client = Arc::new(SttClient::lazy(make_config(addr)).unwrap());

    let mut session = open_session(Arc::clone(&client)).await;
    session.push_audio(&[0u8; 16]).await.unwrap();
    match session.finish().await {
        FinishOutcome::Completed(updates) => {
            let final_update = updates.last().unwrap();
            assert!(final_update.is_final);
            assert_eq!(final_update.transcript, "rock on");
        }
        other => panic!("expected completion, got {other:?}"),
    }
}

#[tokio::test]
async fn language_unsupported_events_do_not_open_the_breaker() {
    let server = ScriptedSttServer::default();
    *server.reject_with_event.lock().unwrap() = Some(ErrorCode::LanguageUnsupported);
    let (addr, _shutdown) = start_fake_server(server.clone()).await;
    let client = Arc::new(SttClient::lazy(make_config(addr)).unwrap());

    // Ten service-refused sessions: healthy service, upstream degradation only.
    for _ in 0..10 {
        let error = expect_start_error(Arc::clone(&client), "de").await;
        assert_eq!(error.event_code(), Some(ErrorCode::LanguageUnsupported));
        assert!(!error.is_transient());
    }
    assert_eq!(server.recognize_calls.load(Ordering::SeqCst), 10);

    // The eleventh session establishes normally: the breaker stayed closed.
    *server.reject_with_event.lock().unwrap() = None;
    let session = open_session(Arc::clone(&client)).await;
    session.cancel();
    assert_eq!(server.recognize_calls.load(Ordering::SeqCst), 11);
}

#[tokio::test]
async fn establishment_transport_failures_trip_the_breaker() {
    let server = ScriptedSttServer::default();
    for _ in 0..5 {
        server
            .establishment_failures
            .lock()
            .unwrap()
            .push(Status::unavailable("transport lost"));
    }
    let (addr, _shutdown) = start_fake_server(server).await;
    let client = Arc::new(SttClient::lazy(make_config(addr)).unwrap());

    for _ in 0..5 {
        let _ = expect_start_error(Arc::clone(&client), "en").await;
    }

    let error = expect_start_error(Arc::clone(&client), "en").await;
    assert!(error.to_string().contains("circuit breaker is open"));
}

#[tokio::test]
async fn mid_stream_transport_failures_trip_the_breaker() {
    let server = ScriptedSttServer::default();
    *server.midstream_failure.lock().unwrap() = Some(Status::unavailable("stream died"));
    let (addr, _shutdown) = start_fake_server(server).await;
    let client = Arc::new(SttClient::lazy(make_config(addr)).unwrap());

    // Each session establishes fine, then dies mid-stream: still breaker failures.
    for _ in 0..5 {
        let mut session = open_session(Arc::clone(&client)).await;
        match session.finish().await {
            FinishOutcome::Failed(error) => assert!(error.is_transient()),
            other => panic!("expected failure, got {other:?}"),
        }
    }

    let error = expect_start_error(Arc::clone(&client), "en").await;
    assert!(error.to_string().contains("circuit breaker is open"));
}

/// Starts a session that must fail; avoids requiring `Debug` on the session type.
async fn expect_start_error(client: Arc<SttClient>, language: &str) -> SttClientError {
    match SttVoiceSession::start(
        client as Arc<dyn SttService>,
        language.to_owned(),
        16_000,
        Duration::from_secs(10),
    )
    .await
    {
        Err(error) => error,
        Ok(_) => panic!("expected the session start to fail"),
    }
}

#[test]
fn classify_maps_contract_reasons_onto_breaker_outcomes() {
    let transient_reasons = ["deadline_exceeded", "internal"];
    let refused_reasons = [
        "unauthorized",
        "invalid_request",
        "language_unsupported",
        "limit_exceeded",
        "provider_unavailable",
        "providers_unavailable",
    ];
    for reason in transient_reasons {
        assert_eq!(classify_reason(reason), SttFailure::Transient, "{reason}");
    }
    for reason in refused_reasons {
        assert_eq!(
            classify_reason(reason),
            SttFailure::ServiceRefused,
            "{reason}"
        );
    }
}

/// Classifies a synthetic status carrying one ErrorInfo reason.
fn classify_reason(reason: &str) -> SttFailure {
    use prost::Message;
    let info = crate::grpc::rpc::error_details::ErrorInfo {
        reason: reason.to_owned(),
        domain: "rock-llm-service".to_owned(),
        metadata: Default::default(),
    };
    let any = prost_types::Any {
        type_url: "type.googleapis.com/google.rpc.ErrorInfo".to_owned(),
        value: info.encode_to_vec(),
    };
    let rich = crate::grpc::rpc::error_details::Status {
        code: 14,
        message: "no user data".to_owned(),
        details: vec![any],
    };
    let status = Status::with_details(
        tonic::Code::Unavailable,
        "no user data",
        bytes::Bytes::from(rich.encode_to_vec()),
    );
    crate::providers::stt::error::classify(&status)
}

#[tokio::test]
async fn typed_deadline_events_count_as_breaker_failures() {
    let server = ScriptedSttServer::default();
    *server.typed_after_ready.lock().unwrap() = Some(ErrorCode::DeadlineExceeded);
    let (addr, _shutdown) = start_fake_server(server).await;
    let client = Arc::new(SttClient::lazy(make_config(addr)).unwrap());

    for _ in 0..5 {
        let mut session = open_session(Arc::clone(&client)).await;
        match session.finish().await {
            FinishOutcome::Failed(error) => {
                assert_eq!(error.event_code(), Some(ErrorCode::DeadlineExceeded));
                assert!(error.is_transient());
            }
            other => panic!("expected a deadline failure, got {other:?}"),
        }
    }

    let error = expect_start_error(Arc::clone(&client), "en").await;
    assert!(error.to_string().contains("circuit breaker is open"));
}

#[tokio::test]
async fn typed_refusals_after_ready_do_not_open_the_breaker() {
    let server = ScriptedSttServer::default();
    *server.typed_after_ready.lock().unwrap() = Some(ErrorCode::ProviderUnavailable);
    let (addr, _shutdown) = start_fake_server(server.clone()).await;
    let client = Arc::new(SttClient::lazy(make_config(addr)).unwrap());

    for _ in 0..10 {
        let mut session = open_session(Arc::clone(&client)).await;
        match session.finish().await {
            FinishOutcome::Failed(error) => {
                assert_eq!(error.event_code(), Some(ErrorCode::ProviderUnavailable));
                assert!(!error.is_transient());
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
    }
    assert_eq!(server.recognize_calls.load(Ordering::SeqCst), 10);
    let session = open_session(Arc::clone(&client)).await;
    session.cancel();
    assert_eq!(server.recognize_calls.load(Ordering::SeqCst), 11);
}

#[test]
fn config_new_roundtrips_values() {
    let config = SttConfig::new(
        "127.0.0.1:50053".to_owned(),
        "token".to_owned(),
        Duration::from_secs(70),
        Duration::from_secs(5),
    );
    assert_eq!(config.address(), "127.0.0.1:50053");
    assert_eq!(config.token(), "token");
    assert_eq!(config.session_timeout(), Duration::from_secs(70));
    assert_eq!(config.info_timeout(), Duration::from_secs(5));
}
