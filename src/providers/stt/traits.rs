//! Provider trait for the neural STT service.

use std::pin::Pin;
use std::task::{Context, Poll};

use async_trait::async_trait;
use tokio_stream::Stream;

use crate::grpc::stt::v1::{ClientEvent, ServerEvent};

use super::error::SttClientError;

/// Streaming request wrapper for the `Recognize` RPC.
pub struct ClientStream {
    inner: Pin<Box<dyn Stream<Item = ClientEvent> + Send + 'static>>,
}

impl ClientStream {
    /// Creates a new streaming request wrapper.
    pub fn new(stream: impl Stream<Item = ClientEvent> + Send + 'static) -> Self {
        Self {
            inner: Box::pin(stream),
        }
    }
}

impl Stream for ClientStream {
    type Item = ClientEvent;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.inner.as_mut().poll_next(cx)
    }
}

/// Streaming response wrapper for the `Recognize` RPC.
pub struct ServerStream {
    inner: Pin<Box<dyn Stream<Item = Result<ServerEvent, tonic::Status>> + Send + 'static>>,
}

impl ServerStream {
    /// Creates a new streaming response wrapper.
    pub fn new(
        stream: impl Stream<Item = Result<ServerEvent, tonic::Status>> + Send + 'static,
    ) -> Self {
        Self {
            inner: Box::pin(stream),
        }
    }
}

impl Stream for ServerStream {
    type Item = Result<ServerEvent, tonic::Status>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.inner.as_mut().poll_next(cx)
    }
}

/// Abstract contract of the neural STT service (`stt.v1`).
#[async_trait]
pub trait SttService: Send + Sync {
    /// Opens a bidirectional streaming recognition session.
    async fn recognize(&self, requests: ClientStream) -> Result<ServerStream, SttClientError>;

    /// Polls loaded language codes from the service.
    async fn languages(&self) -> Result<Vec<String>, SttClientError>;
}
