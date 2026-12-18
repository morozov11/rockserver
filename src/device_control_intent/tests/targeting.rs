//! Target precedence, ambiguity, and ownership policy tests.

use uuid::Uuid;

use crate::device_control::DeviceId;
use crate::device_control_intent::{
    Clarification, ClarificationCode, CurrentTarget, IntentError, IntentErrorCode, IntentTarget,
    ResolutionResult, UserIntent, resolve,
};

use super::support::{device, request};

#[test]
fn target_ambiguity_never_broadcasts() {
    let result = resolve(
        &request(vec![
            device(DeviceId(Uuid::new_v4()), true, 1),
            device(DeviceId(Uuid::new_v4()), true, 1),
        ]),
        &UserIntent::ShowSensors { target: None },
    );
    assert!(matches!(
        result,
        ResolutionResult::Clarification(Clarification {
            code: ClarificationCode::AmbiguousTarget,
            ..
        })
    ));
}

#[test]
fn explicit_target_and_request_local_current_target_win_deterministically() {
    let first = DeviceId(Uuid::new_v4());
    let second = DeviceId(Uuid::new_v4());
    let explicit = resolve(
        &request(vec![device(first, true, 1), device(second, true, 1)]),
        &UserIntent::ShowSensors {
            target: Some(IntentTarget {
                device_id: Some(second),
                surface_id: Some("display.main".into()),
                area_id: None,
            }),
        },
    );
    let ResolutionResult::Plan(explicit) = explicit else {
        panic!("expected explicit plan");
    };
    assert_eq!(explicit.commands[0].target.device_id, second);

    let mut contextual = request(vec![device(first, true, 1), device(second, true, 1)]);
    contextual.context.current_target = Some(CurrentTarget {
        device_id: Some(first),
        surface_id: Some("display.main".into()),
    });
    let current = resolve(&contextual, &UserIntent::ShowSensors { target: None });
    let ResolutionResult::Plan(current) = current else {
        panic!("expected current target plan");
    };
    assert_eq!(current.commands[0].target.device_id, first);
}

#[test]
fn cross_owner_area_and_current_target_follow_explicit_policy() {
    let id = DeviceId(Uuid::new_v4());
    let mut cross_owner_request = request(vec![device(id, true, 1)]);
    cross_owner_request.directory.owner_id = Uuid::new_v4();
    let cross_owner = resolve(
        &cross_owner_request,
        &UserIntent::ShowSensors {
            target: Some(IntentTarget {
                device_id: Some(id),
                ..IntentTarget::default()
            }),
        },
    );
    assert!(matches!(
        cross_owner,
        ResolutionResult::Error(IntentError {
            code: IntentErrorCode::Forbidden,
            ..
        })
    ));
    let request = request(vec![device(id, true, 1)]);
    let unsupported_area = resolve(
        &request,
        &UserIntent::ShowSensors {
            target: Some(IntentTarget {
                area_id: Some("kitchen".into()),
                ..IntentTarget::default()
            }),
        },
    );
    assert!(matches!(
        unsupported_area,
        ResolutionResult::Error(IntentError {
            code: IntentErrorCode::UnsupportedSelector,
            ..
        })
    ));
}
