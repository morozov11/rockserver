//! Transcript DTOs exchanged between the STT proxy and the public voice transport.

/// One incremental or final transcript emitted by the STT service.
///
/// Partial updates (`is_final == false`) are only produced by streaming recognition
/// providers; buffered providers deliver the single final after `Commit`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TranscriptUpdate {
    /// Recognized text accumulated by the service.
    pub transcript: String,
    /// Whether the service considers this utterance complete.
    pub is_final: bool,
}
