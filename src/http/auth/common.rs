//! Shared guards, contract error responses, and ceremony helpers for auth handlers.

#![allow(clippy::result_large_err)]

use axum::{
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::Response,
};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::{
    auth::{BROWSER_SESSION_ABSOLUTE_MINUTES, NewWebAuthnChallenge, webauthn},
    persistence::PostgresAccountStore,
};

use super::super::{
    state::AppState,
    transport::{error_response, is_trusted_browser_request, trusted_proxy_header_matches},
};

/// Browser-session cookie name shared by the session and passkey endpoints.
pub(super) const BROWSER_SESSION_COOKIE: &str = "rockserver_browser";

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

/// Contract error returned when a passkey operation cannot reach persistence.
pub(super) fn authentication_unavailable_response(request_id: &str) -> Response {
    error_response(
        StatusCode::SERVICE_UNAVAILABLE,
        "auth_unavailable",
        "Authentication service is temporarily unavailable.",
        request_id,
        json!({}),
    )
}

/// Contract error returned when server-side ceremony state cannot be serialized.
pub(super) fn authentication_state_error_response(request_id: &str) -> Response {
    error_response(
        StatusCode::INTERNAL_SERVER_ERROR,
        "auth_unavailable",
        "Authentication service is temporarily unavailable.",
        request_id,
        json!({}),
    )
}

/// Contract error returned when a challenge is expired, consumed, or unknown.
pub(super) fn challenge_expired_response(request_id: &str) -> Response {
    error_response(
        StatusCode::UNAUTHORIZED,
        "challenge_rejected",
        "The passkey challenge is expired or already used.",
        request_id,
        json!({}),
    )
}

/// Contract error returned when persisted ceremony state cannot be decoded.
pub(super) fn invalid_challenge_response(request_id: &str) -> Response {
    error_response(
        StatusCode::UNAUTHORIZED,
        "challenge_rejected",
        "The passkey challenge is invalid.",
        request_id,
        json!({}),
    )
}

/// Contract error returned when challenge consumption or sign-counter rollback guards fail.
pub(super) fn challenge_replay_rejected_response(request_id: &str) -> Response {
    error_response(
        StatusCode::UNAUTHORIZED,
        "challenge_rejected",
        "The passkey challenge is expired, replayed or rolled back.",
        request_id,
        json!({}),
    )
}

/// Contract error returned when the authenticator's WebAuthn response is rejected.
pub(super) fn webauthn_rejected_response(request_id: &str) -> Response {
    error_response(
        StatusCode::UNAUTHORIZED,
        "webauthn_rejected",
        "The passkey response was rejected.",
        request_id,
        json!({}),
    )
}

/// Persists a short-lived WebAuthn challenge and maps storage failures to `Err(response)`.
pub(super) async fn persist_webauthn_challenge(
    store: &PostgresAccountStore,
    challenge: NewWebAuthnChallenge<'_>,
    request_id: &str,
) -> Result<(), Response> {
    match store
        .create_webauthn_challenge_for_minutes(challenge, 5)
        .await
    {
        Ok(true) => Ok(()),
        Ok(false) | Err(_) => Err(authentication_unavailable_response(request_id)),
    }
}

/// Loads an unconsumed WebAuthn state blob, treating missing rows and storage errors alike.
pub(super) async fn load_webauthn_challenge_state(
    store: &PostgresAccountStore,
    challenge_id: Uuid,
) -> Option<Vec<u8>> {
    store
        .load_webauthn_challenge_state(challenge_id)
        .await
        .ok()
        .flatten()
}

/// Serializes server-side ceremony state, mapping failures to the internal auth error.
pub(super) fn encode_ceremony_state<T: Serialize>(
    state: &T,
    request_id: &str,
) -> Result<Vec<u8>, Response> {
    webauthn::encode_state(state).map_err(|_| authentication_state_error_response(request_id))
}

/// Attaches the Secure, HttpOnly browser-session cookie and the no-store cache policy.
pub(super) fn attach_browser_session_cookie(response: &mut Response, session_token: &str) {
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&format!(
            "rockserver_browser={session_token}; Path=/; Max-Age={}; HttpOnly; Secure; SameSite=Lax",
            BROWSER_SESSION_ABSOLUTE_MINUTES * 60
        ))
        .expect("generated cookie is valid"),
    );
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
}
