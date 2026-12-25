//! Integration tests for track-recording persistence against PostgreSQL.

#[path = "recording/common.rs"]
mod common;

#[path = "recording/account.rs"]
mod account;

#[path = "recording/api.rs"]
mod api;

#[path = "recording/provision.rs"]
mod provision;

#[path = "recording/schema.rs"]
mod schema;

#[path = "recording/store.rs"]
mod store;
