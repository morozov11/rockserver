//! Deterministic typed intent resolution and presentation planning for device control.
//!
//! This module accepts only schema-valid [`UserIntent`] values and a server-derived actor plus an
//! account-owned directory projection. It neither parses speech nor executes a command: callers
//! must pass a produced command through the DC-009 command router after confirmation where needed.
//!
//! The public facade keeps the original module paths stable while private submodules separate the
//! typed schema, resolution orchestration, target selection, presentation planning, capability
//! checks, and confirmation-only actuator validation.

mod actuator;
mod capabilities;
mod model;
mod presentation;
mod resolution;
mod targeting;

pub use model::{
    ActuatorTarget, CanonicalArea, Clarification, ClarificationCode, Confirmation, CurrentTarget,
    DirectoryDevice, DirectoryProjection, IntentError, IntentErrorCode, IntentPlan, IntentTarget,
    MediaIntentAction, ResolutionActor, ResolutionContext, ResolutionRequest, ResolutionResult,
    UserIntent, VersionedUserIntent,
};
pub use resolution::resolve;

#[cfg(test)]
#[path = "device_control_intent/tests.rs"]
mod tests;
