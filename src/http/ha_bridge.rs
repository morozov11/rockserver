//! Separate authenticated WebSocket ingress for a Home Assistant custom integration.
//!
//! Protocol v1 supports sensor/weather observations only; protocol v2 adds bounded
//! record-track capabilities, the online bridge registry and recording transport.

#[path = "ha_bridge/connection.rs"]
mod connection;
#[path = "ha_bridge/handlers.rs"]
mod handlers;
#[path = "ha_bridge/io.rs"]
mod io;
#[path = "ha_bridge/manage.rs"]
mod manage;
#[path = "ha_bridge/protocol.rs"]
mod protocol;
#[path = "ha_bridge/read.rs"]
mod read;
#[path = "ha_bridge/recording_transport.rs"]
mod recording_transport;
#[path = "ha_bridge/registry.rs"]
mod registry;
#[path = "ha_bridge/session.rs"]
mod session;
#[path = "ha_bridge/types.rs"]
mod types;

pub use protocol::RecordingCapabilities;
#[cfg(test)]
pub(crate) use registry::BridgeOutboundFrame;
pub use registry::RecordingBridgeHub;
pub use session::BridgeRecording;
pub use types::{
    RecordingBridgeError, RecordingBridgeTimeouts, RecordingReady, RecordingStartSpec,
};

pub(super) use connection::connect;
pub(super) use manage::{provision, revoke, update_recording, update_selection};
pub(super) use read::{overview, weather};

#[cfg(test)]
#[path = "ha_bridge/tests.rs"]
mod tests;
