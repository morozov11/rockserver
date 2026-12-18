//! Pairing-request HTTP handlers and their browser-safe DTOs.
//!
//! Thin HTTP facade re-exporting the pairing entry points used by the route table. Request
//! creation lives in [`create`], short-code lookup in [`lookup`], browser approval in
//! [`approve`], native completion in [`complete`], wire DTOs in [`dto`], and shared guards and
//! contract errors in [`common`].

#[path = "pairing/approve.rs"]
mod approve;
#[path = "pairing/common.rs"]
mod common;
#[path = "pairing/complete.rs"]
mod complete;
#[path = "pairing/create.rs"]
mod create;
#[path = "pairing/dto.rs"]
mod dto;
#[path = "pairing/lookup.rs"]
mod lookup;
#[cfg(test)]
#[path = "pairing/tests.rs"]
mod tests;

pub(super) use approve::approve_pairing_request;
pub(super) use complete::complete_pairing_request;
pub(super) use create::create_pairing_request;
pub(super) use dto::{PairingApprovalDto, PairingCompletionDto, PairingLookupDto};
pub(super) use lookup::lookup_pairing_request;
