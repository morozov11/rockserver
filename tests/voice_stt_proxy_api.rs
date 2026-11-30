//! E7 voice-proxy contract: the public voice WebSocket over the `stt.v1` service,
//! driven entirely by an in-process fake of the service contract.

#[path = "voice_stt_proxy_api/common.rs"]
mod common;
#[path = "voice_stt_proxy_api/compatibility.rs"]
mod compatibility;
#[path = "voice_stt_proxy_api/cycle.rs"]
mod cycle;
#[path = "voice_stt_proxy_api/fallback.rs"]
mod fallback;
#[path = "voice_stt_proxy_api/limits.rs"]
mod limits;
#[path = "voice_stt_proxy_api/service_errors.rs"]
mod service_errors;
#[path = "voice_stt_proxy_api/transcripts.rs"]
mod transcripts;
