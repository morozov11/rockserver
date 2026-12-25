//! Relay recording integration tests with deterministic local upstreams and fake bridges.

#[path = "relay_recording_api/common.rs"]
mod common;
#[path = "relay_recording_api/driver.rs"]
mod driver;
#[path = "relay_recording_api/fake.rs"]
mod fake;
#[path = "relay_recording_api/fixtures.rs"]
mod fixtures;
#[path = "relay_recording_api/ws.rs"]
mod ws;

#[path = "relay_recording_api/basics.rs"]
mod basics;
#[path = "relay_recording_api/capabilities.rs"]
mod capabilities;
#[path = "relay_recording_api/failures.rs"]
mod failures;
#[path = "relay_recording_api/ogg.rs"]
mod ogg;
#[path = "relay_recording_api/orchestration.rs"]
mod orchestration;
#[path = "relay_recording_api/passthrough.rs"]
mod passthrough;
#[path = "relay_recording_api/passthrough_errors.rs"]
mod passthrough_errors;
#[path = "relay_recording_api/poll_errors.rs"]
mod poll_errors;
#[path = "relay_recording_api/privacy.rs"]
mod privacy;
#[path = "relay_recording_api/store_failures.rs"]
mod store_failures;
#[path = "relay_recording_api/stores.rs"]
mod stores;
#[path = "relay_recording_api/toggles.rs"]
mod toggles;
