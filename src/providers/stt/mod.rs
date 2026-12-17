//! gRPC client, adapters, and domain mappings for the neural STT service (`stt.v1`).

pub mod client;
pub mod config;
pub mod error;
pub mod language_source;
pub mod proxy;
pub mod traits;

#[cfg(test)]
mod tests;

pub use client::SttClient;
pub use config::{
    STT_ADDR_ENV, STT_INFO_TIMEOUT_MS_ENV, STT_SESSION_TIMEOUT_MS_ENV, STT_TOKEN_ENV, SttConfig,
};
pub use error::{SttClientError, SttFailure};
pub use language_source::SttLanguageSource;
pub use proxy::{FinishOutcome, ProxyEvent, RecognitionSource, SttVoiceSession};
pub use traits::{ClientStream, ServerStream, SttService};
