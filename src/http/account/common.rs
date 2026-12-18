//! Shared account HTTP request-boundary checks and error responses.

use axum::{
    http::{HeaderMap, StatusCode},
    response::Response,
};
use serde_json::json;

use super::super::{
    state::AppState,
    transport::{error_response, is_trusted_browser_request, trusted_proxy_header_matches},
};

/// Returns whether the request carries the trusted first-party proxy's matching header.
pub(super) fn trusted_proxy_headers(state: &AppState, headers: &HeaderMap) -> bool {
    trusted_proxy_header_matches(headers, state.trusted_proxy_token.as_deref())
}

/// Returns whether a state-changing browser request has first-party origin and proxy proofs.
pub(super) fn trusted_browser_mutation_origin(state: &AppState, headers: &HeaderMap) -> bool {
    is_trusted_browser_request(headers) && trusted_proxy_headers(state, headers)
}

/// Extracts the bounded CSRF header value used by browser mutation proofs.
pub(super) fn valid_csrf_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get("x-csrf-token")
        .and_then(|value| value.to_str().ok())
        .filter(|value| !value.is_empty() && value.len() <= 256)
}

/// Builds the error returned for requests without trusted first-party proxy provenance.
pub(super) fn untrusted_request(request_id: &str) -> Response {
    error_response(
        StatusCode::FORBIDDEN,
        "untrusted_request",
        "The request must originate from the trusted first-party proxy.",
        request_id,
        json!({}),
    )
}

/// Builds the error returned when a browser session cookie is missing or no longer valid.
pub(super) fn browser_authentication_required(request_id: &str) -> Response {
    error_response(
        StatusCode::UNAUTHORIZED,
        "authentication_required",
        "A browser session is required.",
        request_id,
        json!({}),
    )
}

/// Builds the error returned when a browser mutation lacks a valid CSRF proof.
pub(super) fn csrf_failed(request_id: &str) -> Response {
    error_response(
        StatusCode::FORBIDDEN,
        "csrf_failed",
        "A valid CSRF token is required.",
        request_id,
        json!({}),
    )
}

/// Builds the error returned when the account persistence service is unavailable.
pub(super) fn account_service_unavailable(request_id: &str) -> Response {
    error_response(
        StatusCode::SERVICE_UNAVAILABLE,
        "auth_unavailable",
        "Account service is unavailable.",
        request_id,
        json!({}),
    )
}

/// Builds the error returned when a device is absent or not owned by the caller.
pub(super) fn device_not_found(request_id: &str) -> Response {
    error_response(
        StatusCode::NOT_FOUND,
        "device_not_found",
        "Device is unavailable.",
        request_id,
        json!({}),
    )
}
