//! Real-socket backpressure tests for the bounded outbound queue and write timeout.

use std::time::Duration;

use rockserver::{
    http::{RecordingBridgeError, RecordingBridgeHub, RecordingBridgeTimeouts},
    recording::{OutputFormat, SourceCodec},
};
use uuid::Uuid;

use super::common::{OWNER, connect_capable, connect_with_hub, passthrough_start, started};

fn spec(id: Uuid) -> rockserver::http::RecordingStartSpec {
    passthrough_start(
        id,
        &format!("recordings/s/slow-{id}.mp3"),
        SourceCodec::Mp3,
        OutputFormat::Mp3,
        128_000,
    )
}

#[tokio::test]
async fn outbound_queue_of_128_frames_fills_through_a_real_socket() {
    let (_server, _client, hub) = connect_capable(&["passthrough"]).await;
    let mut recording = started(hub.start_recording(OWNER, spec(Uuid::new_v4())));
    let chunk = vec![0x15_u8; 64];
    for _ in 0..127 {
        recording.send_chunk(&chunk).unwrap();
    }
    assert_eq!(
        recording.send_chunk(&chunk),
        Err(RecordingBridgeError::QueueFull),
        "start + 127 chunks fill the 128-frame queue"
    );
    assert!(hub.is_online(OWNER));
}

#[tokio::test]
async fn slow_client_outbound_write_times_out_and_unregisters_bridge() {
    let hub = RecordingBridgeHub::with_timeouts(RecordingBridgeTimeouts {
        outbound_send: Duration::from_millis(80),
        ..RecordingBridgeTimeouts::default()
    });
    let (_server, _client) = connect_with_hub(hub.clone(), &["passthrough"]).await;
    let chunk = vec![0x22_u8; 16 * 1024];
    let mut recording = started(hub.start_recording(OWNER, spec(Uuid::new_v4())));
    let drive = async {
        'drive: loop {
            if !hub.is_online(OWNER) {
                break;
            }
            match recording.send_chunk(&chunk) {
                Ok(()) => tokio::task::yield_now().await,
                Err(
                    RecordingBridgeError::QueueFull
                    | RecordingBridgeError::Disconnected
                    | RecordingBridgeError::BridgeOffline,
                ) => loop {
                    if !hub.is_online(OWNER) {
                        break 'drive;
                    }
                    tokio::time::sleep(Duration::from_millis(1)).await;
                    match hub.start_recording(OWNER, spec(Uuid::new_v4())) {
                        Ok(next) => {
                            recording = next;
                            break;
                        }
                        Err(
                            RecordingBridgeError::QueueFull
                            | RecordingBridgeError::Disconnected
                            | RecordingBridgeError::BridgeOffline,
                        ) => continue,
                        Err(other) => panic!("unexpected start error: {other:?}"),
                    }
                },
                Err(other) => panic!("unexpected chunk error: {other:?}"),
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(5), drive)
        .await
        .expect("a stalled client must trigger the bounded outbound write timeout");
    assert!(!hub.is_online(OWNER));
}
