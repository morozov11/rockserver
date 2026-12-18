//! Provider adapter exposing the pinned shared catalog through the import boundary.

use async_trait::async_trait;

use super::catalog::{PinnedSharedCatalog, ROCKCATALOG_SOURCE, SharedCatalogError};
use crate::catalog::{CatalogImportError, CatalogImportProvider, ImportPage};

/// Provider-neutral adapter that exposes the pinned release through the import boundary.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SharedCatalogAdapter {
    catalog: PinnedSharedCatalog,
}

impl SharedCatalogAdapter {
    /// Constructs the adapter only after the vendored artifact passes complete preflight.
    pub fn pinned() -> Result<Self, SharedCatalogError> {
        Ok(Self {
            catalog: PinnedSharedCatalog::load()?,
        })
    }

    /// Returns the validated release used by this adapter.
    pub fn catalog(&self) -> &PinnedSharedCatalog {
        &self.catalog
    }
}

#[async_trait]
impl CatalogImportProvider for SharedCatalogAdapter {
    fn source(&self) -> &'static str {
        ROCKCATALOG_SOURCE
    }

    async fn fetch_page(
        &self,
        offset: usize,
        limit: usize,
    ) -> Result<ImportPage, CatalogImportError> {
        if limit == 0 {
            return Err(CatalogImportError::safe(
                "Shared catalog page limit must be positive",
            ));
        }
        let stations = self
            .catalog
            .stations()
            .iter()
            .skip(offset)
            .take(limit)
            .cloned()
            .collect::<Vec<_>>();
        Ok(ImportPage {
            fetched: stations.len(),
            stations,
            skipped: 0,
        })
    }
}
