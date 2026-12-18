//! Unit tests for Radio Browser configuration, DTO mapping, and HTTP pagination.

use std::sync::{Arc, Mutex};

use axum::{
    Router,
    extract::State,
    http::{HeaderMap, StatusCode, Uri},
    response::IntoResponse,
    routing::get,
};
use serde_json::json;

use super::mapping::{RadioBrowserStationDto, normalized_language};
use super::{
    BASE_URL_ENV, MAX_PAGES_ENV, PAGE_SIZE_ENV, RadioBrowserClient, RadioBrowserConfig,
    USER_AGENT_ENV,
};
use crate::catalog::{CatalogImportProvider, ImportedStation};

#[test]
fn dto_mapping_is_normalized_bounded_and_deterministic() {
    let payload = json!({
        "stationuuid": "01234567-89AB-CDEF-0123-456789ABCDEF",
        "name": "  Test   Radio  ",
        "url_resolved": "https://stream.example.com/live#fragment",
        "homepage": "ftp://invalid.example.com",
        "favicon": "https://icons.example.com/test.png",
        "tags": " Rock, jazz,rock,  Classic   Rock ",
        "countrycode": "us",
        "languagecodes": "EN,eng",
        "codec": " mp3 ",
        "bitrate": 128,
        "lastcheckok": 1
    });
    let first = ImportedStation::try_from(
        serde_json::from_value::<RadioBrowserStationDto>(payload.clone()).unwrap(),
    )
    .unwrap();
    let second = ImportedStation::try_from(
        serde_json::from_value::<RadioBrowserStationDto>(payload).unwrap(),
    )
    .unwrap();

    assert_eq!(first, second);
    assert_eq!(first.id, "rb-01234567-89ab-cdef-0123-456789abcdef");
    assert_eq!(first.name, "Test Radio");
    assert_eq!(
        first.streams[0].stream_url,
        "https://stream.example.com/live"
    );
    assert_eq!(first.homepage_url, None);
    assert_eq!(
        first.favicon_source_url.as_deref(),
        Some("https://icons.example.com/test.png")
    );
    assert_eq!(first.tags, ["classic rock", "jazz", "rock"]);
    assert_eq!(first.language.as_deref(), Some("en"));
    assert_eq!(first.country_code.as_deref(), Some("US"));
    assert_eq!(first.streams[0].codec.as_deref(), Some("MP3"));
    assert_eq!(first.streams[0].bitrate_kbps, Some(128));
}

#[test]
fn language_normalization_prefers_iso_639_1_then_falls_back_to_first_three_letter_code() {
    assert_eq!(normalized_language("yue,zh").as_deref(), Some("zh"));
    assert_eq!(normalized_language("EN,eng").as_deref(), Some("en"));
    assert_eq!(normalized_language("yue,zho").as_deref(), Some("yue"));
}

#[test]
fn invalid_or_unplayable_records_are_skipped() {
    let base = json!({
        "stationuuid": "01234567-89ab-cdef-0123-456789abcdef",
        "name": "Station",
        "url_resolved": "https://stream.example.com/live",
        "lastcheckok": 1
    });
    let mutations = [
        ("lastcheckok", json!(0)),
        ("stationuuid", json!("not-a-uuid")),
        ("name", json!("  ")),
        ("url_resolved", json!("file:///tmp/not-a-stream")),
    ];

    for (field, value) in mutations {
        let mut payload = base.clone();
        payload[field] = value;
        let dto = serde_json::from_value::<RadioBrowserStationDto>(payload).unwrap();
        assert!(ImportedStation::try_from(dto).is_err(), "{field}");
    }
}

#[test]
fn configuration_defaults_and_bounds_are_enforced() {
    let defaults = RadioBrowserConfig::from_lookup(|_| None).unwrap();
    assert_eq!(defaults.limits.page_size, 100);
    assert_eq!(defaults.limits.max_pages, 10);
    assert_eq!(defaults.user_agent, "RockServer/0.1.0");

    let error =
        RadioBrowserConfig::from_lookup(|name| (name == PAGE_SIZE_ENV).then(|| "501".to_owned()))
            .unwrap_err();
    assert!(error.safe_summary().contains(PAGE_SIZE_ENV));

    let error = RadioBrowserConfig::from_lookup(|name| match name {
        BASE_URL_ENV => Some("https://user:secret@example.com".to_owned()),
        MAX_PAGES_ENV => Some("2".to_owned()),
        _ => None,
    })
    .unwrap_err();
    assert!(error.safe_summary().contains(BASE_URL_ENV));
}

#[tokio::test]
async fn client_sends_user_agent_and_bounded_pagination_parameters() {
    let response = json!([{
        "stationuuid": "01234567-89ab-cdef-0123-456789abcdef",
        "name": "Mock Radio",
        "url_resolved": "https://stream.example.com/live",
        "tags": "rock",
        "countrycode": "US",
        "languagecodes": "en",
        "codec": "MP3",
        "bitrate": 128,
        "lastcheckok": 1
    }])
    .to_string();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let (base_url, server) = start_mock(StatusCode::OK, response, requests.clone()).await;
    let config = RadioBrowserConfig::from_lookup(|name| match name {
        BASE_URL_ENV => Some(base_url.clone()),
        USER_AGENT_ENV => Some("RockServer-Test/1.0".to_owned()),
        _ => None,
    })
    .unwrap();
    let client = RadioBrowserClient::new(&config).unwrap();

    let page = client.fetch_page(20, 10).await.unwrap();
    server.abort();

    assert_eq!(page.fetched, 1);
    assert_eq!(page.stations.len(), 1);
    let request = &requests.lock().unwrap()[0];
    assert_eq!(request.0, "RockServer-Test/1.0");
    assert!(request.1.starts_with("/json/stations/search?"));
    for parameter in [
        "hidebroken=true",
        "order=name",
        "reverse=false",
        "offset=20",
        "limit=10",
    ] {
        assert!(request.1.contains(parameter), "missing {parameter}");
    }
}

#[tokio::test]
async fn client_returns_a_sanitized_error_for_http_failure() {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let (base_url, server) = start_mock(
        StatusCode::SERVICE_UNAVAILABLE,
        "secret body".to_owned(),
        requests,
    )
    .await;
    let config =
        RadioBrowserConfig::from_lookup(|name| (name == BASE_URL_ENV).then(|| base_url.clone()))
            .unwrap();
    let client = RadioBrowserClient::new(&config).unwrap();

    let error = client.fetch_page(0, 1).await.unwrap_err();
    server.abort();

    assert_eq!(error.safe_summary(), "Radio Browser returned HTTP 503");
    assert!(!error.safe_summary().contains("secret"));
}

#[derive(Clone)]
struct MockState {
    status: StatusCode,
    body: String,
    requests: Arc<Mutex<Vec<(String, String)>>>,
}

async fn start_mock(
    status: StatusCode,
    body: String,
    requests: Arc<Mutex<Vec<(String, String)>>>,
) -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let app = Router::new()
        .route("/json/stations/search", get(mock_handler))
        .with_state(MockState {
            status,
            body,
            requests,
        });
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (format!("http://{address}"), server)
}

async fn mock_handler(
    State(state): State<MockState>,
    headers: HeaderMap,
    uri: Uri,
) -> impl IntoResponse {
    let user_agent = headers
        .get("user-agent")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    state
        .requests
        .lock()
        .unwrap()
        .push((user_agent, uri.to_string()));
    (state.status, state.body)
}
