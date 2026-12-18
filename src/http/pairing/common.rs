//! Shared guards and contract error responses for pairing HTTP handlers.

use axum::{
    http::{HeaderMap, StatusCode},
    response::Response,
};
use serde_json::json;

use super::super::{
    state::AppState,
    transport::{error_response, is_trusted_browser_request, trusted_proxy_header_matches},
};

/// Returns true when the request carries first-party browser headers and the trusted proxy secret.
pub(super) fn trusted_browser_proxy_request(state: &AppState, headers: &HeaderMap) -> bool {
    is_trusted_browser_request(headers)
        && trusted_proxy_header_matches(headers, state.trusted_proxy_token.as_deref())
}

/// Contract error for requests that did not arrive through the trusted first-party proxy.
pub(super) fn untrusted_request_response(request_id: &str) -> Response {
    error_response(
        StatusCode::FORBIDDEN,
        "untrusted_request",
        "The request must originate from the trusted first-party proxy.",
        request_id,
        json!({}),
    )
}

/// Contract error returned when the persistent account store is not configured.
pub(super) fn account_service_unavailable_response(request_id: &str) -> Response {
    error_response(
        StatusCode::SERVICE_UNAVAILABLE,
        "auth_unavailable",
        "Account service is unavailable.",
        request_id,
        json!({}),
    )
}

/// Contract error returned when pairing persistence cannot complete a request.
pub(super) fn pairing_unavailable_response(request_id: &str) -> Response {
    error_response(
        StatusCode::SERVICE_UNAVAILABLE,
        "pairing_unavailable",
        "Pairing service is temporarily unavailable.",
        request_id,
        json!({}),
    )
}

/// Contract error returned when a short code or pairing request cannot be resolved.
pub(super) fn pairing_not_found_response(request_id: &str) -> Response {
    error_response(
        StatusCode::NOT_FOUND,
        "pairing_not_found",
        "Pairing request is unavailable.",
        request_id,
        json!({}),
    )
}

/// Contract error returned when a submitted pairing proof is invalid or expired.
pub(super) fn pairing_rejected_response(request_id: &str) -> Response {
    error_response(
        StatusCode::UNAUTHORIZED,
        "pairing_rejected",
        "Pairing proof is invalid or expired.",
        request_id,
        json!({}),
    )
}
