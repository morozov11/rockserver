//! Fluent builder for configuring and assembling the application [`Router`].

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::Router;

use crate::{
    admin::AdminStore,
    auth::NativeSessionResolver,
    dashboard::DashboardConfig,
    device_control::DeviceControlStore,
    device_control_command::CommandRouter,
    device_control_presence::ConnectionRegistry,
    device_control_state::StateHub,
    ha_bridge::BridgeStore,
    persistence::{
        PostgresAccountStore, PostgresAdminStore, PostgresDeviceControlStore,
        PostgresHaBridgeStore, PostgresPersonalDataStore,
    },
    personal_data::PersonalDataStore,
    providers::stt::SttService,
    providers::yandex_home::YandexHomeClient,
    search::{
        InMemoryStationRepository, SearchService, StationRepository, UnavailableStationRepository,
    },
    station_icons::IconImportCoordinator,
    voice::{CommandInterpreter, DeterministicCommandInterpreter},
};

use super::{
    DEFAULT_VOICE_COMMAND_TIMEOUT, TEST_API_BEARER_TOKEN, local_admin_origin_from_env,
    routes::build_router,
    state::{AppState, ClientRateLimits, ControlTiming, PublicLimitState},
    station_icon_import_from_env, station_resolving_command_router,
};

/// Fluent builder for the RockServer Axum [`Router`].
///
/// Encapsulates application state creation with sensible defaults for offline testing,
/// and allows fine-grained customization of search, auth, control, and storage services.
pub struct RouterBuilder {
    search_service: Option<SearchService>,
    stt_service: Option<Arc<dyn SttService>>,
    voice_command_interpreter: Option<Arc<dyn CommandInterpreter>>,
    voice_command_timeout: Duration,
    api_bearer_token: String,
    account_store: Option<PostgresAccountStore>,
    admin_store: Option<Arc<dyn AdminStore>>,
    trusted_proxy_token: Option<String>,
    local_admin_origin: Option<String>,
    public_limits: Option<Arc<Mutex<PublicLimitState>>>,
    control_registry: ConnectionRegistry,
    control_commands: Option<CommandRouter>,
    control_state_hub: StateHub,
    control_store: Option<Arc<dyn DeviceControlStore>>,
    control_session_resolver: Option<Arc<dyn NativeSessionResolver>>,
    personal_store: Option<Arc<dyn PersonalDataStore>>,
    icon_import: Option<Arc<IconImportCoordinator>>,
    yandex_home: Option<Arc<YandexHomeClient>>,
    ha_bridge: Option<Arc<dyn BridgeStore>>,
    dashboard_config: Option<DashboardConfig>,
    language_intersection: Option<Arc<crate::languages::LanguageIntersectionService>>,
    control_timing: ControlTiming,
    relay: super::relay::RelayState,
    client_limits: Option<ClientRateLimits>,
    browser_session_resolver: Option<Arc<dyn crate::auth::BrowserSessionResolver>>,
    listening_store: Option<Arc<dyn crate::listening::ListeningStore>>,
    listening_queue_capacity: usize,
    spawn_listening_maintenance: bool,
    recording_store: Option<Arc<dyn crate::recording::RecordingStore>>,
    recording_bridge: Option<super::RecordingBridgeHub>,
    recording_settings_poll_interval: Option<Duration>,
}

impl Default for RouterBuilder {
    fn default() -> Self {
        Self {
            search_service: None,
            stt_service: None,
            voice_command_interpreter: None,
            voice_command_timeout: DEFAULT_VOICE_COMMAND_TIMEOUT,
            api_bearer_token: TEST_API_BEARER_TOKEN.to_owned(),
            account_store: None,
            admin_store: None,
            trusted_proxy_token: None,
            local_admin_origin: local_admin_origin_from_env(),
            public_limits: None,
            control_registry: ConnectionRegistry::default(),
            control_commands: None,
            control_state_hub: StateHub::default(),
            control_store: None,
            control_session_resolver: None,
            personal_store: None,
            icon_import: None,
            yandex_home: None,
            ha_bridge: None,
            dashboard_config: None,
            language_intersection: None,
            control_timing: ControlTiming::default(),
            relay: super::relay::RelayState::default(),
            client_limits: None,
            browser_session_resolver: None,
            listening_store: None,
            listening_queue_capacity: crate::listening::DEFAULT_EVENT_QUEUE_CAPACITY,
            spawn_listening_maintenance: false,
            recording_store: None,
            recording_bridge: None,
            recording_settings_poll_interval: None,
        }
    }
}

impl RouterBuilder {
    /// Creates a new router builder with offline test defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the station repository backend, constructing a default [`SearchService`].
    pub fn with_repository(mut self, repository: Arc<dyn StationRepository + Send + Sync>) -> Self {
        self.search_service = Some(SearchService::new(repository));
        self
    }

    /// Sets the search orchestration service.
    pub fn with_search_service(mut self, search_service: SearchService) -> Self {
        self.search_service = Some(search_service);
        self
    }

    /// Sets the neural STT service used by all voice WebSocket sessions.
    ///
    /// `None` (the default) leaves audio recognition disabled: the public voice
    /// endpoints answer with a clear error while transcript and text search work.
    pub fn with_stt_service(mut self, stt_service: Option<Arc<dyn SttService>>) -> Self {
        self.stt_service = stt_service;
        self
    }

    /// Sets the typed voice-command interpreter.
    pub fn with_voice_command_interpreter(
        mut self,
        interpreter: Arc<dyn CommandInterpreter>,
    ) -> Self {
        self.voice_command_interpreter = Some(interpreter);
        self
    }

    /// Sets the voice command service timeout covering query interpretation and search.
    pub fn with_voice_command_timeout(mut self, timeout: Duration) -> Self {
        self.voice_command_timeout = timeout;
        self
    }

    /// Sets the Bearer credential required by application APIs.
    pub fn with_api_bearer_token(mut self, token: impl Into<String>) -> Self {
        self.api_bearer_token = token.into();
        self
    }

    /// Sets the PostgreSQL account store without auto-deriving ancillary stores.
    pub fn with_account_store(mut self, account_store: PostgresAccountStore) -> Self {
        self.account_store = Some(account_store);
        self
    }

    /// Configures the production PostgreSQL account store and derives the corresponding
    /// control session resolver, device control store, personal data store, and icon importer.
    pub fn with_postgres_account_stores(mut self, account_store: PostgresAccountStore) -> Self {
        let pool = account_store.pool();
        self.control_session_resolver = Some(Arc::new(account_store.clone()));
        self.control_store = Some(Arc::new(PostgresDeviceControlStore::from_pool(
            pool.clone(),
        )));
        self.personal_store = Some(Arc::new(PostgresPersonalDataStore::from_pool(pool.clone())));
        self.icon_import = station_icon_import_from_env(pool);
        self.ha_bridge = Some(Arc::new(PostgresHaBridgeStore::from_pool(
            account_store.pool(),
        )));
        self.listening_store = Some(Arc::new(
            crate::persistence::PostgresListeningStore::from_pool(account_store.pool()),
        ));
        self.recording_store = Some(Arc::new(
            crate::persistence::PostgresRecordingStore::from_pool(account_store.pool()),
        ));
        self.spawn_listening_maintenance = true;
        self.browser_session_resolver = Some(Arc::new(account_store.clone()));
        self.account_store = Some(account_store);
        self
    }

    /// Sets the browser-session resolver used by relay authentication.
    ///
    /// Production derives this from the account store; deterministic integration tests may
    /// inject a fake while trusted-proxy and cookie-hash checks remain in the relay layer.
    pub fn with_browser_session_resolver(
        mut self,
        resolver: Arc<dyn crate::auth::BrowserSessionResolver>,
    ) -> Self {
        self.browser_session_resolver = Some(resolver);
        self
    }

    /// Sets the listening-history store recorded by authenticated relay streams.
    ///
    /// Isolated tests inject [`crate::listening::InMemoryListeningStore`] or a failing fake;
    /// production derives PostgreSQL persistence from the account store pool.
    pub fn with_listening_store(
        mut self,
        store: Arc<dyn crate::listening::ListeningStore>,
    ) -> Self {
        self.listening_store = Some(store);
        self
    }

    /// Sets the track-recording setting and finalized metadata store.
    ///
    /// Isolated tests inject [`crate::recording::InMemoryRecordingStore`] or a failing fake;
    /// production derives PostgreSQL persistence from the account store pool.
    pub fn with_recording_store(
        mut self,
        store: Arc<dyn crate::recording::RecordingStore>,
    ) -> Self {
        self.recording_store = Some(store);
        self
    }

    /// Sets the process-local v2 bridge registry, primarily for deterministic tests.
    ///
    /// Production uses the default hub created with the router.
    pub fn with_recording_bridge(mut self, hub: super::RecordingBridgeHub) -> Self {
        self.recording_bridge = Some(hub);
        self
    }

    /// Overrides the bounded `record_tracks` settings poll interval for relay recording taps.
    ///
    /// Production uses a two-second interval; deterministic tests use short intervals to
    /// exercise mid-session enable/disable without per-chunk store reads.
    pub fn with_recording_settings_poll_interval(mut self, interval: Duration) -> Self {
        self.recording_settings_poll_interval = Some(interval);
        self
    }

    /// Overrides the relay ICY title staleness window, primarily for deterministic tests.
    ///
    /// Production uses the fixed 120-second listening/recording staleness window.
    pub fn with_relay_title_stale(mut self, stale_after: Duration) -> Self {
        self.relay.title_stale = stale_after;
        self
    }

    /// Overrides the bounded listening-history event queue capacity, primarily for tests.
    pub fn with_listening_queue_capacity(mut self, capacity: usize) -> Self {
        self.listening_queue_capacity = capacity.max(1);
        self
    }

    /// Overrides the relayed stream connection lifetime, primarily for deterministic tests.
    pub fn with_relay_stream_lifetime(mut self, lifetime: Duration) -> Self {
        self.relay.stream_lifetime = lifetime;
        self
    }

    /// Allows validated loopback upstreams for local relay integration tests only.
    ///
    /// Production builders leave this disabled; destination SSRF checks remain active.
    pub fn with_relay_loopback(mut self, allow_loopback: bool) -> Self {
        self.relay.allow_loopback = allow_loopback;
        self
    }

    /// Sets the administrator-authentication store trait object.
    pub fn with_admin_store(mut self, admin_store: Arc<dyn AdminStore>) -> Self {
        self.admin_store = Some(admin_store);
        self
    }

    /// Sets the persistent PostgreSQL administrator-authentication store.
    pub fn with_postgres_admin_store(mut self, admin_store: PostgresAdminStore) -> Self {
        self.admin_store = Some(Arc::new(admin_store));
        self
    }

    /// Sets the authenticated proxy token injected by Caddy for browser requests.
    pub fn with_trusted_proxy_token(mut self, token: impl Into<String>) -> Self {
        self.trusted_proxy_token = Some(token.into());
        self
    }

    /// Overrides the loopback origin accepted by administrator routes.
    pub fn with_local_admin_origin(mut self, origin: Option<String>) -> Self {
        self.local_admin_origin = origin;
        self
    }

    /// Overrides the per-client rate limits of the search and voice endpoints.
    pub fn with_client_rate_limits(mut self, limits: ClientRateLimits) -> Self {
        self.client_limits = Some(limits);
        self
    }

    /// Sets the connection registry for device control sockets.
    pub fn with_control_registry(mut self, registry: ConnectionRegistry) -> Self {
        self.control_registry = registry;
        self
    }

    /// Sets the command router for device control.
    pub fn with_control_commands(mut self, commands: CommandRouter) -> Self {
        self.control_commands = Some(commands);
        self
    }

    /// Sets the ephemeral device-control state hub.
    pub fn with_control_state_hub(mut self, hub: StateHub) -> Self {
        self.control_state_hub = hub;
        self
    }

    /// Sets the durable device-control store.
    pub fn with_control_store(mut self, store: Arc<dyn DeviceControlStore>) -> Self {
        self.control_store = Some(store);
        self
    }

    /// Sets the native-session resolver used by device-facing endpoints.
    pub fn with_control_session_resolver(
        mut self,
        resolver: Arc<dyn NativeSessionResolver>,
    ) -> Self {
        self.control_session_resolver = Some(resolver);
        self
    }

    /// Sets the account-owned personal-data store.
    pub fn with_personal_store(mut self, store: Arc<dyn PersonalDataStore>) -> Self {
        self.personal_store = Some(store);
        self
    }

    /// Sets the station icon import coordinator.
    pub fn with_icon_import(mut self, coordinator: Option<Arc<IconImportCoordinator>>) -> Self {
        self.icon_import = coordinator;
        self
    }

    /// Sets the optional read-only Yandex Smart Home client.
    pub fn with_yandex_home(mut self, client: Option<YandexHomeClient>) -> Self {
        self.yandex_home = client.map(Arc::new);
        self
    }

    /// Sets the account-owned HA bridge store, primarily for deterministic tests.
    pub fn with_ha_bridge(mut self, store: Arc<dyn BridgeStore>) -> Self {
        self.ha_bridge = Some(store);
        self
    }

    /// Overrides the server-configurable dashboard PC card mapping.
    pub fn with_dashboard_config(mut self, config: DashboardConfig) -> Self {
        self.dashboard_config = Some(config);
        self
    }

    /// Sets the language intersection coordinator, primarily for deterministic tests.
    pub fn with_language_intersection(
        mut self,
        service: Arc<crate::languages::LanguageIntersectionService>,
    ) -> Self {
        self.language_intersection = Some(service);
        self
    }

    /// Sets server-owned timing policies for device-control connections.
    #[cfg(test)]
    pub(crate) fn with_control_timing(mut self, timing: ControlTiming) -> Self {
        self.control_timing = timing;
        self
    }

    /// Resolves all configured and default dependencies into [`AppState`].
    ///
    /// Also used by in-crate tests that need a state with explicit control-plane
    /// wiring (for example pre-registered voice devices with granted scopes).
    pub(crate) fn build_state(self) -> AppState {
        let search_service = self.search_service.unwrap_or_else(|| {
            match InMemoryStationRepository::with_builtin_catalog() {
                Ok(repository) => SearchService::new(Arc::new(repository)),
                Err(error) => SearchService::new(Arc::new(
                    UnavailableStationRepository::from_preflight_error(error),
                )),
            }
        });
        let control_commands = self
            .control_commands
            .unwrap_or_else(|| station_resolving_command_router(&search_service));
        let voice_command_interpreter = self
            .voice_command_interpreter
            .unwrap_or_else(|| Arc::new(DeterministicCommandInterpreter));
        let public_limits = self
            .public_limits
            .unwrap_or_else(|| Arc::new(Mutex::new(PublicLimitState::default())));
        let language_intersection = self.language_intersection.unwrap_or_else(|| {
            let registry = crate::languages::bundled_registry_arc();
            Arc::new(
                crate::languages::LanguageIntersectionService::with_unconnected_sources(registry),
            )
        });

        let metrics = crate::metrics::Registry::global();
        let listening_store = self.listening_store.clone();
        let listening = match self.listening_store {
            Some(store) => {
                if self.spawn_listening_maintenance {
                    crate::listening::spawn_maintenance(Arc::clone(&store));
                }
                crate::listening::ListeningRecorder::spawn(
                    store,
                    self.listening_queue_capacity,
                    Arc::clone(&metrics),
                )
            }
            None => crate::listening::ListeningRecorder::noop(Arc::clone(&metrics)),
        };
        let recording_bridge = self.recording_bridge.unwrap_or_default();
        let recording_tap = super::recording_tap::RecordingService::new(
            self.ha_bridge.clone(),
            self.recording_store.clone(),
            recording_bridge.clone(),
            metrics,
            self.recording_settings_poll_interval
                .unwrap_or(super::recording_tap::DEFAULT_SETTINGS_POLL_INTERVAL),
        );

        AppState {
            search_service,
            stt_service: self.stt_service,
            voice_command_interpreter,
            voice_command_timeout: self.voice_command_timeout,
            api_bearer_token: self.api_bearer_token,
            account_store: self.account_store,
            admin_store: self.admin_store,
            trusted_proxy_token: self.trusted_proxy_token,
            local_admin_origin: self.local_admin_origin,
            public_limits,
            client_limits: self
                .client_limits
                .unwrap_or_else(ClientRateLimits::from_env),
            control_registry: self.control_registry,
            control_commands,
            control_state_hub: self.control_state_hub,
            control_store: self.control_store,
            control_session_resolver: self.control_session_resolver,
            personal_store: self.personal_store,
            icon_import: self.icon_import,
            yandex_home: self.yandex_home,
            ha_bridge: self.ha_bridge,
            dashboard_config: self
                .dashboard_config
                .unwrap_or_else(DashboardConfig::from_env),
            dashboard_revisions: crate::dashboard::DashboardRevisions::default(),
            language_intersection,
            control_timing: self.control_timing,
            relay: self.relay,
            listening,
            listening_store,
            recording_store: self.recording_store,
            recording_bridge,
            recording_tap,
            browser_session_resolver: self.browser_session_resolver,
        }
    }

    /// Assembles the complete Axum [`Router`] from the configured dependencies.
    pub fn build(self) -> Router {
        build_router(self.build_state())
    }
}
