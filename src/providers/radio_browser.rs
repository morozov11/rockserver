//! Bounded Radio Browser client used only by the explicit catalog importer.
//!
//! Configuration lives in `config`, the bounded HTTP provider in `client`, and
//! deterministic station DTO normalization in `mapping`.

mod client;
mod config;
mod mapping;

#[cfg(test)]
mod tests;

pub use client::RadioBrowserClient;
pub use config::{
    BASE_URL_ENV, DEFAULT_BASE_URL, DEFAULT_MAX_PAGES, DEFAULT_PAGE_SIZE, DEFAULT_TIMEOUT_SECS,
    MAX_PAGES_ENV, PAGE_SIZE_ENV, RadioBrowserConfig, TAGS_ENV, TIMEOUT_SECS_ENV, USER_AGENT_ENV,
};
pub use mapping::SOURCE;
