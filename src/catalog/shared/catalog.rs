//! Pinned RockCatalog baseline types, constants, and immutable release preflight.

use std::{error::Error, fmt};

use sha2::{Digest, Sha256};

use super::{document::CatalogDocument, validation::validate_document};
use crate::catalog::{ImportedStation, ImportedTombstone, TombstoneReason};

/// Provider ownership namespace for records from the shared curated catalog.
pub const ROCKCATALOG_SOURCE: &str = "rockcatalog";
/// Immutable reviewed release version compiled into this RockServer revision.
pub const PINNED_CATALOG_VERSION: &str = "2026.08.2";
/// SHA-256 of the exact canonical `stations.v1.json` release artifact.
pub const PINNED_CATALOG_SHA256: &str =
    "3fa20dca94fc059bd433a47b9fba9bb6d5e5e1aa2957a5ffb58b2a7b20b1d74d";

const PINNED_CATALOG_BYTES: &[u8] = include_bytes!("../../../catalog/rockcatalog/stations.v1.json");

/// A validated immutable shared-catalog release ready for a provider-scoped import.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PinnedSharedCatalog {
    catalog_version: String,
    stations: Vec<ImportedStation>,
    tombstones: Vec<ImportedTombstone>,
}

impl PinnedSharedCatalog {
    /// Loads the release vendored with RockServer after checksum, structural, and semantic checks.
    pub fn load() -> Result<Self, SharedCatalogError> {
        Self::from_bytes(
            PINNED_CATALOG_BYTES,
            PINNED_CATALOG_VERSION,
            PINNED_CATALOG_SHA256,
        )
    }

    /// Validates an explicit immutable artifact. This is exposed for deterministic fixture tests.
    pub fn from_bytes(
        bytes: &[u8],
        expected_version: &str,
        expected_sha256: &str,
    ) -> Result<Self, SharedCatalogError> {
        // Git may check the vendored text artifact out with CRLF on Windows. The release manifest
        // hashes the canonical LF JSON bytes emitted by the catalog formatter.
        let canonical = std::str::from_utf8(bytes)
            .map_err(|_| SharedCatalogError::InvalidStructure("document is not UTF-8"))?
            .replace("\r\n", "\n");
        let actual_sha256 = format!("{:x}", Sha256::digest(canonical.as_bytes()));
        if actual_sha256 != expected_sha256 {
            return Err(SharedCatalogError::ChecksumMismatch);
        }
        let document: CatalogDocument = serde_json::from_str(&canonical)
            .map_err(|_| SharedCatalogError::InvalidStructure("document is not valid JSON"))?;
        if document.schema_version != 1 {
            return Err(SharedCatalogError::InvalidStructure(
                "schemaVersion must equal 1",
            ));
        }
        if document.catalog_version != expected_version {
            return Err(SharedCatalogError::InvalidStructure(
                "catalogVersion does not match the pinned release",
            ));
        }
        validate_document(&document)?;
        Ok(Self {
            catalog_version: document.catalog_version,
            stations: document
                .stations
                .into_iter()
                .map(ImportedStation::from)
                .collect(),
            tombstones: document
                .tombstones
                .into_iter()
                .map(ImportedTombstone::from)
                .collect(),
        })
    }

    /// Returns the immutable release version after successful preflight.
    pub fn catalog_version(&self) -> &str {
        &self.catalog_version
    }

    /// Returns all active baseline records in their reviewed deterministic order.
    pub fn stations(&self) -> &[ImportedStation] {
        &self.stations
    }

    /// Returns all lifecycle records for inactive canonical identities.
    pub fn tombstones(&self) -> &[ImportedTombstone] {
        &self.tombstones
    }

    /// Resolves a retired ID only when the lifecycle contract permits an automatic redirect.
    ///
    /// A split is intentionally returned as ambiguous rather than choosing a user-state target.
    pub fn replacement_for(&self, id: &str) -> CatalogReplacement<'_> {
        match self.tombstones.iter().find(|tombstone| tombstone.id == id) {
            Some(tombstone) if tombstone.reason == TombstoneReason::Merged => {
                CatalogReplacement::Redirect(&tombstone.replacement_ids[0])
            }
            Some(tombstone) if tombstone.reason == TombstoneReason::Split => {
                CatalogReplacement::Ambiguous(&tombstone.replacement_ids)
            }
            Some(_) => CatalogReplacement::Removed,
            None => CatalogReplacement::Unknown,
        }
    }
}

/// Resolution result for a retired canonical station identity.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CatalogReplacement<'a> {
    /// No active or retired canonical record is known for this ID.
    Unknown,
    /// The station was removed and has no successor.
    Removed,
    /// A merge permits automatic redirection to this sole active successor.
    Redirect(&'a str),
    /// A split has several valid successors and requires an explicit caller choice.
    Ambiguous(&'a [String]),
}

/// A non-sensitive failure discovered before shared-catalog activation writes anything.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SharedCatalogError {
    /// Artifact bytes differ from the release manifest checksum.
    ChecksumMismatch,
    /// JSON cannot satisfy the v1 structural contract.
    InvalidStructure(&'static str),
    /// A semantic invariant required by the v1 contract is violated.
    InvalidInvariant(&'static str),
}

impl fmt::Display for SharedCatalogError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ChecksumMismatch => formatter.write_str("shared catalog checksum mismatch"),
            Self::InvalidStructure(message) => {
                write!(formatter, "shared catalog structure invalid: {message}")
            }
            Self::InvalidInvariant(message) => {
                write!(formatter, "shared catalog invariant invalid: {message}")
            }
        }
    }
}

impl Error for SharedCatalogError {}
