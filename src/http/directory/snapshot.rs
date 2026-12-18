//! Account-owned directory snapshot builder shared by control sessions and HTTP.

use crate::device_control::{DeviceControlScope, DeviceControlStore, DeviceId, DeviceManifest};

use super::super::state::AppState;
use super::{
    MAX_DIRECTORY_DEVICES,
    dto::{DirectoryDto, DirectoryEntityDto, DirectoryFilters},
    projection::{directory_device_dto, matches_filters, now},
};

/// Builds one account-owned snapshot after the caller's scope has already been verified.
pub(crate) async fn snapshot(
    state: &AppState,
    user_id: uuid::Uuid,
    scopes: &[DeviceControlScope],
    filters: &DirectoryFilters,
    cursor: u64,
) -> Result<DirectoryDto, ()> {
    let (Some(account_store), Some(control_store)) =
        (state.account_store.as_ref(), state.control_store.as_ref())
    else {
        return Err(());
    };
    let devices = account_store
        .list_owned_devices(user_id)
        .await
        .map_err(|_| ())?;
    if devices.len() > MAX_DIRECTORY_DEVICES {
        return Err(());
    }
    let include_states = scopes.contains(&DeviceControlScope::EntityStateRead);
    let mut entries = Vec::new();
    for device in devices {
        let device_id = DeviceId(device.id);
        let Some(manifest) = control_store
            .load_manifest(user_id, device_id)
            .await
            .map_err(|_| ())?
        else {
            continue;
        };
        if !matches_filters(&manifest, filters) {
            continue;
        }
        let state_snapshot = control_store
            .load_device_state(user_id, device_id)
            .await
            .map_err(|_| ())?;
        let entities = snapshot_entities(
            &**control_store,
            user_id,
            device_id,
            &manifest,
            include_states,
        )
        .await?;
        let online = state
            .control_registry
            .active_for(user_id, device.id)
            .is_some();
        entries.push(directory_device_dto(
            device,
            manifest,
            state_snapshot,
            entities,
            online,
            include_states,
        ));
    }
    Ok(DirectoryDto {
        protocol_version: 1,
        generated_at: now(),
        directory_revision: cursor.max(1),
        granted_scopes: scopes.to_vec(),
        devices: entries,
    })
}

/// Loads per-entity state for one device, omitting state reads for unscoped callers.
async fn snapshot_entities(
    control_store: &dyn DeviceControlStore,
    user_id: uuid::Uuid,
    device_id: DeviceId,
    manifest: &DeviceManifest,
    include_states: bool,
) -> Result<Vec<DirectoryEntityDto>, ()> {
    let mut entities = Vec::with_capacity(manifest.entities.len());
    for entity in manifest.entities.clone() {
        let entity_state = if include_states {
            control_store
                .load_entity_state(user_id, device_id, &entity.entity_id)
                .await
                .map_err(|_| ())?
        } else {
            None
        };
        entities.push(DirectoryEntityDto {
            entity,
            state: entity_state,
        });
    }
    Ok(entities)
}
