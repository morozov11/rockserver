//! Recording setting PUT endpoint auth, CSRF and strict JSON body tests.

use std::sync::Arc;

use axum::{Router, http::StatusCode};
use rockserver::{
    auth::BrowserSessionResolver,
    http::{RecordingBridgeHub, RouterBuilder},
    recording::{InMemoryRecordingStore, RecordingStore},
};

use super::{
    common::*,
    fake::{FakeBrowserResolver, resolver},
};

const PATH: &str = "/api/v1/browser/home-assistant/recording";

fn settings_router(
    store: Arc<InMemoryRecordingStore>,
    resolver: Arc<dyn BrowserSessionResolver>,
) -> Router {
    let store: Arc<dyn RecordingStore> = store;
    build_router(Some(store), None, RecordingBridgeHub::default(), resolver)
}

#[tokio::test]
async fn put_requires_trusted_origin_proxy_cookie_and_csrf() {
    let store = seeded_store().await;
    let router = settings_router(store.clone(), resolver());
    let valid_body = r#"{"enabled":true}"#;

    let response = send(
        &router,
        SignedRequest::put(PATH, valid_body).origin(None).build(),
    )
    .await;
    expect_error(response, StatusCode::FORBIDDEN, "untrusted_request").await;

    let response = send(
        &router,
        SignedRequest::put(PATH, valid_body)
            .origin(Some("https://evil.example"))
            .build(),
    )
    .await;
    expect_error(response, StatusCode::FORBIDDEN, "untrusted_request").await;

    let response = send(
        &router,
        SignedRequest::put(PATH, valid_body)
            .forwarded_proto(None)
            .build(),
    )
    .await;
    expect_error(response, StatusCode::FORBIDDEN, "untrusted_request").await;

    let response = send(
        &router,
        SignedRequest::put(PATH, valid_body)
            .forwarded_proto(Some("http"))
            .build(),
    )
    .await;
    expect_error(response, StatusCode::FORBIDDEN, "untrusted_request").await;

    let response = send(
        &router,
        SignedRequest::put(PATH, valid_body).proxy(None).build(),
    )
    .await;
    expect_error(response, StatusCode::FORBIDDEN, "untrusted_request").await;

    let response = send(
        &router,
        SignedRequest::put(PATH, valid_body)
            .proxy(Some("wrong-proxy"))
            .build(),
    )
    .await;
    expect_error(response, StatusCode::FORBIDDEN, "untrusted_request").await;

    let response = send(
        &router,
        SignedRequest::put(PATH, valid_body).cookie(None).build(),
    )
    .await;
    expect_error(
        response,
        StatusCode::UNAUTHORIZED,
        "authentication_required",
    )
    .await;

    let response = send(
        &router,
        SignedRequest::put(PATH, valid_body).csrf(None).build(),
    )
    .await;
    expect_error(response, StatusCode::FORBIDDEN, "csrf_failed").await;

    let response = send(
        &router,
        SignedRequest::put(PATH, valid_body).csrf(Some("")).build(),
    )
    .await;
    expect_error(response, StatusCode::FORBIDDEN, "csrf_failed").await;

    let long_csrf = "c".repeat(257);
    let response = send(
        &router,
        SignedRequest::put(PATH, valid_body)
            .csrf(Some(&long_csrf))
            .build(),
    )
    .await;
    expect_error(response, StatusCode::FORBIDDEN, "csrf_failed").await;

    // A mismatched CSRF value fails the combined session lookup like existing mutations.
    let response = send(
        &router,
        SignedRequest::put(PATH, valid_body)
            .csrf(Some("wrong-csrf-token"))
            .build(),
    )
    .await;
    expect_error(
        response,
        StatusCode::UNAUTHORIZED,
        "authentication_required",
    )
    .await;

    let response = send(
        &router,
        SignedRequest::put(PATH, valid_body)
            .cookie(Some("unknown-browser-cookie"))
            .build(),
    )
    .await;
    expect_error(
        response,
        StatusCode::UNAUTHORIZED,
        "authentication_required",
    )
    .await;

    let failing_resolver = Arc::new(FakeBrowserResolver {
        fail_reads: false,
        fail_mutations: true,
    });
    let failing: Arc<dyn BrowserSessionResolver> = failing_resolver;
    let failing_router = settings_router(store.clone(), failing);
    let response = send(
        &failing_router,
        SignedRequest::put(PATH, valid_body).build(),
    )
    .await;
    expect_error(
        response,
        StatusCode::SERVICE_UNAVAILABLE,
        "auth_unavailable",
    )
    .await;

    let store_dyn: Arc<dyn RecordingStore> = store.clone();
    let unconfigured = RouterBuilder::new()
        .with_trusted_proxy_token(PROXY_TOKEN)
        .with_recording_store(store_dyn)
        .build();
    let response = send(&unconfigured, SignedRequest::put(PATH, valid_body).build()).await;
    expect_error(
        response,
        StatusCode::SERVICE_UNAVAILABLE,
        "auth_unavailable",
    )
    .await;

    assert!(
        !store.record_tracks_enabled(OWNER_A).await.unwrap(),
        "rejected mutations must not change the setting"
    );
}

#[tokio::test]
async fn put_accepts_only_a_strict_bounded_enabled_boolean_body() {
    let store = seeded_store().await;
    let router = settings_router(store.clone(), resolver());

    let invalid_bodies = [
        "{}",
        "[]",
        "true",
        "null",
        r#"{"enabled":"true"}"#,
        r#"{"enabled":1}"#,
        r#"{"enabled":null}"#,
        r#"{"enabled":true,"extra":1}"#,
        r#"{"enabled":true,"enabled":false}"#,
        "{",
        "",
    ];
    for body in invalid_bodies {
        let response = send(&router, SignedRequest::put(PATH, body).build()).await;
        let payload = expect_error(response, StatusCode::BAD_REQUEST, "malformed_request").await;
        assert!(
            payload["details"].is_object(),
            "invalid body must carry an object details field: {body}"
        );
    }

    for content_type in [
        None,
        Some("text/plain"),
        Some("application/jsonx"),
        Some("application/json-patch+json"),
        Some("application/json, text/plain"),
    ] {
        let response = send(
            &router,
            SignedRequest::put(PATH, r#"{"enabled":true}"#)
                .content_type(content_type)
                .build(),
        )
        .await;
        expect_error(response, StatusCode::BAD_REQUEST, "malformed_request").await;
    }

    let oversized = format!(r#"{{"enabled":true,"padding":"{}"}}"#, "p".repeat(17_000));
    let response = send(&router, SignedRequest::put(PATH, &oversized).build()).await;
    expect_error(response, StatusCode::PAYLOAD_TOO_LARGE, "request_too_large").await;

    assert!(
        !store.record_tracks_enabled(OWNER_A).await.unwrap(),
        "invalid bodies must not change the setting"
    );

    for (body, content_type) in [
        (r#" {"enabled":true} "#, "application/json ; charset=utf-8"),
        (r#"{"enabled":false}"#, "application/json; charset=utf-8"),
        (r#"{"enabled":true}"#, "Application/JSON"),
    ] {
        let response = send(
            &router,
            SignedRequest::put(PATH, body)
                .content_type(Some(content_type))
                .build(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        assert_eq!(response.headers().get("cache-control").unwrap(), "no-store");
        assert_eq!(response.headers().get("x-request-id").unwrap(), REQUEST_ID);
        assert!(body_bytes(response).await.is_empty());
    }
    assert!(store.record_tracks_enabled(OWNER_A).await.unwrap());
}
