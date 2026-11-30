//! Tests for client-claimed voice commands accepted on the control channel (input form 3).

#[path = "voice_ingest_tests/execution.rs"]
mod execution;
#[path = "voice_ingest_tests/limits.rs"]
mod limits;
#[path = "voice_ingest_tests/support.rs"]
mod support;
#[path = "voice_ingest_tests/validation.rs"]
mod validation;
#[path = "voice_ingest_tests/ws.rs"]
mod ws;
