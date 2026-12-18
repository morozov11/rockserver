//! Integration tests for the voice streaming API.
//!
//! The suite is split into thematic submodules; shared fixtures, fakes, and
//! websocket helpers live under the `common` support module.

#[path = "voice_stream_api/commands.rs"]
mod commands;
#[path = "voice_stream_api/common.rs"]
mod common;
#[path = "voice_stream_api/errors.rs"]
mod errors;
#[path = "voice_stream_api/favourites.rs"]
mod favourites;
#[path = "voice_stream_api/search.rs"]
mod search;
#[path = "voice_stream_api/streaming.rs"]
mod streaming;
