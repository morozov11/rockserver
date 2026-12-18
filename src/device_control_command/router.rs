//! Command routing, lifecycle tracking, idempotency, and timeouts.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use time::OffsetDateTime;
use uuid::Uuid;

use crate::{
    device_control::{
        CommandAccepted, CommandId, CommandResult, DeviceControlStore, DeviceId, StoreOutcome,
    },
    device_control_presence::ConnectionRegistry,
};

use super::catalog::StationCatalog;

mod admission;
mod execution;
mod support;

use support::{complete, send, terminal, validation_error};

pub(crate) use support::timestamp;

const MAX_CONNECTION_IN_FLIGHT: usize = 16;
const MAX_TARGET_IN_FLIGHT: usize = 8;
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_TIMEOUT: Duration = Duration::from_secs(30);

/// Safe protocol outcome sent only to the originating active controller connection.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommandError {
    /// Stable non-enumerating error code.
    pub code: &'static str,
}

#[derive(Clone)]
struct InFlight {
    owner_id: Uuid,
    controller_device_id: Uuid,
    controller_connection_id: Uuid,
    target_device_id: DeviceId,
    target_connection_id: Uuid,
    request_id: String,
}

/// Server-side command router shared by all authenticated control WebSocket sessions.
#[derive(Clone, Default)]
pub struct CommandRouter {
    state: Arc<Mutex<HashMap<CommandId, InFlight>>>,
    catalog: Option<Arc<dyn StationCatalog>>,
}

impl CommandRouter {
    /// Attaches the station catalog used to resolve `station.play_station` commands.
    ///
    /// A router without a catalog rejects station commands with `persistence_unavailable`
    /// before any lifecycle record is created.
    pub fn with_station_catalog(mut self, catalog: Arc<dyn StationCatalog>) -> Self {
        self.catalog = Some(catalog);
        self
    }

    /// Records a target acknowledgement only for the exact authenticated delivery generation.
    pub fn accepted(
        &self,
        registry: &ConnectionRegistry,
        owner_id: Uuid,
        device_id: Uuid,
        connection_id: Uuid,
        mut accepted: CommandAccepted,
    ) -> Result<(), CommandError> {
        let state = self
            .state
            .lock()
            .expect("command router mutex is not poisoned");
        let item = state.get(&accepted.command_id).ok_or(CommandError {
            code: "duplicate_command",
        })?;
        if item.owner_id != owner_id
            || item.target_device_id.0 != device_id
            || item.target_connection_id != connection_id
        {
            return Err(CommandError { code: "forbidden" });
        }
        accepted.accepted_at = timestamp(OffsetDateTime::now_utc());
        send(
            registry,
            owner_id,
            item.controller_device_id,
            item.controller_connection_id,
            "command.accepted",
            &accepted,
        )
    }

    /// Persists and forwards exactly one valid target terminal result.
    pub async fn result(
        &self,
        registry: &ConnectionRegistry,
        store: Option<&Arc<dyn DeviceControlStore>>,
        owner_id: Uuid,
        device_id: Uuid,
        connection_id: Uuid,
        mut result: CommandResult,
    ) -> Result<(), CommandError> {
        result.validate().map_err(validation_error)?;
        let item = self
            .state
            .lock()
            .expect("command router mutex is not poisoned")
            .get(&result.command_id)
            .cloned()
            .ok_or(CommandError {
                code: "duplicate_command",
            })?;
        if item.owner_id != owner_id
            || item.target_device_id.0 != device_id
            || item.target_connection_id != connection_id
        {
            return Err(CommandError { code: "forbidden" });
        }
        result.completed_at = timestamp(OffsetDateTime::now_utc());
        let Some(store) = store else {
            return Err(CommandError {
                code: "persistence_unavailable",
            });
        };
        self.finish(registry, store.as_ref(), result.command_id, result)
            .await;
        Ok(())
    }

    /// Fails only commands delivered to a disconnected exact generation; controller loss does not reroute work.
    pub async fn disconnected(
        &self,
        registry: &ConnectionRegistry,
        store: Option<&Arc<dyn DeviceControlStore>>,
        owner_id: Uuid,
        device_id: Uuid,
        connection_id: Uuid,
    ) {
        let Some(store) = store else {
            return;
        };
        let commands: Vec<_> = self
            .state
            .lock()
            .expect("command router mutex is not poisoned")
            .iter()
            .filter_map(|(command_id, item)| {
                (item.owner_id == owner_id
                    && item.target_device_id.0 == device_id
                    && item.target_connection_id == connection_id)
                    .then_some((*command_id, item.request_id.clone()))
            })
            .collect();
        for (command_id, request_id) in commands {
            self.finish(
                registry,
                store.as_ref(),
                command_id,
                terminal(&command_id, &request_id, "target_offline"),
            )
            .await;
        }
    }

    /// Terminates an in-flight command exactly once and never lets a stale timeout overwrite a result.
    async fn finish(
        &self,
        registry: &ConnectionRegistry,
        store: &dyn DeviceControlStore,
        command_id: CommandId,
        result: CommandResult,
    ) {
        let item = self
            .state
            .lock()
            .expect("command router mutex is not poisoned")
            .remove(&command_id);
        let Some(item) = item else {
            return;
        };
        if complete(store, item.owner_id, item.target_device_id, result.clone()).await
            == StoreOutcome::Accepted
        {
            let _ = send(
                registry,
                item.owner_id,
                item.controller_device_id,
                item.controller_connection_id,
                "command.result",
                &result,
            );
        }
    }
}
