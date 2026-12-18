//! Voice stream test harness fixtures and constructors.

use std::{
    sync::{Arc, Mutex, atomic::AtomicUsize},
    time::{Duration, Instant},
};

use rockserver::{
    device_control::{
        DeviceControlScope, DeviceControlStore, DeviceId, DeviceManifest, DeviceRuntimeState,
        DeviceStateSnapshot, PlaybackState, Timestamp,
    },
    device_control_command::CommandRouter,
    device_control_presence::{ConnectionRegistration, ConnectionRegistry, OutboundFrame},
    device_control_state::StateHub,
    http::{
        DEFAULT_VOICE_COMMAND_TIMEOUT, router_with_device_voice_personal_services,
        router_with_device_voice_services,
    },
    personal_data::{InMemoryPersonalDataStore, PersonalDataStore},
    search::{RankedStation, SearchService},
};
use tokio::sync::mpsc;
use uuid::Uuid;

use super::fakes::{FakeInterpreter, FakeRepository, FakeResolver, FakeStt};
use super::fixtures::{radio_manifest, stations};
use super::store::MemoryStore;

/// End-to-end test harness wiring the voice WebSocket app to fake services and
/// an in-memory device-control registry/store.
pub struct Harness {
    /// Axum router serving the voice stream endpoint under test.
    pub app: axum::Router,
    /// Owning account id associated with the fake native session.
    pub owner_id: Uuid,
    /// Registered device id associated with the fake native session.
    pub device_id: Uuid,
    /// Active connection id registered in the presence registry.
    pub connection_id: Uuid,
    /// Presence registry tracking the registered test device connection.
    pub registry: ConnectionRegistry,
    /// Command router that records routed device commands.
    pub router: CommandRouter,
    /// In-memory store capturing reserved and completed device commands.
    pub store: Arc<MemoryStore>,
    /// Receiver of outbound frames sent to the test device connection.
    pub target_messages: Mutex<Option<mpsc::Receiver<OutboundFrame>>>,
    /// Counter of recognition streams dropped by the fake STT service.
    pub session_drops: Arc<AtomicUsize>,
}

impl Harness {
    /// Builds a harness with a single-transcript fake recognizer.
    pub fn new(transcript: &str, stations: Vec<RankedStation>, timeout: Duration) -> Self {
        Self::with_stt(
            FakeStt::new(Some(transcript)),
            transcript,
            stations,
            timeout,
        )
    }

    /// Builds a harness whose repository search sleeps for `search_delay`.
    pub fn new_with_search_delay(
        transcript: &str,
        stations: Vec<RankedStation>,
        timeout: Duration,
        search_delay: Duration,
    ) -> Self {
        Self::build(
            FakeStt::new(Some(transcript)),
            transcript,
            stations,
            timeout,
            search_delay,
            true,
        )
    }

    /// Builds a harness without registering a device connection.
    pub fn new_unregistered(
        transcript: &str,
        stations: Vec<RankedStation>,
        timeout: Duration,
    ) -> Self {
        Self::build(
            FakeStt::new(Some(transcript)),
            transcript,
            stations,
            timeout,
            Duration::ZERO,
            false,
        )
    }

    /// Builds a harness using the supplied deterministic recognizer.
    pub fn with_stt(
        stt: FakeStt,
        transcript: &str,
        stations: Vec<RankedStation>,
        timeout: Duration,
    ) -> Self {
        Self::build(stt, transcript, stations, timeout, Duration::ZERO, true)
    }

    /// Builds a harness that registers a device with the supplied manifest.
    pub fn with_manifest(
        transcript: &str,
        stations: Vec<RankedStation>,
        timeout: Duration,
        manifest: DeviceManifest,
    ) -> Self {
        Self::build_with_manifest(
            FakeStt::new(Some(transcript)),
            transcript,
            stations,
            timeout,
            Duration::ZERO,
            true,
            manifest,
        )
    }

    /// Builds a harness that registers a device with the supplied manifest and scopes.
    pub fn with_manifest_and_scopes(
        transcript: &str,
        stations: Vec<RankedStation>,
        timeout: Duration,
        manifest: DeviceManifest,
        scopes: Vec<DeviceControlScope>,
    ) -> Self {
        Self::build_with_manifest_inner(
            FakeStt::new(Some(transcript)),
            transcript,
            stations,
            timeout,
            Duration::ZERO,
            true,
            manifest,
            scopes,
        )
    }

    /// Harness for account-favourite scenarios: wires the personal-data store and
    /// pre-seeds the device's reported playback state. `playing` is `(status, station_id)`.
    pub fn with_favourites(
        transcript: &str,
        personal: Option<Arc<InMemoryPersonalDataStore>>,
        playing: Option<(&str, &str)>,
    ) -> Self {
        let owner_id = Uuid::new_v4();
        let device_id = Uuid::new_v4();
        let connection_id = Uuid::new_v4();
        let recognizer = FakeStt::new(Some(transcript));
        let resolver = Arc::new(FakeResolver::new("native-token", owner_id, device_id));
        let search = SearchService::new(Arc::new(FakeRepository::new(stations(1))));
        let router = CommandRouter::default().with_station_catalog(Arc::new(search.clone()));
        let registry = ConnectionRegistry::default();
        let store = Arc::new(MemoryStore::default());
        let (replacement, _) = registry.replacement_channel();
        let (outbound, receiver) = registry.outbound_channel();
        registry.register(
            ConnectionRegistration {
                user_id: owner_id,
                device_id,
                connection_id,
                replacement,
                outbound,
                manifest: radio_manifest(),
                scopes: vec![DeviceControlScope::MediaControl],
            },
            Instant::now(),
        );
        let hub = StateHub::default();
        hub.publish_device_state(
            owner_id,
            DeviceId(device_id),
            DeviceStateSnapshot {
                state_revision: 1,
                observed_at: Timestamp::parse("2026-10-25T00:00:00Z").unwrap(),
                received_at: None,
                state: DeviceRuntimeState {
                    playback: playing.map(|(status, station)| PlaybackState {
                        status: status.to_owned(),
                        station_id: Some(station.to_owned()),
                        track_title: None,
                    }),
                    volume: None,
                    display: None,
                },
            },
        );
        let app = router_with_device_voice_personal_services(
            search,
            Arc::new(recognizer.clone()),
            Arc::new(FakeInterpreter::new(transcript)),
            DEFAULT_VOICE_COMMAND_TIMEOUT,
            resolver,
            (
                registry.clone(),
                router.clone(),
                store.clone() as Arc<dyn DeviceControlStore>,
            ),
            personal.map(|store| store as Arc<dyn PersonalDataStore>),
            hub,
        );
        Self {
            app,
            owner_id,
            device_id,
            connection_id,
            registry,
            router,
            store,
            target_messages: Mutex::new(Some(receiver)),
            session_drops: Arc::clone(&recognizer.drops),
        }
    }

    /// Builds a harness with an optional fake search delay and device registration.
    pub fn build(
        stt: FakeStt,
        transcript: &str,
        stations: Vec<RankedStation>,
        timeout: Duration,
        search_delay: Duration,
        register_device: bool,
    ) -> Self {
        Self::build_with_manifest(
            stt,
            transcript,
            stations,
            timeout,
            search_delay,
            register_device,
            radio_manifest(),
        )
    }

    /// Builds a harness with explicit recognizer, repository delay, registration
    /// toggle, and device manifest.
    #[allow(clippy::too_many_arguments)]
    pub fn build_with_manifest(
        stt: FakeStt,
        transcript: &str,
        stations: Vec<RankedStation>,
        timeout: Duration,
        search_delay: Duration,
        register_device: bool,
        manifest: DeviceManifest,
    ) -> Self {
        Self::build_with_manifest_inner(
            stt,
            transcript,
            stations,
            timeout,
            search_delay,
            register_device,
            manifest,
            vec![DeviceControlScope::MediaControl],
        )
    }

    /// Core harness builder; all public constructors delegate here.
    #[allow(clippy::too_many_arguments)]
    fn build_with_manifest_inner(
        stt: FakeStt,
        transcript: &str,
        stations: Vec<RankedStation>,
        timeout: Duration,
        search_delay: Duration,
        register_device: bool,
        manifest: DeviceManifest,
        scopes: Vec<DeviceControlScope>,
    ) -> Self {
        let owner_id = Uuid::new_v4();
        let device_id = Uuid::new_v4();
        let connection_id = Uuid::new_v4();
        let resolver = Arc::new(FakeResolver::new("native-token", owner_id, device_id));
        let mut repository = FakeRepository::new(stations);
        repository.delay = search_delay;
        let search = SearchService::new(Arc::new(repository));
        let router = CommandRouter::default().with_station_catalog(Arc::new(search.clone()));
        let registry = ConnectionRegistry::default();
        let store = Arc::new(MemoryStore::default());
        let target_messages = if register_device {
            let (replacement, _) = registry.replacement_channel();
            let (outbound, receiver) = registry.outbound_channel();
            registry.register(
                ConnectionRegistration {
                    user_id: owner_id,
                    device_id,
                    connection_id,
                    replacement,
                    outbound,
                    manifest,
                    scopes,
                },
                Instant::now(),
            );
            Some(receiver)
        } else {
            None
        };
        let store_trait: Arc<dyn DeviceControlStore> = store.clone();
        let app = router_with_device_voice_services(
            search,
            Arc::new(stt.clone()),
            Arc::new(FakeInterpreter::new(transcript)),
            timeout,
            resolver,
            (registry.clone(), router.clone(), store_trait),
        );
        Self {
            app,
            owner_id,
            device_id,
            connection_id,
            registry,
            router,
            store,
            target_messages: Mutex::new(target_messages),
            session_drops: Arc::clone(&stt.drops),
        }
    }
}
