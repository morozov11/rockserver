//! Account-owned device-control directory HTTP projection.
//!
//! This module is a thin facade over the directory wire DTOs, projection
//! helpers, snapshot builder, and HTTP handler; it re-exports the same items
//! consumed by control and route modules.

#[path = "directory/dto.rs"]
mod dto;
#[path = "directory/handlers.rs"]
mod handlers;
#[path = "directory/projection.rs"]
mod projection;
#[path = "directory/snapshot.rs"]
mod snapshot;
#[cfg(test)]
#[path = "directory/tests.rs"]
mod tests;

const MAX_DIRECTORY_DEVICES: usize = 50;

pub(super) use dto::DirectoryFilters;
pub(crate) use dto::{DirectoryDeviceDto, DirectoryDto};
pub(super) use handlers::get;
pub(crate) use handlers::granted_scopes;
pub(crate) use snapshot::snapshot;
