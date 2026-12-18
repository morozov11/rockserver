//! Owner browser and device-facing HTTP dashboard snapshot handlers.

#[path = "dashboard/browser.rs"]
mod browser;
#[path = "dashboard/common.rs"]
mod common;
#[path = "dashboard/device.rs"]
mod device;

pub(super) use browser::snapshot;
pub(super) use common::current_device_snapshot;
pub(super) use device::device_snapshot;
