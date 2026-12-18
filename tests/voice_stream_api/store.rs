//! In-memory device-control store used by the voice stream test harness.

use std::{collections::HashMap, sync::Mutex};

use async_trait::async_trait;
use rockserver::device_control::{
    CommandId, CommandLifecycle, CommandReservation, CommandResult, DeviceCapability,
    DeviceControlStore, DeviceId, DeviceManifest, DeviceStateSnapshot, Entity, EntityState,
    StoreError, StoreOutcome, Surface,
};
use uuid::Uuid;

type Stored = (Uuid, DeviceId, CommandReservation, Option<CommandResult>);

/// Minimal device-control store that records reserved commands in memory.
#[derive(Default)]
pub struct MemoryStore {
    /// Commands keyed by command id, with owner, target, reservation, and result.
    pub commands: Mutex<HashMap<CommandId, Stored>>,
}

#[async_trait]
impl DeviceControlStore for MemoryStore {
    async fn apply_manifest(
        &self,
        _: Uuid,
        _: DeviceId,
        _: DeviceManifest,
    ) -> Result<StoreOutcome, StoreError> {
        Ok(StoreOutcome::Accepted)
    }

    async fn load_manifest(
        &self,
        _: Uuid,
        _: DeviceId,
    ) -> Result<Option<DeviceManifest>, StoreError> {
        Ok(None)
    }

    async fn list_entities(&self, _: Uuid, _: DeviceId) -> Result<Vec<Entity>, StoreError> {
        Ok(Vec::new())
    }

    async fn list_surfaces(&self, _: Uuid, _: DeviceId) -> Result<Vec<Surface>, StoreError> {
        Ok(Vec::new())
    }

    async fn list_capabilities(
        &self,
        _: Uuid,
        _: DeviceId,
    ) -> Result<Vec<DeviceCapability>, StoreError> {
        Ok(Vec::new())
    }

    async fn store_device_state(
        &self,
        _: Uuid,
        _: DeviceId,
        _: DeviceStateSnapshot,
    ) -> Result<StoreOutcome, StoreError> {
        Ok(StoreOutcome::Accepted)
    }

    async fn load_device_state(
        &self,
        _: Uuid,
        _: DeviceId,
    ) -> Result<Option<DeviceStateSnapshot>, StoreError> {
        Ok(None)
    }

    async fn store_entity_state(
        &self,
        _: Uuid,
        _: DeviceId,
        _: EntityState,
    ) -> Result<StoreOutcome, StoreError> {
        Ok(StoreOutcome::Accepted)
    }

    async fn load_entity_state(
        &self,
        _: Uuid,
        _: DeviceId,
        _: &str,
    ) -> Result<Option<EntityState>, StoreError> {
        Ok(None)
    }

    async fn reserve_command(
        &self,
        user_id: Uuid,
        device_id: DeviceId,
        request: CommandReservation,
    ) -> Result<StoreOutcome, StoreError> {
        self.commands.lock().unwrap().insert(
            request.command.command_id,
            (user_id, device_id, request, None),
        );
        Ok(StoreOutcome::Accepted)
    }

    async fn load_command(
        &self,
        user_id: Uuid,
        device_id: DeviceId,
        command_id: CommandId,
    ) -> Result<Option<CommandLifecycle>, StoreError> {
        Ok(self
            .commands
            .lock()
            .unwrap()
            .get(&command_id)
            .filter(|(owner, target, _, _)| *owner == user_id && *target == device_id)
            .map(|(_, _, request, result)| CommandLifecycle {
                command: request.command.clone(),
                result: result.clone(),
            }))
    }

    async fn complete_command(
        &self,
        user_id: Uuid,
        device_id: DeviceId,
        result: CommandResult,
    ) -> Result<StoreOutcome, StoreError> {
        let mut commands = self.commands.lock().unwrap();
        let Some((owner, target, _, stored_result)) = commands.get_mut(&result.command_id) else {
            return Ok(StoreOutcome::NotOwned);
        };
        if *owner != user_id || *target != device_id || stored_result.is_some() {
            return Ok(StoreOutcome::Conflict);
        }
        *stored_result = Some(result);
        Ok(StoreOutcome::Accepted)
    }

    async fn prune_commands(&self, _: u32) -> Result<u64, StoreError> {
        Ok(0)
    }
}
