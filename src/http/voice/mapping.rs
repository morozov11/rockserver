//! Mapping of STT service failures onto the frozen public voice error vocabulary.
//!
//! No new public codes are introduced: every service outcome lands on a code the
//! voice protocol already had before the STT-service migration (E7).

use crate::grpc::stt::v1::ErrorCode;
use crate::providers::stt::SttClientError;

use super::protocol::VoiceStreamErrorCode;

/// A public voice error: the frozen code and its fixed public message.
pub(super) type PublicVoiceError = (VoiceStreamErrorCode, &'static str);

const UNAVAILABLE: PublicVoiceError = (
    VoiceStreamErrorCode::SpeechProviderUnavailable,
    "Streaming speech recognition is unavailable.",
);
const FAILED: PublicVoiceError = (
    VoiceStreamErrorCode::SpeechProviderError,
    "Streaming speech recognition failed.",
);
const TIMED_OUT: PublicVoiceError = (
    VoiceStreamErrorCode::SpeechTimeout,
    "Streaming speech provider timed out.",
);

/// Maps a failure to establish the recognition session (opening the stream and
/// receiving `Ready`).
///
/// Before `Ready` the client has sent no audio, so every failure simply means voice
/// is unavailable right now — including transport loss, an open circuit breaker, and
/// a service that is healthy but cannot serve the language.
pub(super) fn start_failure(error: &SttClientError) -> PublicVoiceError {
    match error.event_code() {
        Some(ErrorCode::DeadlineExceeded) => TIMED_OUT,
        Some(ErrorCode::ProviderUnavailable)
        | Some(ErrorCode::LanguageUnsupported)
        | Some(ErrorCode::LimitExceeded)
        // A rejected `Start` (for example an unsupported sample rate) leaves the
        // service unusable for this session rather than failing a recognition.
        | Some(ErrorCode::InvalidInput)
        | None => UNAVAILABLE,
        Some(ErrorCode::Unspecified) => FAILED,
    }
}

/// Maps a failure after `Ready`: a typed `Error` event, a lost transport, or a
/// stream that ended without the final transcript.
///
/// A refusal from a healthy service degrades to `speech_provider_unavailable`, the
/// service deadline to `speech_timeout`; anything unexpected (an `INVALID_INPUT`
/// after a validated start, an unspecified code, a broken stream) is a provider
/// error. The typed codes are refusals except the deadline.
pub(super) fn stream_failure(error: &SttClientError) -> PublicVoiceError {
    match error.event_code() {
        Some(ErrorCode::DeadlineExceeded) => TIMED_OUT,
        Some(ErrorCode::ProviderUnavailable)
        | Some(ErrorCode::LanguageUnsupported)
        | Some(ErrorCode::LimitExceeded) => UNAVAILABLE,
        Some(ErrorCode::InvalidInput) | Some(ErrorCode::Unspecified) | None => FAILED,
    }
}

#[cfg(test)]
#[path = "mapping/tests.rs"]
mod tests;
