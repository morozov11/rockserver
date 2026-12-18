//! Shared projection helpers for the device-control directory.

use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::{
    auth::OwnedDevice,
    device_control::{DeviceId, DeviceManifest, DeviceStateSnapshot, Freshness},
};

use super::dto::{
    DirectoryDeviceDto, DirectoryEntityDto, DirectoryFilters, FreshnessDto, PresenceDto,
};

/// Builds the wire projection for one owned device and its granted scopes.
pub(super) fn directory_device_dto(
    device: OwnedDevice,
    manifest: DeviceManifest,
    state_snapshot: Option<DeviceStateSnapshot>,
    entities: Vec<DirectoryEntityDto>,
    online: bool,
    include_states: bool,
) -> DirectoryDeviceDto {
    DirectoryDeviceDto {
        device_id: DeviceId(device.id),
        device_display_name: device.device_display_name,
        device_type: device.device_type,
        roles: manifest.roles,
        capabilities: manifest.capabilities,
        presence: presence_projection(online, device.last_seen_at),
        state_freshness: freshness(state_snapshot.as_ref()),
        runtime_state: runtime_state_projection(state_snapshot, include_states),
        entities,
        surfaces: manifest.surfaces,
    }
}

/// Projects the caller-visible presence status and last-seen timestamp for one device.
fn presence_projection(online: bool, last_seen_at: Option<String>) -> PresenceDto {
    PresenceDto {
        status: if online { "online" } else { "offline" },
        last_seen_at: if online { Some(now()) } else { last_seen_at },
    }
}

/// Checks whether a manifest has at least one entity matching the typed filters.
pub(super) fn matches_filters(manifest: &DeviceManifest, filters: &DirectoryFilters) -> bool {
    manifest.entities.iter().any(|entity| {
        filters
            .domain
            .as_ref()
            .is_none_or(|domain| domain == &entity.domain)
            && filters
                .device_class
                .as_ref()
                .is_none_or(|class| class == &entity.device_class)
    }) || (filters.domain.is_none() && filters.device_class.is_none())
}

/// Projects the always-present directory freshness facts from a loaded state snapshot.
pub(super) fn freshness(state: Option<&DeviceStateSnapshot>) -> FreshnessDto {
    let Some(state) = state else {
        return FreshnessDto {
            status: Freshness::Unknown,
            observed_at: None,
            received_at: None,
            stale_after: None,
        };
    };
    FreshnessDto {
        status: if state.received_at.is_some() {
            Freshness::Fresh
        } else {
            Freshness::Unknown
        },
        observed_at: Some(state.observed_at.as_str().to_owned()),
        received_at: state
            .received_at
            .as_ref()
            .map(|value| value.as_str().to_owned()),
        stale_after: None,
    }
}

/// Projects the persisted latest device state into the owner-scoped `runtime_state` field.
///
/// The snapshot is exposed only to callers holding the entity-state read scope and only when
/// the target actually published state. Without either, the field is omitted from the wire
/// entirely so controllers read "no data" rather than a fabricated `stopped` or `0%` default.
/// The value keeps the device's own monotonic `state_revision`; it is never a directory
/// revision or command identifier.
pub(super) fn runtime_state_projection(
    state_snapshot: Option<DeviceStateSnapshot>,
    include_states: bool,
) -> Option<DeviceStateSnapshot> {
    state_snapshot.filter(|_| include_states)
}

/// Returns the current UTC time formatted as an RFC 3339 timestamp.
pub(super) fn now() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .expect("RFC3339 formatter is valid")
}
