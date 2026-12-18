//! Integration coverage for the device-session catalog routes (RS-2).
//!
//! Both routes are exercised through the full axum router with a deterministic fake
//! native-session resolver; no real account store, provider, or network is involved.

#[path = "device_catalog_api/common.rs"]
mod common;

#[path = "device_catalog_api/browse.rs"]
mod browse;

#[path = "device_catalog_api/search.rs"]
mod search;

#[path = "device_catalog_api/limits.rs"]
mod limits;
