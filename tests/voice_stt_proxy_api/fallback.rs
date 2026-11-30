//! The single-STT-outage fallback: voice is unavailable, text keeps working.

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use rockserver::http::{TEST_API_BEARER_TOKEN, router};
use tower::ServiceExt;

use super::common::*;

// ---------------------------------------------------------------------------
// Single-STT-outage fallback (acceptance scenario 1)
// ---------------------------------------------------------------------------

/// Without an STT address voice answers a clear error while text keeps working.
#[tokio::test]
async fn without_stt_voice_is_unavailable_but_text_search_and_transcripts_work() {
    let app = router();
    let address = serve(app.clone()).await;

    let mut stream = open_stream(address, "").await;
    let error = read_frame(&mut stream).await;
    assert_eq!(error["type"], "error");
    assert_eq!(error["code"], "speech_provider_unavailable");
    assert!(error["message"].as_str().is_some_and(|m| !m.is_empty()));

    // The transcript endpoint never needs the STT service.
    let transcript = app
        .clone()
        .oneshot(
            Request::post("/api/v1/voice/command")
                .header(header::CONTENT_TYPE, "application/json")
                .header(
                    header::AUTHORIZATION,
                    format!("Bearer {TEST_API_BEARER_TOKEN}"),
                )
                .body(Body::from(r#"{"transcript":"rock"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(transcript.status(), StatusCode::OK);
    let transcript = response_body(transcript).await;
    assert_eq!(transcript["transcript"], "rock");

    // Text search is unaffected too.
    let search = app
        .oneshot(
            Request::post("/api/v1/search")
                .header(header::CONTENT_TYPE, "application/json")
                .header(
                    header::AUTHORIZATION,
                    format!("Bearer {TEST_API_BEARER_TOKEN}"),
                )
                .body(Body::from(r#"{"query":"jazz"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(search.status(), StatusCode::OK);
}
