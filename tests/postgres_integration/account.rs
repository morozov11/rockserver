//! Integration tests for account registration, passkey authentication, browser sessions,
//! and desktop pairing flows against PostgreSQL.

#[path = "account/browser_auth.rs"]
mod browser_auth;

#[path = "account/common.rs"]
mod common;

#[path = "account/ownership.rs"]
mod ownership;

#[path = "account/pairing.rs"]
mod pairing;

#[path = "account/preferences.rs"]
mod preferences;

#[path = "account/sessions.rs"]
mod sessions;
