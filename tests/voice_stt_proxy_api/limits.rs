//! Public limits enforced before anything reaches the service.

use std::time::Duration;

use super::common::*;

// ---------------------------------------------------------------------------
// Public limits are enforced before the service
// ---------------------------------------------------------------------------

/// An oversized or malformed chunk is refused before it is queued to the service.
#[tokio::test]
async fn an_invalid_chunk_is_refused_before_the_service_sees_it() {
    let stt = FakeStt::new(Behaviour::FinalAfterCommit("rock".to_owned()));
    let (mut stream, _address) = ready_socket(&stt).await;

    send_audio_frame(&mut stream, MAX_CHUNK_BYTES + 2).await;
    let frame = read_frame(&mut stream).await;
    assert_eq!(frame["type"], "error");
    assert_eq!(frame["code"], "audio_chunk_invalid");
    assert_eq!(
        stt.audio_bytes(),
        0,
        "the rejected chunk never reaches the service"
    );
}

/// Audio beyond the 60-second public limit is cut off before the service.
#[tokio::test]
async fn audio_over_the_session_limit_is_cut_off_before_the_service() {
    let stt = FakeStt::new(Behaviour::FinalAfterCommit("rock".to_owned()));
    let (mut stream, _address) = ready_socket(&stt).await;

    // 59 full frames are just under 60 seconds of 16 kHz mono PCM.
    for _ in 0..FRAMES_WITHIN_LIMIT {
        send_audio_frame(&mut stream, MAX_CHUNK_BYTES).await;
    }
    // One more frame crosses the whole-second limit.
    send_audio_frame(&mut stream, MAX_CHUNK_BYTES).await;

    let frame = read_until(&mut stream, "error").await;
    assert_eq!(frame["code"], "audio_too_large");
    let limit_bytes = MAX_CHUNK_BYTES * FRAMES_WITHIN_LIMIT;
    wait_until(|| stt.audio_bytes() >= limit_bytes).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(
        stt.audio_bytes(),
        limit_bytes,
        "nothing over the public limit is forwarded to the service"
    );
    assert_eq!(stt.commits(), 0, "a limit breach never commits the session");
}
