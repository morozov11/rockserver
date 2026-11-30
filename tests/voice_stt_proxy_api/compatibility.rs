//! Session language through the E5 communication chain and the deprecated
//! `recognizer_mode` start field.

use std::sync::Arc;

use super::common::*;

// ---------------------------------------------------------------------------
// Session language and `recognizer_mode` compatibility
// ---------------------------------------------------------------------------

/// The recognition language follows the E5 communication chain over the start
/// frame's locale, restricted to published languages, defaulting to English.
#[tokio::test]
async fn session_language_follows_the_communication_chain() {
    for (extra, expected) in [
        (r#", "locale":"ru-RU""#, "ru"),
        (r#", "locale":"en-US""#, "en"),
        // No language module is published for German, so the chain falls back.
        (r#", "locale":"de-DE""#, "en"),
        ("", "en"),
    ] {
        let stt = FakeStt::new(Behaviour::FinalAfterCommit("rock".to_owned()));
        let address = serve(app_with_stt(Arc::clone(&stt))).await;

        let mut stream = open_stream(address, extra).await;
        assert_eq!(read_frame(&mut stream).await["type"], "ready", "{expected}");
        assert_eq!(stt.start().language, expected, "locale {extra}");
    }
}

/// `recognizer_mode` is accepted and ignored: both legacy values run the same
/// service-selected recognition, and a value outside the frozen vocabulary stays
/// a validation failure exactly as before.
#[tokio::test]
async fn recognizer_mode_is_accepted_and_ignored() {
    for mode in ["buffered_v1", "streaming_v3"] {
        let stt = FakeStt::new(Behaviour::FinalAfterCommit("rock".to_owned()));
        let address = serve(app_with_stt(Arc::clone(&stt))).await;

        let mut stream = open_stream(address, &format!(r#", "recognizer_mode":"{mode}""#)).await;
        assert_eq!(read_frame(&mut stream).await["type"], "ready", "{mode}");
        commit(&mut stream).await;
        let frame = read_frame(&mut stream).await;
        assert_eq!(frame["type"], "transcript", "{mode}");
        assert_eq!(frame["is_final"], true, "{mode}");
        assert_eq!(stt.start().language, "en", "{mode}");
    }

    let stt = FakeStt::new(Behaviour::FinalAfterCommit("rock".to_owned()));
    let address = serve(app_with_stt(Arc::clone(&stt))).await;
    let mut stream = open_stream(address, r#", "recognizer_mode":"bogus""#).await;
    let error = read_frame(&mut stream).await;
    assert_eq!(error["type"], "error");
    assert_eq!(error["code"], "validation_failed");
    assert!(error["details"]["recognizer_mode"].is_string());
    assert!(
        stt.starts.lock().unwrap().is_empty(),
        "no session reaches the service"
    );
}
