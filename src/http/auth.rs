//! Passkey, browser-session, and native-token authentication handlers.
//!
//! Thin HTTP facade re-exporting the authentication entry points used by the route table.
//! Wire DTOs live in [`dto`], shared guards and contract errors in [`common`], passkey
//! ceremonies in [`registration`] and [`authentication`], and browser/native session
//! endpoints in [`session`].

#[path = "auth/authentication.rs"]
mod authentication;
#[path = "auth/common.rs"]
mod common;
#[path = "auth/dto.rs"]
mod dto;
#[path = "auth/registration.rs"]
mod registration;
#[path = "auth/session.rs"]
mod session;

pub(super) use authentication::{authentication_options, authentication_verify};
pub(super) use dto::{AuthenticationVerifyDto, RegistrationVerifyDto};
pub(super) use registration::{registration_options, registration_verify};
pub(super) use session::{browser_session, create_device_session};
