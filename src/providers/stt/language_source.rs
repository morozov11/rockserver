//! Adapter connecting the STT service's `Languages` RPC to language intersection.

use std::sync::Arc;

use async_trait::async_trait;

use crate::languages::{ServiceLanguageSource, ServiceLanguageStatus};

use super::traits::SttService;

/// `ServiceLanguageSource` backed by the neural STT service client.
#[derive(Clone)]
pub struct SttLanguageSource {
    service: Option<Arc<dyn SttService>>,
}

impl SttLanguageSource {
    /// Creates a source backed by an active STT service.
    pub fn new(service: Option<Arc<dyn SttService>>) -> Self {
        Self { service }
    }

    /// Creates an unconnected source for when the STT service is disabled.
    pub fn unconnected() -> Self {
        Self { service: None }
    }
}

#[async_trait]
impl ServiceLanguageSource for SttLanguageSource {
    async fn poll_languages(&self) -> ServiceLanguageStatus {
        let Some(service) = &self.service else {
            return ServiceLanguageStatus::NotConnected;
        };
        match service.languages().await {
            Ok(langs) => ServiceLanguageStatus::Available(langs.into_iter().collect()),
            Err(err) => {
                tracing::warn!(%err, "STT service languages poll failed; status set to Unknown");
                ServiceLanguageStatus::Unknown
            }
        }
    }
}
