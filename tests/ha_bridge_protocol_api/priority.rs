//! Close/replacement priority over queued outbound recording frames.

use rockserver::recording::{OutputFormat, SourceCodec};
use uuid::Uuid;

use super::common::{OWNER, connect_capable, passthrough_start, sha, started};

#[tokio::test]
async fn revoke_closes_before_any_queued_recording_frames_are_sent() {
    let (_server, mut client, hub) = connect_capable(&["passthrough"]).await;
    let mut first = started(hub.start_recording(
        OWNER,
        passthrough_start(
            Uuid::new_v4(),
            "recordings/s/queued-a.mp3",
            SourceCodec::Mp3,
            OutputFormat::Mp3,
            128_000,
        ),
    ));
    let mut second = started(hub.start_recording(
        OWNER,
        passthrough_start(
            Uuid::new_v4(),
            "recordings/s/queued-b.mp3",
            SourceCodec::Mp3,
            OutputFormat::Mp3,
            128_000,
        ),
    ));
    // All calls are synchronous, so the server loop cannot drain these queued frames before
    // the synchronous owner removal below.
    first.send_chunk(b"queued-1").unwrap();
    first.send_chunk(b"queued-2").unwrap();
    first.finish(30_000, Some(8), Some(sha(1))).unwrap();
    second.send_chunk(b"queued-3").unwrap();

    assert!(hub.disconnect_owner(OWNER));
    let (code, reason) = client.read_close().await;
    assert_eq!(code, Some(1008));
    assert_eq!(
        reason, "stale_session",
        "the first frame after revoke must be stale_session close, never recording.*"
    );
}
