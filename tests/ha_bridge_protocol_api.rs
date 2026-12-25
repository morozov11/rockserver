//! End-to-end HA bridge protocol v1/v2 integration tests with a raw WebSocket bridge client.

#[path = "ha_bridge_protocol_api/fake.rs"]
mod fake;

#[path = "ha_bridge_protocol_api/common.rs"]
mod common;

#[path = "ha_bridge_protocol_api/ws.rs"]
mod ws;

#[path = "ha_bridge_protocol_api/handshake.rs"]
mod handshake;

#[path = "ha_bridge_protocol_api/welcome_settings_race.rs"]
mod welcome_settings_race;

#[path = "ha_bridge_protocol_api/welcome_settings_reconcile.rs"]
mod welcome_settings_reconcile;

#[path = "ha_bridge_protocol_api/recordings.rs"]
mod recordings;

#[path = "ha_bridge_protocol_api/recordings_errors.rs"]
mod recordings_errors;

#[path = "ha_bridge_protocol_api/recordings_validation.rs"]
mod recordings_validation;

#[path = "ha_bridge_protocol_api/lifecycle.rs"]
mod lifecycle;

#[path = "ha_bridge_protocol_api/malformed.rs"]
mod malformed;

#[path = "ha_bridge_protocol_api/privacy.rs"]
mod privacy;

#[path = "ha_bridge_protocol_api/ownership.rs"]
mod ownership;

#[path = "ha_bridge_protocol_api/heartbeat.rs"]
mod heartbeat;

#[path = "ha_bridge_protocol_api/verified.rs"]
mod verified;

#[path = "ha_bridge_protocol_api/recording_state.rs"]
mod recording_state;

#[path = "ha_bridge_protocol_api/remote_errors.rs"]
mod remote_errors;

#[path = "ha_bridge_protocol_api/boundaries.rs"]
mod boundaries;

#[path = "ha_bridge_protocol_api/slow_client.rs"]
mod slow_client;

#[path = "ha_bridge_protocol_api/priority.rs"]
mod priority;
