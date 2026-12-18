//! Shared deterministic fakes and fixtures for command-router tests.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::{
    device_control::{
        CommandBody, CommandId, CommandReservation, CommandResult, DeviceCapabilities,
        DeviceCapability, DeviceCommand, DeviceControlScope, DeviceControlStore, DeviceId,
        DeviceManifest, DeviceRole, DeviceStateSnapshot, Entity, EntityState, StoreError,
        StoreOutcome, Surface,
    },
    device_control_command::{CommandError, CommandRouter, ResolvedStation, StationCatalog},
    device_control_presence::{ConnectionRegistry, OutboundFrame},
    search::RepositoryError,
};

type StoredCommand = (Uuid, DeviceId, CommandReservation, Option<CommandResult>);

/// Deterministic station catalog fake; stream URLs are inert test placeholders only.
pub(super) struct FakeCatalog {
    pub(super) stations: HashMap<String, ResolvedStation>,
    pub(super) unavailable: bool,
}

impl FakeCatalog {
    pub(super) fn with_stations(stations: &[(&str, &str, &str)]) -> Arc<Self> {
        Arc::new(Self {
            stations: stations
                .iter()
                .map(|(id, name, url)| {
                    (
                        (*id).to_owned(),
                        ResolvedStation {
                            stream_uri: (*url).to_owned(),
                            presentation: crate::device_control::StationPresentation {
                                name: (*name).to_owned(),
                                icon_url: None,
                            },
                        },
                    )
                })
                .collect(),
            unavailable: false,
        })
    }
}

#[async_trait]
impl StationCatalog for FakeCatalog {
    async fn station(&self, station_id: &str) -> Result<Option<ResolvedStation>, RepositoryError> {
        if self.unavailable {
            return Err(RepositoryError::new(
                "station catalog fixture",
                std::io::Error::other("fixture catalog failure"),
            ));
        }
        Ok(self.stations.get(station_id).cloned())
    }
}

#[derive(Default)]
pub(super) struct MemoryStore {
    commands: Mutex<HashMap<CommandId, StoredCommand>>,
    manifests: Mutex<HashMap<(Uuid, DeviceId), DeviceManifest>>,
}

#[async_trait]
impl DeviceControlStore for MemoryStore {
    async fn apply_manifest(
        &self,
        user: Uuid,
        device: DeviceId,
        manifest: DeviceManifest,
    ) -> Result<StoreOutcome, StoreError> {
        self.manifests
            .lock()
            .expect("test mutex")
            .insert((user, device), manifest);
        Ok(StoreOutcome::Accepted)
    }
    async fn load_manifest(
        &self,
        user: Uuid,
        device: DeviceId,
    ) -> Result<Option<DeviceManifest>, StoreError> {
        Ok(self
            .manifests
            .lock()
            .expect("test mutex")
            .get(&(user, device))
            .cloned())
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
        user: Uuid,
        device: DeviceId,
        request: CommandReservation,
    ) -> Result<StoreOutcome, StoreError> {
        let mut commands = self.commands.lock().expect("test mutex");
        match commands.get(&request.command.command_id) {
            Some((stored_user, stored_device, stored, _))
                if *stored_user == user
                    && *stored_device == device
                    && stored.fingerprint == request.fingerprint =>
            {
                Ok(StoreOutcome::Replay)
            }
            Some(_) => Ok(StoreOutcome::Conflict),
            None => {
                commands.insert(request.command.command_id, (user, device, request, None));
                Ok(StoreOutcome::Accepted)
            }
        }
    }
    async fn load_command(
        &self,
        user: Uuid,
        device: DeviceId,
        command_id: CommandId,
    ) -> Result<Option<crate::device_control::CommandLifecycle>, StoreError> {
        Ok(self
            .commands
            .lock()
            .expect("test mutex")
            .get(&command_id)
            .filter(|(stored_user, stored_device, _, _)| {
                *stored_user == user && *stored_device == device
            })
            .map(
                |(_, _, request, result)| crate::device_control::CommandLifecycle {
                    command: request.command.clone(),
                    result: result.clone(),
                },
            ))
    }
    async fn complete_command(
        &self,
        user: Uuid,
        device: DeviceId,
        result: CommandResult,
    ) -> Result<StoreOutcome, StoreError> {
        let mut commands = self.commands.lock().expect("test mutex");
        let Some((stored_user, stored_device, _, prior)) = commands.get_mut(&result.command_id)
        else {
            return Ok(StoreOutcome::NotOwned);
        };
        if *stored_user != user || *stored_device != device {
            return Ok(StoreOutcome::NotOwned);
        }
        if let Some(prior) = prior {
            return Ok(if *prior == result {
                StoreOutcome::Replay
            } else {
                StoreOutcome::Conflict
            });
        }
        *prior = Some(result);
        Ok(StoreOutcome::Accepted)
    }
    async fn prune_commands(&self, _: u32) -> Result<u64, StoreError> {
        Ok(0)
    }
}

pub(super) fn manifest(
    roles: Vec<DeviceRole>,
    capabilities: Vec<DeviceCapability>,
) -> DeviceManifest {
    DeviceManifest {
        manifest_revision: 1,
        roles,
        capabilities: DeviceCapabilities {
            revision: 1,
            items: capabilities,
        },
        entities: Vec::new(),
        surfaces: Vec::new(),
    }
}

pub(super) fn register(
    registry: &ConnectionRegistry,
    owner: Uuid,
    device: Uuid,
    manifest: DeviceManifest,
    scopes: Vec<DeviceControlScope>,
) -> (Uuid, mpsc::Receiver<OutboundFrame>) {
    let connection = Uuid::new_v4();
    let (replacement, _) = registry.replacement_channel();
    let (outbound, receiver) = registry.outbound_channel();
    registry.register(
        crate::device_control_presence::ConnectionRegistration {
            user_id: owner,
            device_id: device,
            connection_id: connection,
            replacement,
            outbound,
            manifest,
            scopes,
        },
        std::time::Instant::now(),
    );
    (connection, receiver)
}

pub(super) fn command(target: Uuid) -> DeviceCommand {
    DeviceCommand {
        command_id: CommandId(Uuid::new_v4()),
        target: crate::device_control::CommandTarget {
            device_id: DeviceId(target),
            entity_id: None,
            surface_id: None,
        },
        deadline_at: None,
        body: CommandBody::PlayStation {
            station_id: "calm-jazz".into(),
        },
    }
}

/// Router with the canonical resolved calm-jazz stream available for resolution.
pub(super) fn station_router() -> CommandRouter {
    CommandRouter::default().with_station_catalog(FakeCatalog::with_stations(&[(
        "calm-jazz",
        "Calm Jazz",
        "https://streams.example.com/calm-jazz.mp3",
    )]))
}
/// Applies the active target manifest so offline lookups can distinguish forbidden from offline.
pub(super) async fn store_target_manifest(
    store: &Arc<dyn DeviceControlStore>,
    registry: &ConnectionRegistry,
    owner: Uuid,
    target: Uuid,
) {
    store
        .apply_manifest(
            owner,
            DeviceId(target),
            registry.active_for(owner, target).unwrap().manifest,
        )
        .await
        .unwrap();
}

/// Submits one command with a fresh request identifier.
pub(super) async fn submit_new(
    router: &CommandRouter,
    registry: &ConnectionRegistry,
    store: &Arc<dyn DeviceControlStore>,
    owner: Uuid,
    controller: Uuid,
    controller_connection: Uuid,
    command: DeviceCommand,
) -> Result<(), CommandError> {
    router
        .submit(
            registry,
            Some(store),
            owner,
            controller,
            controller_connection,
            Uuid::new_v4().to_string(),
            command,
        )
        .await
}

/// Registers a controller and a player that advertises exactly the given station sources.
///
/// Returns the controller device, its connection and frames, then the target connection,
/// target frames, and the target device.
#[allow(clippy::type_complexity)]
pub(super) async fn registered_pair(
    registry: &ConnectionRegistry,
    owner: Uuid,
    sources: Vec<String>,
) -> (
    Uuid,
    Uuid,
    mpsc::Receiver<OutboundFrame>,
    Uuid,
    mpsc::Receiver<OutboundFrame>,
    Uuid,
) {
    let controller = Uuid::new_v4();
    let target = Uuid::new_v4();
    let (controller_connection, controller_messages) = register(
        registry,
        owner,
        controller,
        manifest(vec![DeviceRole::Controller], Vec::new()),
        vec![DeviceControlScope::MediaControl],
    );
    let (target_connection, target_messages) = register(
        registry,
        owner,
        target,
        manifest(
            vec![DeviceRole::Player],
            vec![DeviceCapability::Station { sources }],
        ),
        Vec::new(),
    );
    (
        controller,
        controller_connection,
        controller_messages,
        target_connection,
        target_messages,
        target,
    )
}

/// Reads one controller frame and returns its serialized payload for leak assertions.
pub(super) async fn controller_frame(receiver: &mut mpsc::Receiver<OutboundFrame>) -> String {
    let frame = receiver.recv().await.expect("controller frame must arrive");
    serde_json::to_string(&frame.payload).expect("controller payload serializes")
}
