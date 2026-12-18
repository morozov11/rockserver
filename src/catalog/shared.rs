//! Offline, pinned adapter for the reviewed RockCatalog baseline release.
//!
//! The facade re-exports the immutable catalog types and provider while `document` isolates wire
//! DTO mapping and `validation` holds checksum-independent structural and semantic preflight.

mod catalog;
mod document;
mod provider;
mod validation;

pub use catalog::{
    CatalogReplacement, PINNED_CATALOG_SHA256, PINNED_CATALOG_VERSION, PinnedSharedCatalog,
    ROCKCATALOG_SOURCE, SharedCatalogError,
};
pub use provider::SharedCatalogAdapter;

#[cfg(test)]
mod tests;
