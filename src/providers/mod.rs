//! External catalog providers isolated from HTTP search and persistence.

/// gRPC client of the embedding service and its table lifecycle (`embed.v1`).
pub mod embedder;
/// gRPC client of the neural LLM service (`llm.v1`).
pub mod llm;
/// Radio Browser HTTP client and deterministic DTO normalization.
pub mod radio_browser;
/// gRPC client of the neural STT service (`stt.v1`).
pub mod stt;
/// Read-only Yandex Smart Home OAuth and sensor adapter.
pub mod yandex_home;
