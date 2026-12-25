//! Owner-scoped recording list API: fields, pagination, filters, isolation and headers.

use std::sync::Arc;

use axum::http::{StatusCode, header};
use rockserver::{
    http::RecordingBridgeHub,
    recording::{InMemoryRecordingStore, RecordingStore},
};

use super::{common::*, fake::resolver};

fn list_router(store: Arc<InMemoryRecordingStore>) -> axum::Router {
    let store: Arc<dyn RecordingStore> = store;
    build_router(Some(store), None, RecordingBridgeHub::default(), resolver())
}

#[tokio::test]
async fn list_returns_exact_fields_owner_rows_pagination_and_headers() {
    let store = seeded_store().await;
    let router = list_router(store);

    let first = send(
        &router,
        browser_get(
            "/api/v1/browser/recordings?limit=2&offset=0",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    assert_eq!(first.status(), StatusCode::OK);
    assert_eq!(
        first.headers().get(header::CACHE_CONTROL),
        Some(&header::HeaderValue::from_static("no-store"))
    );
    assert_eq!(
        first
            .headers()
            .get("x-request-id")
            .unwrap()
            .to_str()
            .unwrap(),
        REQUEST_ID
    );
    let body = json_body(first).await;
    assert_eq!(body["limit"], 2);
    assert_eq!(body["offset"], 0);
    assert_eq!(body["has_more"], true);
    let items = body["recordings"].as_array().unwrap();
    assert_eq!(items.len(), 2);

    assert_eq!(
        items[0],
        serde_json::json!({
            "id": REC_LATE.to_string(),
            "station_id": "station-alpha",
            "station_name": "Alpha Radio",
            "raw_title": "Late Artist - Late Song",
            "artist": "Late Artist",
            "title": "Late Song",
            "storage_mode": "passthrough",
            "source_codec": "mp3",
            "format": "mp3",
            "mime": "audio/mpeg",
            "bitrate_bps": 128000,
            "recorded_at": rfc3339(at(300)),
            "duration_ms": 61000,
            "byte_size": 976000,
            "relative_path": "recordings/station-alpha/late.mp3"
        })
    );
    assert_eq!(
        items[1],
        serde_json::json!({
            "id": REC_MIDDLE.to_string(),
            "station_id": "station-missing",
            "station_name": null,
            "raw_title": "Middle Raw Title",
            "artist": null,
            "title": null,
            "storage_mode": "passthrough",
            "source_codec": "aac",
            "format": "aac",
            "mime": "audio/aac",
            "bitrate_bps": 96000,
            "recorded_at": rfc3339(at(200)),
            "duration_ms": 32000,
            "byte_size": 512000,
            "relative_path": "recordings/station-missing/middle.aac"
        })
    );
    assert_eq!(items[0].as_object().unwrap().len(), 15);
    assert_eq!(items[1].as_object().unwrap().len(), 15);

    let serialized = body.to_string();
    for forbidden in forbidden_fragments().into_iter().chain([
        "Foreign Artist".to_owned(),
        "Foreign Title".to_owned(),
        "Secret Radio".to_owned(),
        "station-secret".to_owned(),
        "ended_at".to_owned(),
        "created_at".to_owned(),
        "output_format".to_owned(),
    ]) {
        assert!(
            !serialized.contains(&forbidden),
            "response leaked `{forbidden}`: {serialized}"
        );
    }

    let second = send(
        &router,
        browser_get(
            "/api/v1/browser/recordings?limit=2&offset=2",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    assert_eq!(second.status(), StatusCode::OK);
    let second_body = json_body(second).await;
    assert_eq!(second_body["has_more"], false);
    let remaining = second_body["recordings"].as_array().unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0]["id"], REC_EARLY.to_string());
    assert_eq!(remaining[0]["storage_mode"], "ogg_transcode");
    assert_eq!(remaining[0]["source_codec"], "opus");
    assert_eq!(remaining[0]["format"], "mp3");
    assert_eq!(remaining[0]["mime"], "audio/mpeg");
    assert_eq!(remaining[0]["bitrate_bps"], 192000);
    assert_eq!(remaining[0]["station_name"], "Alpha Radio");

    let defaults = send(
        &router,
        browser_get(
            "/api/v1/browser/recordings",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    assert_eq!(defaults.status(), StatusCode::OK);
    let defaults_body = json_body(defaults).await;
    assert_eq!(defaults_body["limit"], 20);
    assert_eq!(defaults_body["offset"], 0);
    assert_eq!(defaults_body["has_more"], false);
    assert_eq!(defaults_body["recordings"].as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn list_filters_by_station_isolates_owners_and_handles_empty_pages() {
    let store = seeded_store().await;
    let router = list_router(store);

    let filtered = send(
        &router,
        browser_get(
            "/api/v1/browser/recordings?station_id=station-alpha&limit=20&offset=0",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    assert_eq!(filtered.status(), StatusCode::OK);
    let filtered_body = json_body(filtered).await;
    let ids: Vec<&str> = filtered_body["recordings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec![REC_LATE.to_string(), REC_EARLY.to_string()]);
    assert_eq!(filtered_body["has_more"], false);

    let missing_name = send(
        &router,
        browser_get(
            "/api/v1/browser/recordings?station_id=station-missing",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    assert_eq!(missing_name.status(), StatusCode::OK);
    let missing_body = json_body(missing_name).await;
    assert_eq!(missing_body["recordings"].as_array().unwrap().len(), 1);
    assert_eq!(missing_body["recordings"][0]["id"], REC_MIDDLE.to_string());
    assert_eq!(
        missing_body["recordings"][0]["station_name"],
        serde_json::Value::Null
    );

    let unknown_station = send(
        &router,
        browser_get(
            "/api/v1/browser/recordings?station_id=unknown-station",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    assert_eq!(unknown_station.status(), StatusCode::OK);
    assert_eq!(
        json_body(unknown_station).await["recordings"],
        serde_json::json!([])
    );

    let other_owner = send(
        &router,
        browser_get(
            "/api/v1/browser/recordings?limit=50&offset=0",
            Some(COOKIE_B),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    assert_eq!(other_owner.status(), StatusCode::OK);
    let other_body = json_body(other_owner).await;
    let other_items = other_body["recordings"].as_array().unwrap();
    assert_eq!(other_items.len(), 1);
    assert_eq!(other_items[0]["id"], REC_FOREIGN.to_string());
    assert_eq!(other_items[0]["station_id"], "station-secret");
    assert_eq!(other_items[0]["station_name"], "Secret Radio");
    assert_eq!(
        other_items[0]["raw_title"],
        "Foreign Artist - Foreign Title"
    );
    let other_serialized = other_body.to_string();
    for foreign in [
        "station-alpha",
        "station-missing",
        "Alpha Radio",
        "Late Song",
        "Early Song",
        "Middle Raw Title",
        &OWNER_A.to_string(),
        &OWNER_B.to_string(),
    ] {
        assert!(
            !other_serialized.contains(foreign),
            "owner B response leaked `{foreign}`"
        );
    }

    let out_of_range = send(
        &router,
        browser_get(
            "/api/v1/browser/recordings?limit=50&offset=10000",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    assert_eq!(out_of_range.status(), StatusCode::OK);
    let out_body = json_body(out_of_range).await;
    assert_eq!(out_body["recordings"], serde_json::json!([]));
    assert_eq!(out_body["limit"], 50);
    assert_eq!(out_body["offset"], 10000);
    assert_eq!(out_body["has_more"], false);

    let empty_store: Arc<dyn RecordingStore> = Arc::new(InMemoryRecordingStore::new());
    let empty_router = build_router(
        Some(empty_store),
        None,
        RecordingBridgeHub::default(),
        resolver(),
    );
    let empty = send(
        &empty_router,
        browser_get(
            "/api/v1/browser/recordings",
            Some(COOKIE_A),
            Some(PROXY_TOKEN),
        ),
    )
    .await;
    assert_eq!(empty.status(), StatusCode::OK);
    let empty_body = json_body(empty).await;
    assert_eq!(empty_body["recordings"], serde_json::json!([]));
    assert_eq!(empty_body["has_more"], false);
}
