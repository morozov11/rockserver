//! Unit tests for pinned shared-catalog preflight, identities, and tombstone semantics.

use sha2::{Digest, Sha256};

use super::{
    CatalogReplacement, PINNED_CATALOG_SHA256, PINNED_CATALOG_VERSION, PinnedSharedCatalog,
    ROCKCATALOG_SOURCE, SharedCatalogAdapter, SharedCatalogError,
};
use crate::catalog::CatalogImportProvider;

#[tokio::test]
async fn pinned_catalog_has_stable_provider_and_stream_identities() {
    let adapter = SharedCatalogAdapter::pinned().unwrap();
    let page = adapter.fetch_page(0, 100).await.unwrap();
    assert_eq!(ROCKCATALOG_SOURCE, adapter.source());
    assert_eq!(PINNED_CATALOG_VERSION, adapter.catalog().catalog_version());
    assert_eq!(41, page.stations.len());
    assert_eq!("somafm-metal-detector", page.stations[0].id);
    assert_eq!(
        "somafm-metal-detector:main",
        page.stations[0].streams[0].source_stream_id
    );
}

#[test]
fn checksum_failure_prevents_any_catalog_mapping() {
    let error =
        PinnedSharedCatalog::from_bytes(b"{}", PINNED_CATALOG_VERSION, PINNED_CATALOG_SHA256)
            .unwrap_err();
    assert_eq!(SharedCatalogError::ChecksumMismatch, error);
}

#[test]
fn preflight_maps_multiple_streams_and_rejects_schema_versions() {
    let fixture = br#"{
  "schemaVersion": 1,
  "catalogVersion": "test",
  "stations": [{
    "id": "test-station", "name": "Test station", "aliases": [], "legacyIds": [],
    "tags": ["rock"], "countryCode": null, "language": null, "homepageUrl": null,
    "faviconUrl": null,
    "streams": [
      {"id": "aac", "url": "https://example.com/aac", "codec": "aac", "bitrateKbps": 128, "primary": false},
      {"id": "mp3", "url": "https://example.com/mp3", "codec": "mp3", "bitrateKbps": 192, "primary": true}
    ]
  }], "tombstones": []
}"#;
    let digest = format!("{:x}", Sha256::digest(fixture));
    let catalog = PinnedSharedCatalog::from_bytes(fixture, "test", &digest).unwrap();
    assert_eq!(2, catalog.stations()[0].streams.len());
    assert_eq!(
        "test-station:mp3",
        catalog.stations()[0].streams[1].source_stream_id
    );
    assert!(catalog.stations()[0].streams[1].is_primary);

    let unsupported = std::str::from_utf8(fixture)
        .unwrap()
        .replace("\"schemaVersion\": 1", "\"schemaVersion\": 2");
    let digest = format!("{:x}", Sha256::digest(unsupported.as_bytes()));
    assert_eq!(
        SharedCatalogError::InvalidStructure("schemaVersion must equal 1"),
        PinnedSharedCatalog::from_bytes(unsupported.as_bytes(), "test", &digest).unwrap_err()
    );
}

#[test]
fn tombstones_preserve_removed_merge_and_split_semantics() {
    let fixture = br#"{
  "schemaVersion": 1,
  "catalogVersion": "test",
  "stations": [
    {"id":"merge-target","name":"Merge target","aliases":[],"legacyIds":[],"tags":["rock"],"countryCode":null,"language":null,"homepageUrl":null,"faviconUrl":null,"streams":[{"id":"main","url":"https://example.com/merge","codec":"mp3","bitrateKbps":128,"primary":true}]},
    {"id":"split-one","name":"Split one","aliases":[],"legacyIds":[],"tags":["rock"],"countryCode":null,"language":null,"homepageUrl":null,"faviconUrl":null,"streams":[{"id":"main","url":"https://example.com/split-one","codec":"mp3","bitrateKbps":128,"primary":true}]},
    {"id":"split-two","name":"Split two","aliases":[],"legacyIds":[],"tags":["rock"],"countryCode":null,"language":null,"homepageUrl":null,"faviconUrl":null,"streams":[{"id":"main","url":"https://example.com/split-two","codec":"mp3","bitrateKbps":128,"primary":true}]}
  ],
  "tombstones": [
    {"id":"removed-old","reason":"removed","replacementIds":[]},
    {"id":"merged-old","reason":"merged","replacementIds":["merge-target"]},
    {"id":"split-old","reason":"split","replacementIds":["split-one","split-two"]}
  ]
}"#;
    let digest = format!("{:x}", Sha256::digest(fixture));
    let catalog = PinnedSharedCatalog::from_bytes(fixture, "test", &digest).unwrap();

    assert_eq!(catalog.tombstones().len(), 3);
    assert_eq!(
        catalog.replacement_for("removed-old"),
        CatalogReplacement::Removed
    );
    assert_eq!(
        catalog.replacement_for("merged-old"),
        CatalogReplacement::Redirect("merge-target")
    );
    assert_eq!(
        catalog.replacement_for("split-old"),
        CatalogReplacement::Ambiguous(&["split-one".to_owned(), "split-two".to_owned()])
    );
    assert_eq!(
        catalog.replacement_for("unknown"),
        CatalogReplacement::Unknown
    );
}

#[test]
fn invalid_catalog_bytes_fail_without_an_implicit_fixture() {
    let malformed = b"not json";
    let digest = format!("{:x}", Sha256::digest(malformed));
    assert_eq!(
        PinnedSharedCatalog::from_bytes(malformed, "test", &digest).unwrap_err(),
        SharedCatalogError::InvalidStructure("document is not valid JSON")
    );
}
