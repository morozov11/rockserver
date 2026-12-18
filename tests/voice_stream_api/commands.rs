//! Device voice command routing tests: playback, volume, and navigation.

use rockserver::{
    device_control::{CommandBody, CommandStatus, DeviceId, VolumeCommand},
    http::DEFAULT_VOICE_COMMAND_TIMEOUT,
};

use super::common::*;

#[tokio::test]
async fn device_voice_routes_stop_resume_and_volume_through_the_normal_router() {
    for (transcript, expected, expected_intent) in [
        ("stop", ExpectedCommand::Stop, "stop"),
        ("volume 37", ExpectedCommand::Volume(37), "set_volume"),
        ("resume", ExpectedCommand::Resume, "resume"),
        ("громче", ExpectedCommand::VolumeChange(5), "volume_change"),
        ("тише", ExpectedCommand::VolumeChange(-5), "volume_change"),
    ] {
        let harness = Harness::new(transcript, stations(1), DEFAULT_VOICE_COMMAND_TIMEOUT);
        let (command, frame) = harness.run_success_pair().await;
        assert_eq!(command.target.device_id, DeviceId(harness.device_id));
        assert_eq!(frame["intent"], expected_intent);
        match (expected, command.body) {
            (ExpectedCommand::Stop, CommandBody::Playback { action }) => {
                assert_eq!(action, "stop");
            }
            (ExpectedCommand::Resume, CommandBody::Playback { action }) => {
                assert_eq!(action, "play");
            }
            (
                ExpectedCommand::Volume(level),
                CommandBody::Volume {
                    command: VolumeCommand::SetLevel { level: actual },
                },
            ) => assert_eq!(actual, level),
            (
                ExpectedCommand::VolumeChange(delta),
                CommandBody::Volume {
                    command: VolumeCommand::Change { delta: actual },
                },
            ) => assert_eq!(actual, delta),
            (_, body) => panic!("unexpected routed command: {body:?}"),
        }
    }
}

#[tokio::test]
async fn device_voice_routes_navigation_when_the_manifest_declares_it() {
    for (transcript, expected_action, expected_intent) in [
        ("next", "next", "next_station"),
        ("previous", "previous", "previous_station"),
    ] {
        let harness = Harness::with_manifest(
            transcript,
            stations(1),
            DEFAULT_VOICE_COMMAND_TIMEOUT,
            navigating_manifest(),
        );
        let (command, frame) = harness.run_success_pair().await;
        assert_eq!(command.target.device_id, DeviceId(harness.device_id));
        assert_eq!(frame["intent"], expected_intent);
        match command.body {
            CommandBody::Playback { action } => assert_eq!(action, expected_action),
            body => panic!("unexpected routed command: {body:?}"),
        }
    }
}

#[tokio::test]
async fn navigation_without_manifest_support_is_rejected_without_side_effects() {
    for transcript in ["next", "previous"] {
        let harness = Harness::new(transcript, stations(1), DEFAULT_VOICE_COMMAND_TIMEOUT);
        assert_eq!(harness.run_error().await, "capability_not_supported");
        assert!(harness.store.commands.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn device_voice_returns_failed_terminal_command_status() {
    let harness = Harness::new("stop", stations(1), DEFAULT_VOICE_COMMAND_TIMEOUT);
    let (command, frame) = harness.run_terminal(CommandStatus::Failed, "failed").await;
    assert!(matches!(command.body, CommandBody::Playback { .. }));
    // The intent echo survives a failure so clients can say what did not work.
    assert_eq!(frame["intent"], "stop");
}
