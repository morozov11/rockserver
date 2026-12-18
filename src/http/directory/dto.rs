//! Wire DTOs for the device-control directory projection.

use serde::{Deserialize, Serialize};

use crate::device_control::{
    DeviceCapabilities, DeviceControlScope, DeviceId, DeviceRole, DeviceStateSnapshot, Entity,
    EntityDomain, EntityState, Freshness, Surface,
};

/// Typed, currently-modelled directory filters. Home and area are deliberately not v1 filters.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::http) struct DirectoryFilters {
    /// Include devices declaring at least one entity in this domain.
    pub(super) domain: Option<EntityDomain>,
    /// Include devices declaring at least one entity with this class.
    pub(super) device_class: Option<String>,
}

/// Wire projection of one owner-scoped controller directory snapshot.
#[derive(Clone, Serialize)]
pub(crate) struct DirectoryDto {
    pub(crate) protocol_version: u8,
    pub(crate) generated_at: String,
    pub(crate) directory_revision: u64,
    pub(crate) granted_scopes: Vec<DeviceControlScope>,
    pub(crate) devices: Vec<DirectoryDeviceDto>,
}

/// Wire projection of one owned device and its granted directory facts.
#[derive(Clone, Serialize)]
pub(crate) struct DirectoryDeviceDto {
    pub(crate) device_id: DeviceId,
    pub(super) device_display_name: String,
    pub(super) device_type: String,
    pub(super) roles: Vec<DeviceRole>,
    pub(super) capabilities: DeviceCapabilities,
    pub(super) presence: PresenceDto,
    pub(super) state_freshness: FreshnessDto,
    /// Owner-scoped latest runtime state; stays absent without the state-read scope or a
    /// published snapshot, so receivers never mistake a fabricated default for an observation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) runtime_state: Option<DeviceStateSnapshot>,
    pub(super) entities: Vec<DirectoryEntityDto>,
    pub(super) surfaces: Vec<Surface>,
}

/// Wire projection of a device's online presence and latest activity timestamp.
#[derive(Clone, Serialize)]
pub(super) struct PresenceDto {
    pub(super) status: &'static str,
    pub(super) last_seen_at: Option<String>,
}

/// Wire projection of the always-present directory freshness facts for one device.
#[derive(Clone, Serialize)]
pub(super) struct FreshnessDto {
    pub(super) status: Freshness,
    pub(super) observed_at: Option<String>,
    pub(super) received_at: Option<String>,
    pub(super) stale_after: Option<String>,
}

/// Wire projection of one device entity and its optional state-read snapshot.
#[derive(Clone, Serialize)]
pub(super) struct DirectoryEntityDto {
    #[serde(flatten)]
    pub(super) entity: Entity,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) state: Option<EntityState>,
}
