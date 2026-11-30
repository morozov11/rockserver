//! Interim transcripts and early finals from streaming providers.

use std::time::Duration;

use tokio::io::AsyncReadExt;

use super::common::*;

// ---------------------------------------------------------------------------
// Interim transcripts and early finals
// ---------------------------------------------------------------------------

/// The public protocol already has interim transcripts: they are forwarded as
/// non-final `transcript` frames ahead of the single final.
#[tokio::test]
async fn interim_transcripts_are_forwarded_before_the_final() {
    let stt = FakeStt::new(Behaviour::Partials(vec![
        "calm".to_owned(),
        "calm ja".to_owned(),
    ]));
    let (mut stream, _address) = ready_socket(&stt).await;

    commit(&mut stream).await;
    let first = read_frame(&mut stream).await;
    assert_eq!(first["type"], "transcript");
    assert_eq!(first["is_final"], false);
    assert_eq!(first["transcript"], "calm");
    let second = read_frame(&mut stream).await;
    assert_eq!(second["is_final"], false);
    let final_frame = read_frame(&mut stream).await;
    assert_eq!(final_frame["is_final"], true);
    assert_eq!(final_frame["transcript"], "calm jazz");
    let result = read_frame(&mut stream).await;
    assert_eq!(result["type"], "result");
    assert_eq!(result["transcript"], "calm jazz");
}

/// A buffered provider sends nothing before commit: no interim frames exist.
#[tokio::test]
async fn a_buffered_provider_emits_no_interim_frames() {
    let stt = FakeStt::new(Behaviour::FinalAfterCommit("rock".to_owned()));
    let (mut stream, _address) = ready_socket(&stt).await;

    send_audio_frame(&mut stream, 512).await;
    assert!(
        tokio::time::timeout(Duration::from_millis(300), stream.read_u8())
            .await
            .is_err(),
        "no frame may arrive before the commit"
    );
    commit(&mut stream).await;
    let frame = read_frame(&mut stream).await;
    assert_eq!(frame["type"], "transcript");
    assert_eq!(frame["is_final"], true);
}

/// A streaming provider may finalize before the client commits: the final is
/// forwarded once, the terminal result still waits for the commit, and the commit
/// never repeats the final frame.
#[tokio::test]
async fn an_early_final_is_forwarded_once_and_the_result_waits_for_commit() {
    let stt = FakeStt::new(Behaviour::FinalBeforeCommit("calm jazz".to_owned()));
    let (mut stream, _address) = ready_socket(&stt).await;

    send_audio_frame(&mut stream, 512).await;
    let early = read_frame(&mut stream).await;
    assert_eq!(early["type"], "transcript");
    assert_eq!(early["is_final"], true);
    assert_eq!(early["transcript"], "calm jazz");
    assert!(
        tokio::time::timeout(Duration::from_millis(300), stream.read_u8())
            .await
            .is_err(),
        "the terminal result must wait for the client's commit"
    );

    commit(&mut stream).await;
    let next = read_frame(&mut stream).await;
    assert_eq!(
        next["type"], "result",
        "the final transcript is not repeated"
    );
    assert_eq!(next["transcript"], "calm jazz");
    wait_until(|| stt.commits() == 1).await;
}
