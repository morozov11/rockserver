//! Deterministic voice error and log-redaction tests.

use std::time::Duration;

use rockserver::http::DEFAULT_VOICE_COMMAND_TIMEOUT;
use tracing::instrument::WithSubscriber;

use super::common::*;

#[tokio::test]
async fn unsupported_intent_is_a_deterministic_error() {
    let unsupported = Harness::new("show weather", stations(1), DEFAULT_VOICE_COMMAND_TIMEOUT);
    assert_eq!(unsupported.run_error().await, "unsupported_intent");
}

#[tokio::test]
async fn silence_and_recognition_failure_have_frozen_error_codes() {
    let silent = Harness::with_stt(
        FakeStt::new(None),
        "play rock",
        stations(1),
        DEFAULT_VOICE_COMMAND_TIMEOUT,
    );
    assert_eq!(silent.run_error().await, "speech_not_recognized");

    let failed = Harness::with_stt(
        FakeStt::failing(),
        "play rock",
        stations(1),
        DEFAULT_VOICE_COMMAND_TIMEOUT,
    );
    assert_eq!(failed.run_error().await, "speech_provider_error");
}

#[tokio::test]
async fn offline_source_and_search_timeout_are_deterministic() {
    let offline = Harness::new_unregistered("play rock", stations(1), Duration::from_millis(1));
    assert_eq!(offline.run_start_error().await, "target_offline");

    let timed_out = Harness::new_with_search_delay(
        "play rock",
        stations(1),
        Duration::from_millis(1),
        Duration::from_millis(50),
    );
    assert_eq!(timed_out.run_error().await, "search_timeout");
}

#[tokio::test]
async fn recognized_text_is_not_written_to_logs() {
    let marker = "SECRET_TRANSCRIPT_NEVER_LOGGED";
    let harness = Harness::new(marker, stations(1), DEFAULT_VOICE_COMMAND_TIMEOUT);
    let logs = LogWriter::default();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .without_time()
        .with_writer(logs.clone())
        .finish();
    async {
        assert_eq!(harness.run_error().await, "unsupported_intent");
    }
    .with_subscriber(subscriber)
    .await;
    let output = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    assert!(!output.contains(marker));
}
