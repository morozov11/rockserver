//! Relay listening-history integration tests with deterministic local fakes.

#[path = "relay_listening_api/common.rs"]
mod common;

#[path = "relay_listening_api/identity.rs"]
mod identity;

#[path = "relay_listening_api/lifecycle.rs"]
mod lifecycle;

#[path = "relay_listening_api/resilience.rs"]
mod resilience;
