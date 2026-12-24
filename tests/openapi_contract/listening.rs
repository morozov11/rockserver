//! Contract checks for owner-scoped browser listening-history read endpoints.

use serde_json::{Value, json};
use serde_yaml::Value as YamlValue;

use super::common::{OPENAPI, assert_component_invalid, assert_component_valid};

fn document() -> Value {
    let yaml: YamlValue = serde_yaml::from_str(OPENAPI).expect("OpenAPI YAML must parse");
    serde_json::to_value(yaml).expect("OpenAPI must convert to JSON")
}

#[test]
fn listening_read_paths_are_implemented_browser_only_and_paginated() {
    let document = document();
    for (path, operation_id, schema_ref) in [
        (
            "/api/v1/browser/listening/stations",
            "listBrowserListeningStations",
            "#/components/schemas/ListeningStationsPage",
        ),
        (
            "/api/v1/browser/listening/songs",
            "listBrowserListeningSongs",
            "#/components/schemas/ListeningSongsPage",
        ),
    ] {
        let get = &document["paths"][path]["get"];
        assert_eq!(get["operationId"], operation_id);
        assert_eq!(get["x-rockserver-status"], "implemented");
        let security = get["security"].as_array().unwrap();
        assert_eq!(security.len(), 1);
        assert!(security[0].get("RockserverBrowserCookie").is_some());
        for status in ["200", "400", "401", "403", "503"] {
            assert!(
                get["responses"].get(status).is_some(),
                "{path} must document {status}"
            );
        }
        assert_eq!(
            get["responses"]["200"]["headers"]["Cache-Control"]["schema"]["example"],
            "no-store"
        );
        assert_eq!(
            get["responses"]["200"]["content"]["application/json"]["schema"]["$ref"],
            schema_ref
        );
        let parameters = get["parameters"].as_array().unwrap();
        let limit = parameters
            .iter()
            .find(|parameter| parameter["name"] == "limit")
            .unwrap();
        assert_eq!(limit["schema"]["minimum"], 1);
        assert_eq!(limit["schema"]["maximum"], 50);
        assert_eq!(limit["schema"]["default"], 20);
        let offset = parameters
            .iter()
            .find(|parameter| parameter["name"] == "offset")
            .unwrap();
        assert_eq!(offset["schema"]["minimum"], 0);
        assert_eq!(offset["schema"]["maximum"], 10000);
        assert_eq!(offset["schema"]["default"], 0);
        for forbidden in ["user_id", "device_id", "session_id"] {
            assert!(
                parameters
                    .iter()
                    .all(|parameter| parameter["name"] != forbidden),
                "{path} must not accept {forbidden}"
            );
        }
    }

    let songs = &document["paths"]["/api/v1/browser/listening/songs"]["get"];
    let station_id = songs["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|parameter| parameter["name"] == "station_id")
        .expect("songs must accept optional station_id");
    assert_eq!(station_id["required"], false);
    assert_eq!(station_id["schema"]["minLength"], 1);
    assert_eq!(station_id["schema"]["maxLength"], 256);
    let stations = &document["paths"]["/api/v1/browser/listening/stations"]["get"];
    assert!(
        stations["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .all(|parameter| parameter["name"] != "station_id")
    );
}

#[test]
fn listening_page_schemas_accept_owner_pages_and_reject_identity_fields() {
    let document = document();
    let stations_page = json!({
        "items": [{
            "station_id": "station-rock",
            "station_name": "Rock Radio",
            "last_observed_at": "2026-12-24T12:00:00Z"
        }, {
            "station_id": "station-null",
            "station_name": null,
            "last_observed_at": "2026-12-24T11:00:00Z"
        }],
        "limit": 20,
        "offset": 0,
        "has_more": true
    });
    assert_component_valid(&document, "ListeningStationsPage", &stations_page);
    let mut stations_extra = stations_page.clone();
    stations_extra["items"][0]["user_id"] = json!("00000000-0000-0000-0000-000000000001");
    assert_component_invalid(
        &document,
        "ListeningStationsPage",
        &stations_extra,
        "stations pages must not expose owner identifiers",
    );

    let songs_page = json!({
        "items": [{
            "id": "00000000-0000-0000-0000-000000000010",
            "station_id": "station-rock",
            "station_name": "Rock Radio",
            "raw_title": "Artist - Title",
            "artist": "Artist",
            "title": "Title",
            "observed_from": "2026-12-24T12:00:00Z",
            "observed_until": null
        }, {
            "id": "00000000-0000-0000-0000-000000000011",
            "station_id": "station-other",
            "station_name": null,
            "raw_title": "Raw title only",
            "artist": null,
            "title": null,
            "observed_from": "2026-12-24T11:00:00Z",
            "observed_until": "2026-12-24T11:02:00Z"
        }],
        "limit": 20,
        "offset": 0,
        "has_more": false
    });
    assert_component_valid(&document, "ListeningSongsPage", &songs_page);

    let mut songs_extra = songs_page.clone();
    songs_extra["items"][0]["stream_url"] = json!("https://example.invalid/stream");
    assert_component_invalid(
        &document,
        "ListeningSongsPage",
        &songs_extra,
        "song pages must not expose stream URLs or unknown fields",
    );

    let mut bad_limit = songs_page.clone();
    bad_limit["limit"] = json!(51);
    assert_component_invalid(
        &document,
        "ListeningSongsPage",
        &bad_limit,
        "page limit is bounded to 50",
    );
}
