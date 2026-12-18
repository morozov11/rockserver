//! Explicit target resolution: candidate filtering, device selection, and surface selection.

use crate::device_control::{DeviceId, Surface, SurfaceKind, ViewKind};

use super::model::{
    Clarification, ClarificationCode, DirectoryDevice, IntentError, IntentErrorCode, IntentTarget,
    ResolutionRequest, ResolutionResult,
};

/// Filters directory devices by the caller's compatibility predicate and optional canonical area.
pub(super) fn compatible_devices<'a>(
    request: &'a ResolutionRequest,
    target: Option<&IntentTarget>,
    predicate: impl Fn(&DirectoryDevice) -> bool,
) -> Vec<&'a DirectoryDevice> {
    let area_ids = target
        .and_then(|target| target.area_id.as_deref())
        .and_then(|area_id| canonical_area_devices(request, area_id));
    request
        .directory
        .devices
        .iter()
        .filter(|device| predicate(device))
        .filter(|device| {
            area_ids
                .as_ref()
                .is_none_or(|ids| ids.contains(&device.device.device_id))
        })
        .collect()
}

/// Applies the deterministic selector precedence: area validation, explicit device, explicit
/// surface, request-local current target, then a single remaining candidate.
pub(super) fn select_device<'a>(
    request: &'a ResolutionRequest,
    target: Option<&IntentTarget>,
    candidates: Vec<&'a DirectoryDevice>,
) -> Result<&'a DirectoryDevice, ResolutionResult> {
    if target
        .and_then(|target| target.area_id.as_deref())
        .is_some()
        && target
            .and_then(|target| target.area_id.as_deref())
            .and_then(|area_id| canonical_area_devices(request, area_id))
            .is_none()
    {
        return Err(ResolutionResult::Error(IntentError::code(
            IntentErrorCode::UnsupportedSelector,
        )));
    }
    if let Some(device_id) = target.and_then(|target| target.device_id) {
        return choose_exact(request, candidates, device_id);
    }
    if let Some(surface_id) = target.and_then(|target| target.surface_id.as_deref()) {
        let surface_candidates = candidates
            .into_iter()
            .filter(|device| {
                device
                    .manifest
                    .surfaces
                    .iter()
                    .any(|surface| surface.surface_id == surface_id)
            })
            .collect::<Vec<_>>();
        return choose_one(surface_candidates, ClarificationCode::AmbiguousTarget);
    }
    if let Some(device_id) = request
        .context
        .current_target
        .as_ref()
        .and_then(|target| target.device_id)
    {
        return choose_exact(request, candidates, device_id);
    }
    choose_one(candidates, ClarificationCode::AmbiguousTarget)
}

/// Selects one candidate by exact device ID, distinguishing a known offline device from an
/// otherwise unsupported target.
fn choose_exact<'a>(
    request: &'a ResolutionRequest,
    candidates: Vec<&'a DirectoryDevice>,
    device_id: DeviceId,
) -> Result<&'a DirectoryDevice, ResolutionResult> {
    let found = candidates
        .into_iter()
        .filter(|device| device.device.device_id == device_id)
        .collect::<Vec<_>>();
    if found.is_empty() {
        let code = request
            .directory
            .devices
            .iter()
            .find(|device| device.device.device_id == device_id)
            .filter(|device| !device.online)
            .map(|_| IntentErrorCode::TargetOffline)
            .unwrap_or(IntentErrorCode::CapabilityNotSupported);
        Err(ResolutionResult::Error(IntentError::code(code)))
    } else {
        choose_one(found, ClarificationCode::AmbiguousTarget)
    }
}

/// Requires exactly one candidate, returning a clarification question for zero or many.
pub(super) fn choose_one(
    candidates: Vec<&DirectoryDevice>,
    code: ClarificationCode,
) -> Result<&DirectoryDevice, ResolutionResult> {
    match candidates.as_slice() {
        [device] => Ok(device),
        [] => Err(ResolutionResult::Clarification(Clarification {
            code: ClarificationCode::MissingTarget,
            device_ids: Vec::new(),
            surface_ids: Vec::new(),
        })),
        _ => Err(ResolutionResult::Clarification(Clarification {
            code,
            device_ids: unique_device_ids(candidates.iter().map(|device| device.device.device_id)),
            surface_ids: Vec::new(),
        })),
    }
}

/// Selects the single display surface supporting `view`, narrowed by explicit or current target.
pub(super) fn select_surface<'a>(
    request: &ResolutionRequest,
    device: &'a DirectoryDevice,
    target: Option<&IntentTarget>,
    view: ViewKind,
) -> Result<&'a Surface, ResolutionResult> {
    let explicit = target.and_then(|target| target.surface_id.as_deref());
    let current = request
        .context
        .current_target
        .as_ref()
        .filter(|current| current.device_id == Some(device.device.device_id))
        .and_then(|current| current.surface_id.as_deref());
    let requested = explicit.or(current);
    let candidates = device
        .manifest
        .surfaces
        .iter()
        .filter(|surface| surface.kind == SurfaceKind::Display && surface.views.contains(&view))
        .filter(|surface| requested.is_none_or(|surface_id| surface.surface_id == surface_id))
        .collect::<Vec<_>>();
    match candidates.as_slice() {
        [surface] => Ok(surface),
        [] => Err(ResolutionResult::Error(IntentError::code(
            IntentErrorCode::CapabilityNotSupported,
        ))),
        _ => Err(ResolutionResult::Clarification(Clarification {
            code: ClarificationCode::AmbiguousSurface,
            device_ids: vec![device.device.device_id],
            surface_ids: candidates
                .iter()
                .map(|surface| surface.surface_id.clone())
                .collect(),
        })),
    }
}

/// Looks up an explicit per-request canonical area mapping; directory v1 has no stored areas.
pub(super) fn canonical_area_devices(
    request: &ResolutionRequest,
    area_id: &str,
) -> Option<Vec<DeviceId>> {
    request
        .context
        .canonical_areas
        .iter()
        .find(|area| area.area_id == area_id)
        .map(|area| area.device_ids.clone())
}

/// Deduplicates candidate device IDs while preserving deterministic directory order.
pub(super) fn unique_device_ids(ids: impl Iterator<Item = DeviceId>) -> Vec<DeviceId> {
    let mut result = Vec::new();
    for id in ids {
        if !result.contains(&id) {
            result.push(id);
        }
    }
    result
}
