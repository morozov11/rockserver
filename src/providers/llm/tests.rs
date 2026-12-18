//! Unit tests for the LLM client, circuit breaker, retry, and mapping rules.

#[path = "tests/client.rs"]
mod client;
#[path = "tests/fallback.rs"]
mod fallback;
#[path = "tests/language_source.rs"]
mod language_source;
#[path = "tests/mapping.rs"]
mod mapping;
#[path = "tests/support.rs"]
mod support;
