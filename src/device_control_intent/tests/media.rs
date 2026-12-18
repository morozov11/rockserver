//! Media, now-playing, and produced-payload validation tests.

use uuid::Uuid;

use crate::device_control::{DeviceCapability, DeviceId};
use crate::device_control_intent::{
    IntentError, IntentErrorCode, IntentTarget, MediaIntentAction, ResolutionResult, UserIntent,
    resolve,
};

use super::support::{device, request};

#[test]
fn media_and_now_playing_require_live_supported_targets() {
    let id = DeviceId(Uuid::new_v4());
    let mut offline = device(id, false, 1);
    let media = resolve(
        &request(vec![offline.clone()]),
        &UserIntent::Media {
            action: MediaIntentAction::Next,
            target: Some(IntentTarget {
                device_id: Some(id),
                ..IntentTarget::default()
            }),
        },
    );
    assert!(matches!(
        media,
        ResolutionResult::Clarification(_) | ResolutionResult::Error(_)
    ));
    offline.online = true;
    offline
        .manifest
        .capabilities
        .items
        .retain(|capability| !matches!(capability, DeviceCapability::Display { .. }));
    let now_playing = resolve(
        &request(vec![offline]),
        &UserIntent::ShowNowPlaying {
            target: Some(IntentTarget {
                device_id: Some(id),
                ..IntentTarget::default()
            }),
        },
    );
    assert!(matches!(
        now_playing,
        ResolutionResult::Clarification(_) | ResolutionResult::Error(_)
    ));
}

#[test]
fn produced_command_passes_protocol_validation_and_payload_is_bounded() {
    let id = DeviceId(Uuid::new_v4());
    let media_request = request(vec![device(id, true, 1)]);
    let result = resolve(
        &media_request,
        &UserIntent::Media {
            action: MediaIntentAction::SetMute { muted: true },
            target: Some(IntentTarget {
                device_id: Some(id),
                ..IntentTarget::default()
            }),
        },
    );
    let ResolutionResult::Plan(plan) = result else {
        panic!("expected plan");
    };
    assert!(
        plan.commands[0]
            .validate_at(&media_request.received_at)
            .is_ok()
    );
    let oversized = UserIntent::PlayRadio {
        station_id: "x".repeat(129),
        target: None,
    };
    assert!(matches!(
        resolve(&media_request, &oversized),
        ResolutionResult::Error(IntentError {
            code: IntentErrorCode::InvalidIntent,
            ..
        })
    ));

    let mut too_small = device(id, true, 2);
    for capability in &mut too_small.manifest.capabilities.items {
        if let DeviceCapability::Display { max_items, .. } = capability {
            *max_items = 1;
        }
    }
    let rejected = resolve(
        &request(vec![too_small]),
        &UserIntent::ShowSensors {
            target: Some(IntentTarget {
                device_id: Some(id),
                ..IntentTarget::default()
            }),
        },
    );
    assert!(matches!(
        rejected,
        ResolutionResult::Error(IntentError {
            code: IntentErrorCode::CapabilityNotSupported,
            ..
        })
    ));
}
