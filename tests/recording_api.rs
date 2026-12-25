//! Owner-scoped browser recording and HA recording-setting HTTP tests with offline fakes.

#[path = "recording_api/common.rs"]
mod common;
#[path = "recording_api/fake.rs"]
mod fake;
#[path = "recording_api/gate.rs"]
mod gate;
#[path = "recording_api/ws.rs"]
mod ws;

#[path = "recording_api/errors.rs"]
mod errors;
#[path = "recording_api/list.rs"]
mod list;
#[path = "recording_api/overview.rs"]
mod overview;
#[path = "recording_api/overview_robustness.rs"]
mod overview_robustness;
#[path = "recording_api/settings.rs"]
mod settings;
#[path = "recording_api/settings_push.rs"]
mod settings_push;
#[path = "recording_api/settings_store.rs"]
mod settings_store;
