//! The session lifecycle over the buffered fake: full cycle, silence, cancel, disconnect.

use std::sync::atomic::Ordering;

use tokio::io::AsyncWriteExt;

use super::common::*;

// ---------------------------------------------------------------------------
// Full cycle
// ---------------------------------------------------------------------------

/// Start, audio, commit, the single final, and the search result.
#[tokio::test]
async fn full_cycle_delivers_ready_transcript_and_result() {
    let stt = FakeStt::new(Behaviour::FinalAfterCommit("rock".to_owned()));
    let (mut stream, _address) = ready_socket(&stt).await;

    send_audio_frame(&mut stream, 1_024).await;
    send_audio_frame(&mut stream, 2_048).await;
    commit(&mut stream).await;

    let transcript = read_frame(&mut stream).await;
    assert_eq!(transcript["type"], "transcript");
    assert_eq!(transcript["transcript"], "rock");
    assert_eq!(transcript["is_final"], true);
    let result = read_frame(&mut stream).await;
    assert_eq!(result["type"], "result");
    assert_eq!(result["transcript"], "rock");
    assert!(!result["stations"].as_array().unwrap().is_empty());

    wait_until(|| stt.drops.load(Ordering::SeqCst) == 1).await;
    assert_eq!(stt.commits(), 1, "commit is forwarded exactly once");
    assert_eq!(stt.audio_bytes(), 1_024 + 2_048);
    assert_eq!(stt.start().sample_rate_hz, 16_000);
}

/// Silence is the service's empty final, not an error.
#[tokio::test]
async fn silence_is_an_empty_final_and_becomes_speech_not_recognized() {
    let stt = FakeStt::new(Behaviour::FinalAfterCommit(String::new()));
    let (mut stream, _address) = ready_socket(&stt).await;

    commit(&mut stream).await;
    let transcript = read_frame(&mut stream).await;
    assert_eq!(transcript["type"], "transcript");
    assert_eq!(transcript["is_final"], true);
    assert_eq!(transcript["transcript"], "");
    let error = read_frame(&mut stream).await;
    assert_eq!(error["type"], "error");
    assert_eq!(error["code"], "speech_not_recognized");
}

/// Cancel answers one terminal error and releases the stream with no final.
#[tokio::test]
async fn cancel_releases_the_stream_without_a_final() {
    let stt = FakeStt::new(Behaviour::FinalAfterCommit("never delivered".to_owned()));
    let (mut stream, _address) = ready_socket(&stt).await;

    send_audio_frame(&mut stream, 512).await;
    cancel(&mut stream).await;

    let error = read_frame(&mut stream).await;
    assert_eq!(error["type"], "error");
    assert_eq!(error["code"], "cancelled");
    wait_until(|| stt.cancels.load(Ordering::SeqCst) == 1).await;
    assert_eq!(stt.commits(), 0, "a cancelled session is never committed");
}

/// A client that disconnects mid-stream cancels the service call without a final.
#[tokio::test]
async fn client_disconnect_cancels_the_service_call_without_a_final() {
    let stt = FakeStt::new(Behaviour::FinalAfterCommit("never delivered".to_owned()));
    let (mut stream, _address) = ready_socket(&stt).await;

    send_audio_frame(&mut stream, 512).await;
    stream.shutdown().await.unwrap();
    drop(stream);

    wait_until(|| stt.drops.load(Ordering::SeqCst) == 1).await;
    assert_eq!(
        stt.commits(),
        0,
        "a vanished client leaves the session uncommitted"
    );
}
