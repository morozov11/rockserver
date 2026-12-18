//! Structural and semantic preflight validation for pinned RockCatalog v1 documents.

use std::collections::{BTreeMap, BTreeSet};

use url::Url;

use super::{
    catalog::SharedCatalogError,
    document::{CatalogDocument, CatalogStation, CatalogStream, CatalogTombstone},
};

/// Validates active station records, tombstone identities, and the replacement graph.
pub(super) fn validate_document(document: &CatalogDocument) -> Result<(), SharedCatalogError> {
    if document.stations.is_empty() {
        return Err(SharedCatalogError::InvalidInvariant(
            "at least one active station is required",
        ));
    }
    let mut station_ids = BTreeSet::new();
    let mut legacy_ids = BTreeSet::new();
    for station in &document.stations {
        validate_station(station, &mut station_ids, &mut legacy_ids)?;
    }
    validate_tombstones(document, &station_ids)
}

/// Validates one active station and registers its canonical and legacy identities.
fn validate_station<'a>(
    station: &'a CatalogStation,
    station_ids: &mut BTreeSet<&'a String>,
    legacy_ids: &mut BTreeSet<&'a String>,
) -> Result<(), SharedCatalogError> {
    if !station_ids.insert(&station.id) || !valid_id(&station.id, 96) {
        return Err(SharedCatalogError::InvalidInvariant(
            "station IDs must be unique lowercase kebab-case values",
        ));
    }
    if station.name.trim() != station.name || station.name.is_empty() || station.name.len() > 200 {
        return Err(SharedCatalogError::InvalidInvariant(
            "station names must be trimmed text",
        ));
    }
    if station
        .aliases
        .iter()
        .any(|value| value.trim() != value || value.is_empty())
    {
        return Err(SharedCatalogError::InvalidInvariant(
            "aliases must be trimmed text",
        ));
    }
    if station
        .legacy_ids
        .iter()
        .any(|value| !legacy_ids.insert(value))
    {
        return Err(SharedCatalogError::InvalidInvariant(
            "legacy IDs must be globally unique",
        ));
    }
    if !normalized_values(&station.tags) {
        return Err(SharedCatalogError::InvalidInvariant(
            "tags must be normalized and sorted",
        ));
    }
    validate_station_metadata(station)?;
    validate_streams(&station.streams)
}

/// Validates optional country, language, homepage, and favicon metadata.
fn validate_station_metadata(station: &CatalogStation) -> Result<(), SharedCatalogError> {
    let invalid_country = station.country_code.as_deref().is_some_and(|value| {
        value.len() != 2 || !value.bytes().all(|byte| byte.is_ascii_uppercase())
    });
    let invalid_language = station.language.as_deref().is_some_and(|value| {
        !(2..=3).contains(&value.len()) || !value.bytes().all(|byte| byte.is_ascii_lowercase())
    });
    if invalid_country
        || invalid_language
        || !optional_url_is_valid(station.homepage_url.as_deref())
        || !optional_url_is_valid(station.favicon_url.as_deref())
    {
        return Err(SharedCatalogError::InvalidInvariant(
            "station metadata is invalid",
        ));
    }
    Ok(())
}

/// Requires at least one stream, exactly one primary stream, and valid unique stream metadata.
fn validate_streams(streams: &[CatalogStream]) -> Result<(), SharedCatalogError> {
    if streams.is_empty() {
        return Err(SharedCatalogError::InvalidInvariant(
            "stations require streams",
        ));
    }
    let mut stream_ids = BTreeSet::new();
    let mut urls = BTreeSet::new();
    let primary_count = streams.iter().filter(|stream| stream.primary).count();
    if primary_count != 1 {
        return Err(SharedCatalogError::InvalidInvariant(
            "stations require exactly one primary stream",
        ));
    }
    for stream in streams {
        if !stream_ids.insert(&stream.id)
            || !valid_id(&stream.id, 31)
            || !urls.insert(&stream.url)
            || !valid_url(&stream.url)
            || !valid_stream_metadata(stream)
        {
            return Err(SharedCatalogError::InvalidInvariant(
                "stream metadata is invalid",
            ));
        }
    }
    Ok(())
}

/// Checks normalized codec labels and plausible positive bitrate bounds.
fn valid_stream_metadata(stream: &CatalogStream) -> bool {
    stream.codec.as_deref().is_none_or(|value| {
        !value.is_empty()
            && value.len() <= 32
            && value.bytes().all(|byte| {
                byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || matches!(byte, b'.' | b'+' | b'-')
            })
    }) && stream
        .bitrate_kbps
        .is_none_or(|value| (1..=2_000).contains(&value))
}

/// Validates tombstone identities, replacement shapes, and replacement-graph acyclicity.
fn validate_tombstones(
    document: &CatalogDocument,
    station_ids: &BTreeSet<&String>,
) -> Result<(), SharedCatalogError> {
    let tombstone_ids = document
        .tombstones
        .iter()
        .map(|tombstone| &tombstone.id)
        .collect::<BTreeSet<_>>();
    if tombstone_ids.len() != document.tombstones.len()
        || tombstone_ids.iter().any(|id| station_ids.contains(*id))
    {
        return Err(SharedCatalogError::InvalidInvariant(
            "tombstone identities are invalid",
        ));
    }
    let mut replacements = BTreeMap::new();
    for tombstone in &document.tombstones {
        validate_tombstone(tombstone, station_ids, &tombstone_ids)?;
        replacements.insert(
            tombstone.id.as_str(),
            tombstone
                .replacement_ids
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
        );
    }
    for id in replacements.keys() {
        if replacement_graph_has_cycle(id, &replacements, &mut BTreeSet::new()) {
            return Err(SharedCatalogError::InvalidInvariant(
                "tombstone replacement graph contains a cycle",
            ));
        }
    }
    Ok(())
}

/// Validates one tombstone's reason, replacement shape, and referenced active/retired IDs.
fn validate_tombstone(
    tombstone: &CatalogTombstone,
    station_ids: &BTreeSet<&String>,
    tombstone_ids: &BTreeSet<&String>,
) -> Result<(), SharedCatalogError> {
    let valid_shape = valid_id(&tombstone.id, 96)
        && matches!(tombstone.reason.as_str(), "removed" | "merged" | "split")
        && match tombstone.reason.as_str() {
            "removed" => tombstone.replacement_ids.is_empty(),
            "merged" => tombstone.replacement_ids.len() == 1,
            "split" => tombstone.replacement_ids.len() >= 2,
            _ => false,
        };
    if !valid_shape
        || tombstone.replacement_ids.iter().any(|id| {
            !valid_id(id, 96)
                || id == &tombstone.id
                || !station_ids.contains(id) && !tombstone_ids.contains(id)
        })
        || tombstone
            .replacement_ids
            .iter()
            .collect::<BTreeSet<_>>()
            .len()
            != tombstone.replacement_ids.len()
    {
        return Err(SharedCatalogError::InvalidInvariant(
            "tombstone replacement graph is invalid",
        ));
    }
    Ok(())
}

/// Depth-first search for a cycle in the directed tombstone replacement graph.
fn replacement_graph_has_cycle<'a>(
    id: &'a str,
    graph: &BTreeMap<&'a str, Vec<&'a str>>,
    path: &mut BTreeSet<&'a str>,
) -> bool {
    if !path.insert(id) {
        return true;
    }
    let has_cycle = graph.get(id).is_some_and(|children| {
        children
            .iter()
            .any(|child| replacement_graph_has_cycle(child, graph, path))
    });
    path.remove(id);
    has_cycle
}

/// Checks lowercase kebab-case identifiers within the requested length bound.
fn valid_id(value: &str, maximum: usize) -> bool {
    !value.is_empty()
        && value.len() <= maximum
        && !value.starts_with('-')
        && !value.ends_with('-')
        && !value.contains("--")
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// Requires non-empty trimmed lowercase values in strictly sorted order.
fn normalized_values(values: &[String]) -> bool {
    values
        .iter()
        .all(|value| !value.is_empty() && value.trim() == value && value == &value.to_lowercase())
        && values.windows(2).all(|pair| pair[0] < pair[1])
}

/// Returns whether an absent optional URL is allowed or the present URL is valid.
fn optional_url_is_valid(value: Option<&str>) -> bool {
    value.is_none_or(valid_url)
}

/// Requires a bounded credential-free HTTP(S) URL with a host and no fragment.
fn valid_url(value: &str) -> bool {
    Url::parse(value).is_ok_and(|parsed| {
        matches!(parsed.scheme(), "http" | "https")
            && parsed.host_str().is_some()
            && parsed.username().is_empty()
            && parsed.password().is_none()
            && parsed.fragment().is_none()
            && value.len() <= 2_048
    })
}
