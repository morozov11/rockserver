//! Environment-backed Radio Browser configuration with safe defaults and bounds.

use std::{env, fmt, time::Duration};

use url::Url;

use crate::catalog::{CatalogImportError, ImportLimits};

/// Optional Radio Browser root endpoint override.
pub const BASE_URL_ENV: &str = "RADIO_BROWSER_BASE_URL";
/// Optional descriptive HTTP User-Agent override.
pub const USER_AGENT_ENV: &str = "RADIO_BROWSER_USER_AGENT";
/// Optional whole-request timeout in seconds.
pub const TIMEOUT_SECS_ENV: &str = "RADIO_BROWSER_TIMEOUT_SECS";
/// Optional number of upstream DTOs requested per page.
pub const PAGE_SIZE_ENV: &str = "RADIO_BROWSER_PAGE_SIZE";
/// Optional maximum number of pages fetched per run.
pub const MAX_PAGES_ENV: &str = "RADIO_BROWSER_MAX_PAGES";
/// Optional comma-separated tags to query by (fetches one pass per tag).
pub const TAGS_ENV: &str = "RADIO_BROWSER_TAGS";

/// Default DNS-balanced official Radio Browser endpoint.
pub const DEFAULT_BASE_URL: &str = "https://all.api.radio-browser.info";
/// Default request timeout in seconds.
pub const DEFAULT_TIMEOUT_SECS: u64 = 15;
/// Default bounded page size.
pub const DEFAULT_PAGE_SIZE: usize = 100;
/// Default bounded number of pages per run.
pub const DEFAULT_MAX_PAGES: usize = 10;

const MIN_TIMEOUT_SECS: u64 = 1;
const MAX_TIMEOUT_SECS: u64 = 60;
const MIN_PAGE_SIZE: usize = 1;
const MAX_PAGE_SIZE: usize = 500;
const MIN_MAX_PAGES: usize = 1;
const MAX_MAX_PAGES: usize = 100;

/// Validated client and pagination configuration loaded by the importer binary.
#[derive(Clone, Debug)]
pub struct RadioBrowserConfig {
    /// Official or test root endpoint without credentials, query, or fragment.
    pub base_url: Url,
    /// Explicit descriptive request User-Agent.
    pub user_agent: String,
    /// Whole-request timeout.
    pub timeout: Duration,
    /// Bounded pagination controls.
    pub limits: ImportLimits,
}

impl RadioBrowserConfig {
    /// Loads Radio Browser settings from environment variables with safe defaults and bounds.
    pub fn from_env() -> Result<Self, CatalogImportError> {
        Self::from_lookup(|name| env::var(name).ok())
    }

    // A lookup boundary keeps configuration tests deterministic and process-global-env free.
    pub(super) fn from_lookup(
        mut lookup: impl FnMut(&str) -> Option<String>,
    ) -> Result<Self, CatalogImportError> {
        let base_value = lookup(BASE_URL_ENV).unwrap_or_else(|| DEFAULT_BASE_URL.to_owned());
        let mut base_url = Url::parse(&base_value).map_err(|_| {
            CatalogImportError::safe(format!("{BASE_URL_ENV} must be a valid HTTP(S) URL"))
        })?;
        if !matches!(base_url.scheme(), "http" | "https")
            || base_url.host_str().is_none()
            || !base_url.username().is_empty()
            || base_url.password().is_some()
            || base_url.query().is_some()
            || base_url.fragment().is_some()
        {
            return Err(CatalogImportError::safe(format!(
                "{BASE_URL_ENV} must be an HTTP(S) root without credentials, query, or fragment"
            )));
        }
        if !base_url.path().ends_with('/') {
            let path = format!("{}/", base_url.path());
            base_url.set_path(&path);
        }

        let user_agent = lookup(USER_AGENT_ENV)
            .unwrap_or_else(|| format!("RockServer/{}", env!("CARGO_PKG_VERSION")));
        if user_agent.is_empty()
            || user_agent.len() > 128
            || reqwest::header::HeaderValue::from_str(&user_agent).is_err()
        {
            return Err(CatalogImportError::safe(format!(
                "{USER_AGENT_ENV} must be a non-empty HTTP header value of at most 128 bytes"
            )));
        }

        let timeout_secs = bounded_number(
            lookup(TIMEOUT_SECS_ENV),
            TIMEOUT_SECS_ENV,
            DEFAULT_TIMEOUT_SECS,
            MIN_TIMEOUT_SECS,
            MAX_TIMEOUT_SECS,
        )?;
        let page_size = bounded_number(
            lookup(PAGE_SIZE_ENV),
            PAGE_SIZE_ENV,
            DEFAULT_PAGE_SIZE,
            MIN_PAGE_SIZE,
            MAX_PAGE_SIZE,
        )?;
        let max_pages = bounded_number(
            lookup(MAX_PAGES_ENV),
            MAX_PAGES_ENV,
            DEFAULT_MAX_PAGES,
            MIN_MAX_PAGES,
            MAX_MAX_PAGES,
        )?;

        Ok(Self {
            base_url,
            user_agent,
            timeout: Duration::from_secs(timeout_secs),
            limits: ImportLimits {
                page_size,
                max_pages,
            },
        })
    }
}

// Parses an optional integer env value and enforces the inclusive configured bounds.
fn bounded_number<T>(
    value: Option<String>,
    name: &str,
    default: T,
    minimum: T,
    maximum: T,
) -> Result<T, CatalogImportError>
where
    T: Copy + Ord + std::str::FromStr + fmt::Display,
{
    let parsed = match value {
        Some(value) => value.parse::<T>().map_err(|_| {
            CatalogImportError::safe(format!(
                "{name} must be an integer from {minimum} to {maximum}"
            ))
        })?,
        None => default,
    };
    if !(minimum..=maximum).contains(&parsed) {
        return Err(CatalogImportError::safe(format!(
            "{name} must be an integer from {minimum} to {maximum}"
        )));
    }
    Ok(parsed)
}
