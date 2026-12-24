//! Listening-history read API owner isolation, pagination, and response-shape tests.

use axum::http::{HeaderValue, StatusCode, header};

use super::common::*;

#[tokio::test]
async fn all_songs_are_owner_scoped_ordered_paginated_and_header_safe() {
    let store = seeded_store().await;
    let router = default_router(&store);

    let response = send(
        &router,
        browser_request(
            "/api/v1/browser/listening/songs?limit=2&offset=0",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get(header::CACHE_CONTROL),
        Some(&HeaderValue::from_static("no-store"))
    );
    let response_request_id = response
        .headers()
        .get("x-request-id")
        .cloned()
        .expect("reading response carries request id");
    let body = json_body(response).await;
    assert_eq!(body["limit"], 2);
    assert_eq!(body["offset"], 0);
    assert_eq!(body["has_more"], true);
    let items = body["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["id"], observation_id(0x1003).to_string());
    assert_eq!(items[0]["station_id"], "station-alpha");
    assert_eq!(items[0]["station_name"], "Alpha Radio");
    assert_eq!(items[0]["artist"], "Artist Alpha");
    assert_eq!(items[0]["title"], "Second Song");
    assert_eq!(items[0]["raw_title"], "Artist Alpha - Second Song");
    assert_eq!(items[0]["observed_until"], serde_json::Value::Null);
    assert_eq!(items[1]["id"], observation_id(0x1002).to_string());
    assert_eq!(items[1]["station_name"], "Beta Radio");
    assert_eq!(items[1]["artist"], serde_json::Value::Null);
    assert_eq!(items[1]["title"], serde_json::Value::Null);

    let serialized = body.to_string();
    for forbidden in [
        owner_a().to_string(),
        owner_b().to_string(),
        "user_id".into(),
        "device_id".into(),
        "session_id".into(),
        "stream_url".into(),
        "Foreign Artist".into(),
        "Secret Title".into(),
        "station-secret".into(),
        COOKIE_A.to_string(),
        PROXY_TOKEN.to_string(),
    ] {
        assert!(
            !serialized.contains(&forbidden),
            "response leaked `{forbidden}`: {serialized}"
        );
    }

    let second = send(
        &router,
        browser_request(
            "/api/v1/browser/listening/songs?limit=2&offset=2",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    assert_eq!(second.status(), StatusCode::OK);
    let second_body = json_body(second).await;
    assert_eq!(second_body["has_more"], false);
    let second_items = second_body["items"].as_array().unwrap();
    assert_eq!(second_items.len(), 1);
    assert_eq!(second_items[0]["id"], observation_id(0x1001).to_string());
    assert_eq!(second_items[0]["station_name"], "Alpha Radio");

    // A different signed-in owner sees only their own rows.
    let other = send(
        &router,
        browser_request(
            "/api/v1/browser/listening/songs?limit=20&offset=0",
            Some(COOKIE_B),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    assert_eq!(other.status(), StatusCode::OK);
    let other_body = json_body(other).await;
    let other_serialized = other_body.to_string();
    assert_eq!(other_body["items"].as_array().unwrap().len(), 1);
    assert_eq!(other_body["items"][0]["station_id"], "station-secret");
    assert_eq!(
        other_body["items"][0]["raw_title"],
        "Foreign Artist - Secret Title"
    );
    assert_eq!(
        other_body["items"][0]["station_name"],
        serde_json::Value::Null,
        "missing catalog station name stays null"
    );
    for foreign in [
        "station-alpha",
        "Alpha Radio",
        "Second Song",
        "First Song",
        &owner_a().to_string(),
    ] {
        assert!(
            !other_serialized.contains(foreign),
            "other owner leaked {foreign}"
        );
    }
    assert!(!response_request_id.to_str().unwrap().is_empty());
}

#[tokio::test]
async fn station_songs_filter_and_stage_page_accumulation_semantics() {
    let store = seeded_store().await;
    let router = default_router(&store);

    let stations_response = send(
        &router,
        browser_request(
            "/api/v1/browser/listening/stations?limit=1&offset=0",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    assert_eq!(stations_response.status(), StatusCode::OK);
    assert_eq!(
        stations_response.headers().get(header::CACHE_CONTROL),
        Some(&HeaderValue::from_static("no-store"))
    );
    let stations_body = json_body(stations_response).await;
    assert_eq!(stations_body["limit"], 1);
    assert_eq!(stations_body["offset"], 0);
    assert_eq!(stations_body["has_more"], true);
    let station_items = stations_body["items"].as_array().unwrap();
    assert_eq!(station_items.len(), 1);
    assert_eq!(station_items[0]["station_id"], "station-alpha");
    assert_eq!(station_items[0]["station_name"], "Alpha Radio");
    assert!(station_items[0]["last_observed_at"].as_str().is_some());

    let second_stations = send(
        &router,
        browser_request(
            "/api/v1/browser/listening/stations?limit=1&offset=1",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    let second_body = json_body(second_stations).await;
    assert_eq!(second_body["has_more"], false);
    assert_eq!(second_body["items"][0]["station_id"], "station-beta");
    assert_eq!(second_body["items"][0]["station_name"], "Beta Radio");

    let station_songs = send(
        &router,
        browser_request(
            "/api/v1/browser/listening/songs?station_id=station-alpha&limit=20&offset=0",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    assert_eq!(station_songs.status(), StatusCode::OK);
    let station_songs_body = json_body(station_songs).await;
    let ids: Vec<String> = station_songs_body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        ids,
        vec![
            observation_id(0x1003).to_string(),
            observation_id(0x1001).to_string()
        ]
    );
    assert_eq!(station_songs_body["has_more"], false);

    // Covers the second owner's stations independently.
    let other_stations = send(
        &router,
        browser_request(
            "/api/v1/browser/listening/stations",
            Some(COOKIE_B),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    let other_body = json_body(other_stations).await;
    assert_eq!(other_body["items"].as_array().unwrap().len(), 1);
    assert_eq!(other_body["items"][0]["station_id"], "station-secret");
    assert_eq!(
        other_body["items"][0]["station_name"],
        serde_json::Value::Null
    );
}
