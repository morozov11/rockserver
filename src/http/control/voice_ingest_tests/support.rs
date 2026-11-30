//! Shared fixture of the ingest tests: an in-memory control store, a fixed native
//! session resolver, the served app, and the slow repository used by timing tests.

use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Duration,
};

use async_trait::async_trait;
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use uuid::Uuid;

use crate::{
    auth::{ActiveSession, NativeSessionLookupError, NativeSessionResolver, SecretHash},
    device_control::{
        CommandId, CommandReservation, CommandResult, DeviceControlStore, DeviceId, DeviceManifest,
        StoreError, StoreOutcome,
    },
    device_control_presence::ConnectionRegistry,
    device_control_state::StateHub,
    http::endpoints::{RouterBuilder, control::TRANSPORT_TEST_GATE},
    search::{
        Embedding, InMemoryStationRepository, RankedStation, RepositoryError, SearchConstraints,
        SearchQuery, SearchService, Station, StationHealth, StationRepository,
    },
};

type StoredCommand = (Uuid, DeviceId, CommandReservation, Option<CommandResult>);

/// Holds the process-wide transport gate for one socket-level test.
///
/// The control shutdown signal is process-wide, so control transport tests run
/// one at a time; a concurrent shutdown test would otherwise close this socket.
pub(super) async fn transport_gate() -> tokio::sync::MutexGuard<'static, ()> {
    TRANSPORT_TEST_GATE
        .get_or_init(|| tokio::sync::Mutex::new(()))
        .lock()
        .await
}

/// Minimal in-memory command-lifecycle store so ingest outcomes are observable.
#[derive(Default)]
pub(super) struct IngestMemoryStore {
    pub(super) commands: Mutex<HashMap<CommandId, StoredCommand>>,
}

#[async_trait]
impl DeviceControlStore for IngestMemoryStore {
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

    async fn list_entities(
        &self,
        _: Uuid,
        _: DeviceId,
    ) -> Result<Vec<crate::device_control::Entity>, StoreError> {
        Ok(Vec::new())
    }

    async fn list_surfaces(
        &self,
        _: Uuid,
        _: DeviceId,
    ) -> Result<Vec<crate::device_control::Surface>, StoreError> {
        Ok(Vec::new())
    }

    async fn list_capabilities(
        &self,
        _: Uuid,
        _: DeviceId,
    ) -> Result<Vec<crate::device_control::DeviceCapability>, StoreError> {
        Ok(Vec::new())
    }

    async fn store_device_state(
        &self,
        _: Uuid,
        _: DeviceId,
        _: crate::device_control::DeviceStateSnapshot,
    ) -> Result<StoreOutcome, StoreError> {
        Ok(StoreOutcome::Accepted)
    }

    async fn load_device_state(
        &self,
        _: Uuid,
        _: DeviceId,
    ) -> Result<Option<crate::device_control::DeviceStateSnapshot>, StoreError> {
        Ok(None)
    }

    async fn store_entity_state(
        &self,
        _: Uuid,
        _: DeviceId,
        _: crate::device_control::EntityState,
    ) -> Result<StoreOutcome, StoreError> {
        Ok(StoreOutcome::Accepted)
    }

    async fn load_entity_state(
        &self,
        _: Uuid,
        _: DeviceId,
        _: &str,
    ) -> Result<Option<crate::device_control::EntityState>, StoreError> {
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
    ) -> Result<Option<crate::device_control::CommandLifecycle>, StoreError> {
        Ok(self
            .commands
            .lock()
            .unwrap()
            .get(&command_id)
            .filter(|(owner, target, _, _)| *owner == user_id && *target == device_id)
            .map(
                |(_, _, request, result)| crate::device_control::CommandLifecycle {
                    command: request.command.clone(),
                    result: result.clone(),
                },
            ))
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

/// Resolver accepting exactly one fixed native token.
pub(super) struct FixedResolver {
    hash: Vec<u8>,
    session: ActiveSession,
}

#[async_trait]
impl NativeSessionResolver for FixedResolver {
    async fn resolve_active_native_session(
        &self,
        hash: &SecretHash,
    ) -> Result<Option<ActiveSession>, NativeSessionLookupError> {
        Ok((self.hash == hash.as_bytes()).then_some(self.session))
    }
}

/// Serves the ingest-enabled app; `search_delay` makes every station search slow.
pub(super) async fn start_app(
    search_delay: Option<Duration>,
) -> (
    SocketAddr,
    tokio::task::JoinHandle<()>,
    Arc<IngestMemoryStore>,
) {
    let principal = ActiveSession {
        session_id: Uuid::new_v4(),
        user_id: Uuid::new_v4(),
        device_id: Uuid::new_v4(),
    };
    let store = Arc::new(IngestMemoryStore::default());
    let repository: Arc<dyn StationRepository + Send + Sync> = match search_delay {
        Some(delay) => Arc::new(SlowRepository { delay }),
        None => Arc::new(InMemoryStationRepository::with_builtin_catalog().unwrap()),
    };
    let search = SearchService::new(repository);
    let resolver: Arc<dyn NativeSessionResolver> = Arc::new(FixedResolver {
        hash: Sha256::digest(b"native-token").to_vec(),
        session: principal,
    });
    let app: axum::Router = RouterBuilder::default()
        .with_search_service(search)
        .with_api_bearer_token("unrelated")
        .with_control_registry(ConnectionRegistry::default())
        .with_control_state_hub(StateHub::default())
        .with_control_session_resolver(resolver)
        .with_control_store(Arc::clone(&store) as Arc<dyn DeviceControlStore>)
        .build();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (address, task, store)
}

/// Repository answering one station after a fixed delay, for budget and ordering tests.
pub(super) struct SlowRepository {
    delay: Duration,
}

#[async_trait]
impl StationRepository for SlowRepository {
    async fn search(
        &self,
        _query: &SearchQuery,
        _constraints: &SearchConstraints,
        _embedding: Option<&Embedding>,
    ) -> Result<Vec<RankedStation>, RepositoryError> {
        tokio::time::sleep(self.delay).await;
        Ok(vec![RankedStation {
            station: Station {
                id: "station-1".to_owned(),
                name: "Rock One".to_owned(),
                stream_url: "https://example.com/rock.mp3".to_owned(),
                homepage_url: None,
                favicon_url: None,
                tags: vec!["rock".to_owned()],
                language: None,
                country_code: None,
                codec: None,
                bitrate_kbps: None,
                health: StationHealth::Healthy,
            },
            score: 1.0,
            reason: "Matched requested tags.".to_owned(),
            total_matches: Some(1),
        }])
    }

    async fn check_readiness(&self) -> Result<(), RepositoryError> {
        Ok(())
    }
}
