//! Environment configuration of the STT-service gRPC client.

use std::time::Duration;

use super::error::SttClientError;

/// Environment variable holding the STT service `host:port` address.
/// When it is absent, voice recognition is unavailable and returns a safe error (not process crash).
pub const STT_ADDR_ENV: &str = "ROCKSERVER_STT_ADDR";
/// Environment variable holding the shared bearer token for the service.
pub const STT_TOKEN_ENV: &str = "ROCKSERVER_STT_TOKEN";
/// Optional whole-session budget override in milliseconds (default 70 s = 60 s audio + 10 s recognition).
pub const STT_SESSION_TIMEOUT_MS_ENV: &str = "ROCKSERVER_STT_SESSION_TIMEOUT_MS";
/// Optional info/languages budget override in milliseconds (default 5 s).
pub const STT_INFO_TIMEOUT_MS_ENV: &str = "ROCKSERVER_STT_INFO_TIMEOUT_MS";

/// Contract default whole-session deadline (70 seconds = 60s audio + 10s recognition).
const DEFAULT_SESSION_TIMEOUT: Duration = Duration::from_secs(70);
/// Contract default deadline for one `Languages` or health call (5 seconds).
const DEFAULT_INFO_TIMEOUT: Duration = Duration::from_secs(5);

/// Validated connection settings for the neural STT service.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SttConfig {
    address: String,
    token: String,
    session_timeout: Duration,
    info_timeout: Duration,
}

impl SttConfig {
    /// Assembles configuration from explicit values (tests, tools).
    pub fn new(
        address: impl Into<String>,
        token: impl Into<String>,
        session_timeout: Duration,
        info_timeout: Duration,
    ) -> Self {
        Self {
            address: address.into(),
            token: token.into(),
            session_timeout,
            info_timeout,
        }
    }

    /// Reads configuration from environment variables; `Ok(None)` means voice is disabled.
    ///
    /// A present address with a missing token is a startup error.
    pub fn from_env() -> Result<Option<Self>, SttClientError> {
        let Some(address) = non_empty_env(STT_ADDR_ENV)? else {
            return Ok(None);
        };
        let Some(token) = non_empty_env(STT_TOKEN_ENV)? else {
            return Err(SttClientError::safe(format!(
                "{STT_TOKEN_ENV} is required when {STT_ADDR_ENV} is set"
            )));
        };
        Ok(Some(Self {
            address,
            token,
            session_timeout: duration_env(STT_SESSION_TIMEOUT_MS_ENV, DEFAULT_SESSION_TIMEOUT)?,
            info_timeout: duration_env(STT_INFO_TIMEOUT_MS_ENV, DEFAULT_INFO_TIMEOUT)?,
        }))
    }

    /// Target `host:port` of the STT service.
    pub fn address(&self) -> &str {
        &self.address
    }

    /// Shared bearer token sent in `authorization` metadata.
    pub fn token(&self) -> &str {
        &self.token
    }

    /// Deadline for one full recognition stream session.
    pub fn session_timeout(&self) -> Duration {
        self.session_timeout
    }

    /// Deadline for one `Languages` or info call.
    pub fn info_timeout(&self) -> Duration {
        self.info_timeout
    }
}

fn non_empty_env(name: &str) -> Result<Option<String>, SttClientError> {
    match std::env::var(name) {
        Ok(value) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                Ok(Some(trimmed.to_owned()))
            }
        }
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(std::env::VarError::NotUnicode(_)) => Err(SttClientError::safe(format!(
            "{name} contains invalid unicode"
        ))),
    }
}

fn duration_env(name: &str, default: Duration) -> Result<Duration, SttClientError> {
    let Some(raw) = non_empty_env(name)? else {
        return Ok(default);
    };
    let millis: u64 = raw.parse().map_err(|_| {
        SttClientError::safe(format!("{name} must be a positive integer in milliseconds"))
    })?;
    if millis == 0 || millis > 600_000 {
        return Err(SttClientError::safe(format!(
            "{name} must be between 1 and 600000 milliseconds"
        )));
    }
    Ok(Duration::from_millis(millis))
}
