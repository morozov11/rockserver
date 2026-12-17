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
use crate::metrics::{
    Registry, SERVICE_BREAKER_REJECTED, SERVICE_CALLS, SERVICE_FAILURES, SERVICE_LATENCY,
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
    metrics: Arc<Registry>,
}

impl SttClient {
    /// Creates the client without connecting immediately; dials lazily on first use.
    ///
    /// Metrics are recorded into the process-wide registry.
    pub fn lazy(config: SttConfig) -> Result<Self, SttClientError> {
        Self::lazy_with_metrics(config, Registry::global())
    }

    /// Creates the client with an explicit metrics registry (tests, tools).
    pub fn lazy_with_metrics(
        config: SttConfig,
        metrics: Arc<Registry>,
    ) -> Result<Self, SttClientError> {
        let endpoint_uri = format!("http://{}", config.address());
        let endpoint = Endpoint::from_shared(endpoint_uri)
            .map_err(|_| SttClientError::safe("STT service address is invalid"))?;
        Ok(Self {
            inner: GrpcRecognizerClient::new(endpoint.connect_lazy()),
            breaker: Arc::new(CircuitBreaker::with_policy(
                CircuitBreakerPolicy::service_contract(),
            )),
            config,
            metrics,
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

    /// Records one operation failure into the shared metrics registry by its
    /// contract reason, event code name, or gRPC code.
    fn record_failure(&self, operation: &'static str, error: &SttClientError) {
        let reason = error.reason().map(str::to_owned).unwrap_or_else(|| {
            error
                .code()
                .map_or_else(|| "unclassified".to_owned(), |code| format!("{code:?}"))
        });
        self.metrics.record_counter(
            &SERVICE_FAILURES,
            &[
                ("service", "stt"),
                ("operation", operation),
                ("reason", &reason),
            ],
            1,
        );
    }

    /// Runs one guarded call through the shared circuit breaker and records
    /// the operation's call, failure, latency, and breaker-rejection metrics.
    async fn guarded<T>(
        &self,
        operation: &'static str,
        call: impl std::future::Future<Output = Result<T, tonic::Status>>,
    ) -> Result<T, SttClientError> {
        let labels: &[(&'static str, &str)] = &[("service", "stt"), ("operation", operation)];
        let Some(permit) = self.breaker.admit(Instant::now()) else {
            self.metrics
                .record_counter(&SERVICE_BREAKER_REJECTED, labels, 1);
            return Err(SttClientError::transient(
                "STT service circuit breaker is open",
            ));
        };
        let started = Instant::now();
        let outcome = call.await;
        self.metrics.observe_milliseconds(
            &SERVICE_LATENCY,
            labels,
            started.elapsed().as_secs_f64() * 1000.0,
        );
        match outcome {
            Ok(value) => {
                permit.finish(false, Instant::now());
                self.metrics.record_counter(&SERVICE_CALLS, labels, 1);
                Ok(value)
            }
            Err(status) => {
                let failure = classify(&status);
                permit.finish(failure.is_transient(), Instant::now());
                let error = SttClientError::from_status(operation, &status);
                self.record_failure(operation, &error);
                Err(error)
            }
        }
    }
}

#[async_trait]
impl SttService for SttClient {
    async fn recognize(&self, requests: ClientStream) -> Result<ServerStream, SttClientError> {
        let labels: &[(&'static str, &str)] = &[("service", "stt"), ("operation", "recognize")];
        let Some(permit) = self.breaker.admit(Instant::now()) else {
            self.metrics
                .record_counter(&SERVICE_BREAKER_REJECTED, labels, 1);
            return Err(SttClientError::transient(
                "STT service circuit breaker is open",
            ));
        };
        let request = self.request(requests, self.config.session_timeout());
        let mut client = self.inner.clone();
        let started = Instant::now();
        match client.recognize(request).await {
            Ok(response) => {
                // Establishment only proves the service is reachable: it closes a
                // half-open probe but keeps the stream failures counted by
                // `RecordedStream`, which records this stream's terminal outcome.
                permit.finish_established();
                self.metrics.observe_milliseconds(
                    &SERVICE_LATENCY,
                    labels,
                    started.elapsed().as_secs_f64() * 1000.0,
                );
                self.metrics.record_counter(&SERVICE_CALLS, labels, 1);
                Ok(ServerStream::new(RecordedStream {
                    inner: Box::pin(response.into_inner()),
                    breaker: Arc::clone(&self.breaker),
                    metrics: Arc::clone(&self.metrics),
                    recorded: false,
                }))
            }
            Err(status) => {
                let failure = classify(&status);
                permit.finish(failure.is_transient(), Instant::now());
                let error = SttClientError::from_status("recognize", &status);
                self.record_failure("recognize", &error);
                Err(error)
            }
        }
    }

    async fn languages(&self) -> Result<Vec<String>, SttClientError> {
        let request = self.request(LanguagesRequest {}, self.config.info_timeout());
        let mut client = self.inner.clone();
        let response = self.guarded("languages", client.languages(request)).await?;
        let mut languages = response.into_inner().languages;
        languages.sort();
        languages.dedup();
        Ok(languages)
    }
}

/// Stream adapter recording the terminal outcome of one `Recognize` stream into
/// the shared circuit breaker and the metrics registry.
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
    metrics: Arc<Registry>,
    recorded: bool,
}

impl RecordedStream {
    /// Records the outcome once; later terminal items of the same stream are ignored.
    fn record_once(
        &mut self,
        outcome: Result<Option<&crate::grpc::stt::v1::Error>, tonic::Status>,
    ) {
        if self.recorded {
            return;
        }
        self.recorded = true;
        let finalize_labels: &[(&'static str, &str)] =
            &[("service", "stt"), ("operation", "finalize")];
        match outcome {
            Err(status) => {
                self.breaker
                    .record(classify(&status).is_transient(), Instant::now());
                let error = SttClientError::from_status("finalize", &status);
                self.record_finalize_failure(&error);
            }
            Ok(Some(event_error)) => {
                let code = ErrorCode::try_from(event_error.code).unwrap_or(ErrorCode::Unspecified);
                self.breaker
                    .record(classify_event_error(code).is_transient(), Instant::now());
                let error = SttClientError::from_event_error(code);
                self.record_finalize_failure(&error);
            }
            Ok(None) => {
                self.breaker.record(false, Instant::now());
                self.metrics
                    .record_counter(&SERVICE_CALLS, finalize_labels, 1);
            }
        }
    }

    /// Records one terminal stream failure by its contract reason.
    fn record_finalize_failure(&self, error: &SttClientError) {
        let reason = error.reason().map(str::to_owned).unwrap_or_else(|| {
            error
                .code()
                .map_or_else(|| "unclassified".to_owned(), |code| format!("{code:?}"))
        });
        self.metrics.record_counter(
            &SERVICE_FAILURES,
            &[
                ("service", "stt"),
                ("operation", "finalize"),
                ("reason", &reason),
            ],
            1,
        );
    }
}

impl Stream for RecordedStream {
    type Item = Result<crate::grpc::stt::v1::ServerEvent, tonic::Status>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let outcome = self.inner.as_mut().poll_next(cx);
        match &outcome {
            Poll::Ready(Some(Err(status))) => {
                let status = status.clone();
                self.record_once(Err(status));
            }
            Poll::Ready(Some(Ok(event))) => {
                if let Some(ServerEventKind::Error(error)) = &event.event {
                    self.record_once(Ok(Some(error)));
                }
            }
            Poll::Ready(None) => self.record_once(Ok(None)),
            Poll::Pending => {}
        }
        outcome
    }
}
