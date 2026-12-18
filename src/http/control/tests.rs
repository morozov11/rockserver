//! Socket-level and state-handling tests for native device control.

use super::*;

#[path = "tests/dashboard.rs"]
mod dashboard;
#[path = "tests/dashboard_support.rs"]
mod dashboard_support;
#[path = "tests/state_gate.rs"]
mod state_gate;
#[path = "tests/support.rs"]
mod support;
#[path = "tests/transport.rs"]
mod transport;
