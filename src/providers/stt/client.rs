//! gRPC client of the neural STT service (`stt.v1`).

use std::{
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
    time::{Duration, Instant},
};

use async_trait::async_trait;
use tokio_stream::Stream;
use tonic::{
    Request,
    transport::{Channel, Endpoint},
};
use uuid::Uuid;

use crate::grpc::stt::v1::{
    ErrorCode, LanguagesRequest, recognizer_client::RecognizerClient as GrpcRecognizerClient,
    server_event::Event as ServerEventKind,
};
use crate::search::{CircuitBreaker, CircuitBreakerPolicy};

use super::config::SttConfig;
use super::error::{SttClientError, classify, classify_event_error};
use super::traits::{ClientStream, ServerStream, SttService};

/// tonic client of `stt.v1` with deadlines, bearer auth, and one circuit breaker.
pub struct SttClient {
    inner: GrpcRecognizerClient<Channel>,
    config: SttConfig,
    breaker: Arc<CircuitBreaker>,
}

impl SttClient {
    /// Creates the client without connecting immediately; dials lazily on first use.
    pub fn lazy(config: SttConfig) -> Result<Self, SttClientError> {
        let endpoint_uri = format!("http://{}", config.address());
        let endpoint = Endpoint::from_shared(endpoint_uri)
            .map_err(|_| SttClientError::safe("STT service address is invalid"))?;
        Ok(Self {
            inner: GrpcRecognizerClient::new(endpoint.connect_lazy()),
            breaker: Arc::new(CircuitBreaker::with_policy(
                CircuitBreakerPolicy::service_contract(),
            )),
            config,
        })
    }

    /// Accesses the underlying configuration.
    pub fn config(&self) -> &SttConfig {
        &self.config
    }

    /// Applies the request deadline, bearer token, and correlation metadata.
    fn request<T>(&self, message: T, timeout: Duration) -> Request<T> {
        let mut request = Request::new(message);
        request.set_timeout(timeout);
        if let Ok(value) = format!("Bearer {}", self.config.token()).parse() {
            request.metadata_mut().insert("authorization", value);
        }
        if let Ok(value) = Uuid::new_v4().to_string().parse() {
            request.metadata_mut().insert("x-correlation-id", value);
        }
        request
    }

    /// Runs one guarded call through the shared circuit breaker.
    async fn guarded<T>(
        &self,
        context: &str,
        call: impl std::future::Future<Output = Result<T, tonic::Status>>,
    ) -> Result<T, SttClientError> {
        let permit = self
            .breaker
            .admit(Instant::now())
            .ok_or_else(|| SttClientError::transient("STT service circuit breaker is open"))?;
        let outcome = call.await;
        match outcome {
            Ok(value) => {
                permit.finish(false, Instant::now());
                Ok(value)
            }
            Err(status) => {
                let failure = classify(&status);
                permit.finish(failure.is_transient(), Instant::now());
                let error = SttClientError::from_status(context, &status);
                Err(error)
            }
        }
    }
}

#[async_trait]
impl SttService for SttClient {
    async fn recognize(&self, requests: ClientStream) -> Result<ServerStream, SttClientError> {
        let permit = self
            .breaker
            .admit(Instant::now())
            .ok_or_else(|| SttClientError::transient("STT service circuit breaker is open"))?;
        let request = self.request(requests, self.config.session_timeout());
        let mut client = self.inner.clone();
        match client.recognize(request).await {
            Ok(response) => {
                // Establishment only proves the service is reachable: it closes a
                // half-open probe but keeps the stream failures counted by
                // `RecordedStream`, which records this stream's terminal outcome.
                permit.finish_established();
                Ok(ServerStream::new(RecordedStream {
                    inner: Box::pin(response.into_inner()),
                    breaker: Arc::clone(&self.breaker),
                    recorded: false,
                }))
            }
            Err(status) => {
                let failure = classify(&status);
                permit.finish(failure.is_transient(), Instant::now());
                Err(SttClientError::from_status("Recognize", &status))
            }
        }
    }

    async fn languages(&self) -> Result<Vec<String>, SttClientError> {
        let request = self.request(LanguagesRequest {}, self.config.info_timeout());
        let mut client = self.inner.clone();
        let response = self.guarded("Languages", client.languages(request)).await?;
        let mut languages = response.into_inner().languages;
        languages.sort();
        languages.dedup();
        Ok(languages)
    }
}

/// Stream adapter recording the terminal outcome of one `Recognize` stream into
/// the shared circuit breaker.
///
/// Exactly one outcome is recorded per stream — the first terminal item wins:
/// a raw tonic status, a typed `Error` event, or the clean end of the stream.
/// Both are classified by the same contract rule as the establishment status
/// ([`classify`], [`classify_event_error`]): transport failures and deadlines
/// advance the breaker, while refusals from a healthy service (unsupported
/// language, provider unavailable, capacity) only count as a clean end.
struct RecordedStream {
    inner: Pin<
        Box<dyn Stream<Item = Result<crate::grpc::stt::v1::ServerEvent, tonic::Status>> + Send>,
    >,
    breaker: Arc<CircuitBreaker>,
    recorded: bool,
}

impl RecordedStream {
    /// Records the outcome once; later terminal items of the same stream are ignored.
    fn record_once(&mut self, transient_failure: bool) {
        if !self.recorded {
            self.recorded = true;
            self.breaker.record(transient_failure, Instant::now());
        }
    }
}

impl Stream for RecordedStream {
    type Item = Result<crate::grpc::stt::v1::ServerEvent, tonic::Status>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let outcome = self.inner.as_mut().poll_next(cx);
        match &outcome {
            Poll::Ready(Some(Err(status))) => {
                self.record_once(classify(status).is_transient());
            }
            Poll::Ready(Some(Ok(event))) => {
                if let Some(ServerEventKind::Error(error)) = &event.event
                    && let Ok(code) = ErrorCode::try_from(error.code)
                {
                    self.record_once(classify_event_error(code).is_transient());
                }
            }
            Poll::Ready(None) => self.record_once(false),
            Poll::Pending => {}
        }
        outcome
    }
}
