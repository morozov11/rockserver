//! Unit tests for the service-to-public error mapping table.

use serde_json::json;

use crate::grpc::stt::v1::ErrorCode;
use crate::providers::stt::SttClientError;

use super::{start_failure, stream_failure};

/// Wire name of a public error code, as clients receive it.
fn code_name(error: super::PublicVoiceError) -> String {
    json!(error.0).as_str().unwrap().to_owned()
}

fn typed(code: ErrorCode) -> SttClientError {
    SttClientError::from_event_error(code)
}

#[test]
fn service_refusals_degrade_to_unavailable_at_both_phases() {
    for code in [
        ErrorCode::ProviderUnavailable,
        ErrorCode::LanguageUnsupported,
        ErrorCode::LimitExceeded,
    ] {
        assert_eq!(
            code_name(start_failure(&typed(code))),
            "speech_provider_unavailable"
        );
        assert_eq!(
            code_name(stream_failure(&typed(code))),
            "speech_provider_unavailable"
        );
    }
}

#[test]
fn service_deadline_is_a_timeout_at_both_phases() {
    let error = typed(ErrorCode::DeadlineExceeded);
    assert_eq!(code_name(start_failure(&error)), "speech_timeout");
    assert_eq!(code_name(stream_failure(&error)), "speech_timeout");
    assert!(error.is_transient(), "a deadline is a breaker failure");
}

#[test]
fn invalid_input_is_unavailable_before_ready_and_an_error_after_it() {
    let error = typed(ErrorCode::InvalidInput);
    assert_eq!(
        code_name(start_failure(&error)),
        "speech_provider_unavailable"
    );
    assert_eq!(code_name(stream_failure(&error)), "speech_provider_error");
}

#[test]
fn transport_loss_is_unavailable_before_ready_and_an_error_after_it() {
    let error = SttClientError::transient("STT stream ended without a final transcript");
    assert_eq!(
        code_name(start_failure(&error)),
        "speech_provider_unavailable"
    );
    assert_eq!(code_name(stream_failure(&error)), "speech_provider_error");
}

#[test]
fn an_unspecified_code_is_a_provider_error_and_never_silent() {
    let error = typed(ErrorCode::Unspecified);
    assert_eq!(code_name(start_failure(&error)), "speech_provider_error");
    assert_eq!(code_name(stream_failure(&error)), "speech_provider_error");
}

#[test]
fn typed_errors_carry_no_service_message_text() {
    let error = SttClientError::from_event_error(ErrorCode::LanguageUnsupported);
    assert_eq!(error.reason(), Some("language_unsupported"));
    assert!(!error.is_transient(), "refusals must not open the breaker");
}
