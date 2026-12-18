//! Shared fake `llm.v1` server and deterministic client helpers for LLM provider tests.

use std::{
    net::SocketAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use async_trait::async_trait;
use prost::Message;
use tokio_stream::wrappers::TcpListenerStream;
use tonic::{Request, Response, Status, transport::Server};

use crate::grpc::llm::v1::{
    Action, LanguagesRequest, LanguagesResponse, ParseCommandRequest, ParseCommandResponse,
    ParseIntentRequest, ParseIntentResponse, ResponseSource, VoiceIntent,
    llm_server::{Llm, LlmServer},
};
use crate::grpc::rpc::error_details::{ErrorInfo, Status as RpcStatus};
use crate::providers::llm::config::LlmConfig;

const TEST_TOKEN: &str = "test-llm-token";

/// Scripted in-process `llm.v1` service returning queued responses and recording requests.
#[derive(Clone)]
pub(super) struct ScriptedLlmServer {
    pub(super) languages_result: Arc<Mutex<Option<Result<LanguagesResponse, Status>>>>,
    pub(super) intent_results: Arc<Mutex<Vec<Result<ParseIntentResponse, Status>>>>,
    pub(super) command_results: Arc<Mutex<Vec<Result<ParseCommandResponse, Status>>>>,
    pub(super) received_intents: Arc<Mutex<Vec<ParseIntentRequest>>>,
    received_commands: Arc<Mutex<Vec<ParseCommandRequest>>>,
    calls: Arc<AtomicUsize>,
}

impl ScriptedLlmServer {
    /// Creates an empty scripted server and returns the shared call counter handle.
    pub(super) fn new() -> (Self, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        (
            Self {
                languages_result: Arc::new(Mutex::new(None)),
                intent_results: Arc::new(Mutex::new(Vec::new())),
                command_results: Arc::new(Mutex::new(Vec::new())),
                received_intents: Arc::new(Mutex::new(Vec::new())),
                received_commands: Arc::new(Mutex::new(Vec::new())),
                calls: calls.clone(),
            },
            calls,
        )
    }

    // Requires the test bearer token and correlation metadata on every RPC.
    fn check_auth(metadata: &tonic::metadata::MetadataMap) -> Result<(), Status> {
        let expected = format!("Bearer {TEST_TOKEN}");
        let auth_header = metadata.get("authorization").and_then(|v| v.to_str().ok());
        if auth_header != Some(&expected) {
            return Err(status_with_reason(
                Status::unauthenticated("unauthorized"),
                "unauthorized",
            ));
        }
        if metadata.get("x-correlation-id").is_none() {
            return Err(Status::internal("missing correlation id"));
        }
        Ok(())
    }
}

#[async_trait]
impl Llm for ScriptedLlmServer {
    async fn languages(
        &self,
        request: Request<LanguagesRequest>,
    ) -> Result<Response<LanguagesResponse>, Status> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Self::check_auth(request.metadata())?;
        let mut lock = self.languages_result.lock().unwrap();
        match lock.take() {
            Some(Ok(resp)) => Ok(Response::new(resp)),
            Some(Err(status)) => Err(status),
            None => Ok(Response::new(LanguagesResponse {
                languages: vec!["en".into(), "ru".into()],
            })),
        }
    }

    async fn parse_intent(
        &self,
        request: Request<ParseIntentRequest>,
    ) -> Result<Response<ParseIntentResponse>, Status> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Self::check_auth(request.metadata())?;
        let inner = request.into_inner();
        self.received_intents.lock().unwrap().push(inner);
        let mut lock = self.intent_results.lock().unwrap();
        if lock.is_empty() {
            Ok(Response::new(ParseIntentResponse {
                action: Action::Play as i32,
                terms: vec!["rock".into()],
                tags: vec!["rock".into()],
                station_language: None,
                station_country: None,
                source: Some(ResponseSource {
                    provider: "test".into(),
                    model: "v1".into(),
                    fallback_used: false,
                }),
            }))
        } else {
            lock.remove(0).map(Response::new)
        }
    }

    async fn parse_command(
        &self,
        request: Request<ParseCommandRequest>,
    ) -> Result<Response<ParseCommandResponse>, Status> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Self::check_auth(request.metadata())?;
        let inner = request.into_inner();
        self.received_commands.lock().unwrap().push(inner);
        let mut lock = self.command_results.lock().unwrap();
        if lock.is_empty() {
            Ok(Response::new(ParseCommandResponse {
                intent: VoiceIntent::Stop as i32,
                query: None,
                volume_delta: None,
                volume_level: None,
            }))
        } else {
            lock.remove(0).map(Response::new)
        }
    }
}

/// Builds a gRPC status carrying a typed `ErrorInfo` reason for retry classification tests.
pub(super) fn status_with_reason(status: Status, reason: &str) -> Status {
    let info = ErrorInfo {
        reason: reason.to_owned(),
        domain: "rock-llm-service".to_owned(),
        metadata: Default::default(),
    };
    let any = prost_types::Any {
        type_url: "type.googleapis.com/google.rpc.ErrorInfo".to_owned(),
        value: info.encode_to_vec(),
    };
    let rich = RpcStatus {
        code: status.code() as i32,
        message: "no user data".to_owned(),
        details: vec![any],
    };
    Status::with_details(
        status.code(),
        "no user data",
        bytes::Bytes::from(rich.encode_to_vec()),
    )
}

/// Starts the scripted server on an ephemeral loopback port and returns a shutdown trigger.
pub(super) async fn start_fake_server(
    server: ScriptedLlmServer,
) -> (SocketAddr, tokio::sync::oneshot::Sender<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    tokio::spawn(async move {
        Server::builder()
            .add_service(LlmServer::new(server))
            .serve_with_incoming_shutdown(TcpListenerStream::new(listener), async {
                let _ = rx.await;
            })
            .await
            .unwrap();
    });
    (addr, tx)
}

/// Builds a bounded LLM client configuration pointing at the fake server address.
pub(super) fn make_config(addr: SocketAddr) -> LlmConfig {
    LlmConfig::new(
        addr.to_string(),
        TEST_TOKEN,
        Duration::from_millis(5000),
        Duration::from_millis(4500),
        Duration::from_millis(5000),
    )
}
