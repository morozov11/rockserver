//! Integration coverage for the device-session dashboard delivery path (DASH-02).
//!
//! Exercises the full Axum router with deterministic fake native-session and HA bridge
//! stores: auth/revocation, owner isolation, ETag/revision idempotency, limits and errors.

#[path = "device_dashboard_api/common.rs"]
mod common;

#[path = "device_dashboard_api/delivery.rs"]
mod delivery;

#[path = "device_dashboard_api/limits.rs"]
mod limits;
