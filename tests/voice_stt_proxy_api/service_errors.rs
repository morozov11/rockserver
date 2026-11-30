//! Mapping of STT service failures onto the frozen public voice error codes.

use std::sync::Arc;

use rockserver::grpc::stt::v1::ErrorCode;

use super::common::*;

// ---------------------------------------------------------------------------
// Service error mapping onto the frozen public vocabulary
// ---------------------------------------------------------------------------

/// Typed service errors after `Ready` land on existing public codes.
#[tokio::test]
async fn service_errors_after_ready_map_onto_frozen_public_codes() {
    for (code, expected) in [
        (
            ErrorCode::ProviderUnavailable,
            "speech_provider_unavailable",
        ),
        (
            ErrorCode::LanguageUnsupported,
            "speech_provider_unavailable",
        ),
        (ErrorCode::LimitExceeded, "speech_provider_unavailable"),
        (ErrorCode::DeadlineExceeded, "speech_timeout"),
        (ErrorCode::InvalidInput, "speech_provider_error"),
    ] {
        let stt = FakeStt::new(Behaviour::FailAfterReady(code));
        let (mut stream, _address) = ready_socket(&stt).await;

        send_audio_frame(&mut stream, 256).await;
        let frame = read_frame(&mut stream).await;
        assert_eq!(frame["type"], "error", "{code:?}");
        assert_eq!(frame["code"], expected, "{code:?}");
        assert_eq!(
            frame["message"]
                .as_str()
                .map(|message| message.contains("fake service detail")),
            Some(false),
            "the service's own message text never reaches users"
        );
    }
}

/// An unsupported language is refused before any audio is requested.
#[tokio::test]
async fn an_unsupported_language_is_refused_before_ready() {
    let stt = FakeStt::new(Behaviour::RejectStart(ErrorCode::LanguageUnsupported));
    let address = serve(app_with_stt(Arc::clone(&stt))).await;

    let mut stream = open_stream(address, "").await;
    let frame = read_frame(&mut stream).await;
    assert_eq!(frame["type"], "error");
    assert_eq!(frame["code"], "speech_provider_unavailable");
    assert_eq!(stt.audio_bytes(), 0, "no audio is streamed before Ready");
}

/// A stream the service closes without its final is a provider error.
#[tokio::test]
async fn a_stream_closed_without_a_final_is_a_provider_error() {
    let stt = FakeStt::new(Behaviour::CloseWithoutFinal);
    let (mut stream, _address) = ready_socket(&stt).await;

    send_audio_frame(&mut stream, 256).await;
    let frame = read_frame(&mut stream).await;
    assert_eq!(frame["type"], "error");
    assert_eq!(frame["code"], "speech_provider_error");
}
