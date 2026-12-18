//! Shared support facade for the voice streaming API integration tests.
//!
//! Re-exports the harness, deterministic fakes, fixtures, logging capture,
//! and WebSocket transport helpers used by the thematic test submodules.

#[path = "fakes.rs"]
mod fakes;
#[path = "fixtures.rs"]
mod fixtures;
#[path = "harness.rs"]
mod harness;
#[path = "session.rs"]
mod session;
#[path = "store.rs"]
mod store;
#[path = "transport.rs"]
mod transport;

pub use fakes::*;
pub use fixtures::*;
pub use harness::*;
pub use transport::*;
