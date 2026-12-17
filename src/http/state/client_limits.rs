//! Per-client admission limits of the search and voice endpoints (E10).
//!
//! One sliding-window bucket per client scope, bounded in total size so
//! spoofed client diversity cannot grow process memory without limit.

use std::time::Instant;

use axum::{http::StatusCode, response::Response};
use serde_json::json;

use super::super::transport::{error_response, retry_after};
use super::{AppState, PublicLimit, PublicLimitState, RATE_WINDOW, RETRY_AFTER_SECONDS};

/// Upper bound of tracked per-client buckets; new scopes beyond the cap share
/// the `client-overflow` bucket so spoofed client diversity stays bounded.
const MAX_CLIENT_SCOPE_BUCKETS: usize = 10_000;
/// Shared bucket key for per-client scopes beyond [`MAX_CLIENT_SCOPE_BUCKETS`].
const CLIENT_OVERFLOW_SCOPE: &str = "client-overflow";

/// Environment variable with the per-client requests per minute of `POST /api/v1/search`.
pub(crate) const SEARCH_CLIENT_LIMIT_ENV: &str = "ROCKSERVER_SEARCH_CLIENT_LIMIT_PER_MINUTE";
/// Environment variable with the per-client upgrades per minute of `/api/v1/voice/stream`.
pub(crate) const VOICE_STREAM_CLIENT_LIMIT_ENV: &str =
    "ROCKSERVER_VOICE_STREAM_CLIENT_LIMIT_PER_MINUTE";
/// Environment variable with the per-client requests per minute of `POST /api/v1/voice/command`.
pub(crate) const VOICE_COMMAND_CLIENT_LIMIT_ENV: &str =
    "ROCKSERVER_VOICE_COMMAND_CLIENT_LIMIT_PER_MINUTE";

/// Runtime-configurable per-client admission limits of the search and voice
/// endpoints (E10).
///
/// One bucket per client scope: the forwarded identity a trusted proxy
/// reported, an authenticated principal (device or account), or the shared
/// fail-closed `direct-peer` scope. Identity forwarded by non-trusted peers is
/// never used, so direct attackers share one strict bucket.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClientRateLimits {
    /// Per-client requests per minute of `POST /api/v1/search`.
    pub search: PublicLimit,
    /// Per-client WebSocket upgrades per minute of `/api/v1/voice/stream`.
    pub voice_stream: PublicLimit,
    /// Per-client requests per minute of `POST /api/v1/voice/command`.
    pub voice_command: PublicLimit,
}

impl ClientRateLimits {
    /// Safe production defaults when the environment carries no overrides.
    ///
    /// Chosen below the process-wide anonymous budgets: one busy client
    /// cannot exhaust the quota of the rest, while normal interactive use
    /// stays far from the caps.
    const fn defaults() -> Self {
        Self {
            search: PublicLimit {
                requests: 30,
                burst: 30,
            },
            voice_stream: PublicLimit {
                requests: 4,
                burst: 4,
            },
            voice_command: PublicLimit {
                requests: 8,
                burst: 8,
            },
        }
    }

    /// Reads bounded overrides; malformed or missing values keep the safe defaults.
    pub(crate) fn from_env() -> Self {
        fn bounded_env(name: &str) -> Option<usize> {
            let raw = std::env::var(name).ok();
            bounded_limit_value(raw.as_deref())
        }
        match (
            bounded_env(SEARCH_CLIENT_LIMIT_ENV),
            bounded_env(VOICE_STREAM_CLIENT_LIMIT_ENV),
            bounded_env(VOICE_COMMAND_CLIENT_LIMIT_ENV),
        ) {
            (None, None, None) => Self::defaults(),
            (search, voice_stream, voice_command) => {
                let limit = |value: Option<usize>, default: usize| PublicLimit {
                    requests: value.unwrap_or(default),
                    burst: value.unwrap_or(default),
                };
                let defaults = Self::defaults();
                Self {
                    search: limit(search, defaults.search.requests),
                    voice_stream: limit(voice_stream, defaults.voice_stream.requests),
                    voice_command: limit(voice_command, defaults.voice_command.requests),
                }
            }
        }
    }
}

/// Parses one optional bounded per-minute override; malformed or out-of-range
/// values become `None` so the caller keeps its safe default.
fn bounded_limit_value(raw: Option<&str>) -> Option<usize> {
    raw?.trim()
        .parse::<usize>()
        .ok()
        .filter(|value| (1..=10_000).contains(value))
}

/// Admits one request into the per-client bucket of `endpoint` under `scope`.
///
/// The window and retry policy match the anonymous limiter; returns `false`
/// when the client exceeded its per-minute cap.
pub(super) fn client_bucket_admitted(
    state: &mut PublicLimitState,
    endpoint: &'static str,
    scope: &str,
    limit: PublicLimit,
    now: Instant,
) -> bool {
    let mut key = format!("{endpoint}:client:{scope}");
    if !state.client_requests.contains_key(&key)
        && state.client_requests.len() >= MAX_CLIENT_SCOPE_BUCKETS
    {
        // Spoofed client diversity stays bounded: unseen scopes beyond the cap
        // share one bucket.
        key = format!("{endpoint}:client:{CLIENT_OVERFLOW_SCOPE}");
    }
    let bucket = state.client_requests.entry(key).or_default();
    bucket.retain(|seen| now.duration_since(*seen) < RATE_WINDOW);
    if bucket.len() >= limit.burst {
        return false;
    }
    bucket.push(now);
    true
}

impl AppState {
    /// Applies the per-client quota of one search or voice endpoint.
    ///
    /// The scope comes from a trusted proxy's forwarded identity, an
    /// authenticated principal, or the fail-closed direct-peer fallback —
    /// never from identity a direct peer forwarded itself. Window and retry
    /// policy match the anonymous limiter.
    pub(in crate::http::endpoints) fn client_request_allowed(
        &self,
        endpoint: &'static str,
        client_scope: &str,
        limit: PublicLimit,
        request_id: &str,
    ) -> Result<(), Box<Response>> {
        let mut state = self
            .public_limits
            .lock()
            .expect("public limiter mutex is not poisoned");
        if !client_bucket_admitted(&mut state, endpoint, client_scope, limit, Instant::now()) {
            tracing::warn!(%request_id, endpoint, limit_scope = "client", requests_per_minute = limit.requests, "client rate limit rejected");
            crate::metrics::Registry::global().record_counter(
                &crate::metrics::RATE_LIMITED_REQUESTS,
                &[("endpoint", endpoint), ("scope", client_scope)],
                1,
            );
            return Err(Box::new(retry_after(
                error_response(
                    StatusCode::TOO_MANY_REQUESTS,
                    "rate_limited",
                    "Request rate limit exceeded.",
                    request_id,
                    json!({"limit_scope":"client"}),
                ),
                RETRY_AFTER_SECONDS,
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "client_limits/tests.rs"]
mod tests;
