//! Account and browser device-management HTTP handlers.
//!
//! This module is a thin facade that re-exports the browser and native account
//! handlers consumed by the route table and sibling HTTP modules.

#[path = "account/browser.rs"]
mod browser;
#[path = "account/common.rs"]
mod common;
#[path = "account/native.rs"]
mod native;
#[cfg(test)]
#[path = "account/tests.rs"]
mod tests;

#[allow(unused_imports)]
pub(super) use browser::{
    RenameBrowserDeviceDto, browser_account, browser_mutation_owner, logout_browser_session,
    rename_browser_device, revoke_browser_device,
};
pub(super) use native::{
    account_profile, delete_account, list_devices, match_native_session, revoke_device,
};
