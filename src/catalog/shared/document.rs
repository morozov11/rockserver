//! Wire DTOs for the RockCatalog v1 JSON document and conversion into import records.

use serde::Deserialize;

use super::catalog::ROCKCATALOG_SOURCE;
use crate::catalog::{ImportedStation, ImportedStream, ImportedTombstone, TombstoneReason};

/// Deserialized v1 catalog document before structural and semantic preflight.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CatalogDocument {
    pub(super) schema_version: u32,
    pub(super) catalog_version: String,
    pub(super) stations: Vec<CatalogStation>,
    pub(super) tombstones: Vec<CatalogTombstone>,
}

/// Raw active station record from the shared catalog document.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CatalogStation {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) aliases: Vec<String>,
    pub(super) legacy_ids: Vec<String>,
    pub(super) tags: Vec<String>,
    pub(super) country_code: Option<String>,
    pub(super) language: Option<String>,
    pub(super) homepage_url: Option<String>,
    pub(super) favicon_url: Option<String>,
    pub(super) streams: Vec<CatalogStream>,
}

/// Raw stream record nested under a shared-catalog station.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CatalogStream {
    pub(super) id: String,
    pub(super) url: String,
    pub(super) codec: Option<String>,
    pub(super) bitrate_kbps: Option<u32>,
    pub(super) primary: bool,
}

/// Raw lifecycle retirement record from the shared catalog document.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CatalogTombstone {
    pub(super) id: String,
    pub(super) reason: String,
    pub(super) replacement_ids: Vec<String>,
}

impl From<CatalogTombstone> for ImportedTombstone {
    fn from(tombstone: CatalogTombstone) -> Self {
        let reason = match tombstone.reason.as_str() {
            "removed" => TombstoneReason::Removed,
            "merged" => TombstoneReason::Merged,
            "split" => TombstoneReason::Split,
            // `validate_document` is called before this conversion.
            _ => unreachable!("validated tombstone reason"),
        };
        Self {
            id: tombstone.id,
            reason,
            replacement_ids: tombstone.replacement_ids,
        }
    }
}

impl From<CatalogStation> for ImportedStation {
    fn from(station: CatalogStation) -> Self {
        Self {
            source: ROCKCATALOG_SOURCE,
            source_station_id: station.id.clone(),
            id: station.id.clone(),
            name: station.name,
            homepage_url: station.homepage_url,
            favicon_source_url: station.favicon_url,
            tags: station.tags,
            language: station.language,
            country_code: station.country_code,
            streams: station
                .streams
                .into_iter()
                .map(|stream| ImportedStream {
                    source_stream_id: format!("{}:{}", station.id, stream.id),
                    stream_url: stream.url,
                    codec: stream.codec,
                    bitrate_kbps: stream.bitrate_kbps,
                    is_primary: stream.primary,
                })
                .collect(),
        }
    }
}
