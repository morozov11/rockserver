//! Integration tests for relay listening-history persistence against PostgreSQL.

#[path = "listening/common.rs"]
mod common;

#[path = "listening/lifecycle.rs"]
mod lifecycle;

#[path = "listening/read.rs"]
mod read;

#[path = "listening/schema.rs"]
mod schema;
