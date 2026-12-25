//! Shared HTTP state and process-local admission controls.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{
    http::{HeaderMap, StatusCode, header},
    response::Response,
};
use serde_json::json;

use crate::{
    admin::AdminStore, auth::NativeSessionResolver, dashboard::DashboardConfig,
    device_control::DeviceControlStore, device_control_command::CommandRouter,
    device_control_presence::ConnectionRegistry, device_control_state::StateHub,
    ha_bridge::BridgeStore, persistence::PostgresAccountStore, personal_data::PersonalDataStore,
    providers::stt::SttService, providers::yandex_home::YandexHomeClient, search::SearchService,
    station_icons::IconImportCoordinator, voice::CommandInterpreter,
};

use super::{
    transport::{constant_time_eq, error_response, retry_after},
    voice::VoiceSlot,
};

const GLOBAL_VOICE_SESSIONS: usize = 100;
const RATE_WINDOW: Duration = Duration::from_secs(60);
const RETRY_AFTER_SECONDS: u64 = 60;
const VOICE_CAPACITY_RETRY_AFTER_SECONDS: u64 = 30;

#[derive(Clone, Copy)]
/// Server-owned timing policy for a device-control socket.
pub(crate) struct ControlTiming {
    pub(crate) registration_deadline: Duration,
    pub(crate) offline_ttl: Duration,
    /// Periodic dashboard resync interval for subscribed control sockets.
    pub(crate) dashboard_resync: Duration,
    /// Upper bound for one background dashboard snapshot assembly.
    pub(crate) dashboard_sync_timeout: Duration,
}

impl Default for ControlTiming {
    fn default() -> Self {
        Self {
            registration_deadline: Duration::from_secs(10),
            offline_ttl: Duration::from_secs(60),
            dashboard_resync: Duration::from_secs(60),
            dashboard_sync_timeout: Duration::from_secs(10),
        }
    }
}

/// Per-endpoint request and burst limits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PublicLimit {
    /// Requests admitted per minute (refill rate of the anonymous voice buckets).
    pub requests: usize,
    /// Maximum requests admitted inside one minute window.
    pub burst: usize,
}

#[derive(Clone)]
pub(crate) struct AppState {
    pub(crate) search_service: SearchService,
    /// Neural STT service (`stt.v1`); `None` disables audio recognition with a clear
    /// public error while transcript and text search keep working.
    pub(crate) stt_service: Option<Arc<dyn SttService>>,
    pub(crate) voice_command_interpreter: Arc<dyn CommandInterpreter>,
    pub(crate) voice_command_timeout: Duration,
    pub(crate) api_bearer_token: String,
    pub(crate) account_store: Option<PostgresAccountStore>,
    pub(crate) admin_store: Option<Arc<dyn AdminStore>>,
    pub(crate) trusted_proxy_token: Option<String>,
    pub(crate) local_admin_origin: Option<String>,
    pub(crate) public_limits: Arc<Mutex<PublicLimitState>>,
    /// Runtime-configurable per-client limits of the search and voice endpoints.
    pub(crate) client_limits: ClientRateLimits,
    pub(crate) control_registry: ConnectionRegistry,
    /// Shared bounded command lifecycle router for live control sessions.
    pub(crate) control_commands: CommandRouter,
    /// Ephemeral owner-scoped latest state and bounded internal fan-out.
    pub(crate) control_state_hub: StateHub,
    /// Durable account-owned state projections, configured only for production routers.
    pub(crate) control_store: Option<Arc<dyn DeviceControlStore>>,
    /// Resolver used only by the native device-control ingress before WebSocket upgrade.
    pub(crate) control_session_resolver: Option<Arc<dyn NativeSessionResolver>>,
    /// Durable account-owned personal-data store backing `POST /api/v1/sync`.
    pub(crate) personal_store: Option<Arc<dyn PersonalDataStore>>,
    /// Durable administrator-started station-icon importer when its storage root is configured.
    pub(crate) icon_import: Option<Arc<IconImportCoordinator>>,
    /// Optional read-only Yandex Smart Home client configured for browser accounts.
    pub(crate) yandex_home: Option<Arc<YandexHomeClient>>,
    /// Owner-bound Home Assistant integration ingress and weather read store.
    pub(crate) ha_bridge: Option<Arc<dyn BridgeStore>>,
    /// Server-configurable bounded PC card mapping for dashboard snapshots.
    pub(crate) dashboard_config: DashboardConfig,
    /// Shared owner-scoped monotonic revision tracker for device dashboard delivery.
    pub(crate) dashboard_revisions: crate::dashboard::DashboardRevisions,
    /// Dynamic language intersection coordinator across local and remote neural services.
    pub(crate) language_intersection: Arc<crate::languages::LanguageIntersectionService>,
    pub(crate) control_timing: ControlTiming,
    pub(crate) relay: super::relay::RelayState,
    /// Bounded listening-history recorder wired into authenticated relay streams.
    pub(crate) listening: crate::listening::ListeningRecorder,
    /// Optional listening-history read store for owner-scoped browser reads.
    pub(crate) listening_store: Option<Arc<dyn crate::listening::ListeningStore>>,
    /// Optional track-recording setting and finalized metadata store.
    pub(crate) recording_store: Option<Arc<dyn crate::recording::RecordingStore>>,
    /// Process-local registry of active v2 HA bridges and recording transport.
    pub(crate) recording_bridge: super::RecordingBridgeHub,
    /// Per-session relay recording tap and track-recording orchestration service.
    pub(crate) recording_tap: super::recording_tap::RecordingService,
    /// Optional browser-session lookup override for deterministic relay tests; production
    /// derives it from the account store.
    pub(crate) browser_session_resolver: Option<Arc<dyn crate::auth::BrowserSessionResolver>>,
}

#[derive(Default)]
/// Process-local buckets used by anonymous and per-device HTTP admission control.
pub(crate) struct PublicLimitState {
    pub(crate) requests: HashMap<&'static str, Vec<std::time::Instant>>,
    voice_requests: HashMap<&'static str, VoiceRateBucket>,
    /// Per-device buckets for authenticated device-facing endpoints, keyed `endpoint:device_id`.
    pub(crate) device_requests: HashMap<String, Vec<std::time::Instant>>,
    /// Per-client buckets of the search and voice endpoints, keyed
    /// `endpoint:client:{scope}` (E10).
    pub(crate) client_requests: HashMap<String, Vec<std::time::Instant>>,
    pub(crate) active_voice: usize,
}

/// A process-wide voice token bucket: `burst` is capacity and `requests` is the refill rate per minute.
struct VoiceRateBucket {
    tokens: f64,
    updated_at: Instant,
}

impl VoiceRateBucket {
    fn consume(&mut self, limit: PublicLimit, now: Instant) -> Result<(), u64> {
        let tokens_per_second = limit.requests as f64 / RATE_WINDOW.as_secs_f64();
        self.tokens = (self.tokens
            + now.duration_since(self.updated_at).as_secs_f64() * tokens_per_second)
            .min(limit.burst as f64);
        self.updated_at = now;
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            Ok(())
        } else {
            Err(((1.0 - self.tokens) / tokens_per_second).ceil() as u64)
        }
    }
}

impl AppState {
    /// Applies a process-wide anonymous voice quota with burst capacity and gradual refill.
    pub(super) fn public_voice_request_allowed(
        &self,
        endpoint: &'static str,
        limit: PublicLimit,
        request_id: &str,
    ) -> Result<(), Box<Response>> {
        let mut state = self
            .public_limits
            .lock()
            .expect("public limiter mutex is not poisoned");
        let now = Instant::now();
        let bucket = state
            .voice_requests
            .entry(endpoint)
            .or_insert(VoiceRateBucket {
                tokens: limit.burst as f64,
                updated_at: now,
            });
        if let Err(wait_seconds) = bucket.consume(limit, now) {
            tracing::warn!(%request_id, endpoint, limit_scope = "direct_peer", requests_per_minute = limit.requests, "public voice rate limit rejected");
            return Err(Box::new(retry_after(
                error_response(
                    StatusCode::TOO_MANY_REQUESTS,
                    "rate_limited",
                    "Request rate limit exceeded.",
                    request_id,
                    json!({"limit_scope":"direct_peer"}),
                ),
                wait_seconds.max(1),
            )));
        }
        Ok(())
    }

    /// Applies the fail-closed direct-peer anonymous quota.
    pub(super) fn public_request_allowed(
        &self,
        endpoint: &'static str,
        limit: PublicLimit,
        request_id: &str,
    ) -> Result<(), Box<Response>> {
        let mut state = self
            .public_limits
            .lock()
            .expect("public limiter mutex is not poisoned");
        let now = std::time::Instant::now();
        let bucket = state.requests.entry(endpoint).or_default();
        bucket.retain(|seen| now.duration_since(*seen) < RATE_WINDOW);
        if bucket.len() >= limit.burst {
            tracing::warn!(%request_id, endpoint, limit_scope = "direct_peer", requests_per_minute = limit.requests, "public rate limit rejected");
            return Err(Box::new(retry_after(
                error_response(
                    StatusCode::TOO_MANY_REQUESTS,
                    "rate_limited",
                    "Request rate limit exceeded.",
                    request_id,
                    json!({"limit_scope":"direct_peer"}),
                ),
                RETRY_AFTER_SECONDS,
            )));
        }
        bucket.push(now);
        Ok(())
    }

    /// Applies the per-device quota for authenticated device-facing endpoints.
    ///
    /// Buckets are scoped to one authenticated device so a single chatty device cannot exhaust
    /// the quota of the rest of the fleet; requests rejected before authentication never enter
    /// a device bucket. Window and retry policy match the anonymous limiter.
    pub(super) fn device_request_allowed(
        &self,
        endpoint: &'static str,
        device_id: uuid::Uuid,
        limit: PublicLimit,
        request_id: &str,
    ) -> Result<(), Box<Response>> {
        let mut state = self
            .public_limits
            .lock()
            .expect("public limiter mutex is not poisoned");
        let now = std::time::Instant::now();
        let bucket = state
            .device_requests
            .entry(format!("{endpoint}:{device_id}"))
            .or_default();
        bucket.retain(|seen| now.duration_since(*seen) < RATE_WINDOW);
        if bucket.len() >= limit.burst {
            tracing::warn!(%request_id, endpoint, limit_scope = "device", requests_per_minute = limit.requests, "device rate limit rejected");
            return Err(Box::new(retry_after(
                error_response(
                    StatusCode::TOO_MANY_REQUESTS,
                    "rate_limited",
                    "Request rate limit exceeded.",
                    request_id,
                    json!({"limit_scope":"device"}),
                ),
                RETRY_AFTER_SECONDS,
            )));
        }
        bucket.push(now);
        Ok(())
    }

    /// Reserves a global public voice slot before a WebSocket upgrade.
    pub(super) fn reserve_voice_slot(&self, request_id: &str) -> Result<VoiceSlot, Box<Response>> {
        let mut state = self
            .public_limits
            .lock()
            .expect("public limiter mutex is not poisoned");
        if state.active_voice >= GLOBAL_VOICE_SESSIONS {
            return Err(Box::new(retry_after(
                error_response(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "voice_capacity_exhausted",
                    "Voice service is temporarily at capacity.",
                    request_id,
                    json!({}),
                ),
                VOICE_CAPACITY_RETRY_AFTER_SECONDS,
            )));
        }
        state.active_voice += 1;
        Ok(VoiceSlot {
            limiter: Arc::clone(&self.public_limits),
        })
    }

    /// Verifies the configured opaque application credential without logging the supplied value.
    pub(super) fn is_authorized(&self, headers: &HeaderMap) -> bool {
        let Some(value) = headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
        else {
            return false;
        };
        let Some(token) = value.strip_prefix("Bearer ") else {
            return false;
        };
        constant_time_eq(token.as_bytes(), self.api_bearer_token.as_bytes())
    }
}

#[path = "state/client_limits.rs"]
mod client_limits;
pub use client_limits::ClientRateLimits;

#[cfg(test)]
#[path = "state/tests.rs"]
mod tests;
