//! Discoverable passkey authentication option and verification HTTP handlers.

#![allow(clippy::result_large_err)]

use axum::{
    Json,
    extract::State,
    http::HeaderMap,
    response::{IntoResponse, Response},
};
use passkey_auth::{AuthenticationResponse, CredentialId};
use serde_json::json;
use uuid::Uuid;

use crate::{
    auth::{NewBrowserSession, NewWebAuthnChallenge, WebAuthnCeremony, webauthn},
    persistence::PostgresAccountStore,
};

use super::super::{
    state::AppState,
    transport::{request_id, token_hash, with_request_id},
};
use super::{
    AuthenticationVerifyDto,
    common::{
        account_service_unavailable_response, attach_browser_session_cookie,
        authentication_unavailable_response, challenge_expired_response,
        challenge_replay_rejected_response, encode_ceremony_state, invalid_challenge_response,
        load_webauthn_challenge_state, persist_webauthn_challenge, trusted_browser_proxy_request,
        untrusted_request_response, webauthn_rejected_response,
    },
    dto::AuthenticationOptionsResponseDto,
};

/// Starts a discoverable authentication ceremony without requiring an account identifier.
pub(in crate::http::endpoints) async fn authentication_options(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    let request_id = request_id(&headers);
    if !trusted_browser_proxy_request(&state, &headers) {
        return untrusted_request_response(&request_id);
    }
    let Some(store) = state.account_store.as_ref() else {
        return account_service_unavailable_response(&request_id);
    };
    let (options, state_blob) = webauthn::start_authentication();
    let encoded = match encode_ceremony_state(&state_blob, &request_id) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let challenge_id = Uuid::new_v4();
    let challenge_hash = token_hash(&state_blob.state.challenge.to_b64url());
    let challenge = NewWebAuthnChallenge {
        challenge_id,
        challenge_hash: &challenge_hash,
        state_blob: &encoded,
        ceremony: WebAuthnCeremony::Authentication,
        rp_id: webauthn::RP_ID,
        origin: webauthn::ORIGIN,
        expires_at_rfc3339: "unused: database clock",
        user_id: None,
        browser_session_id: None,
        pairing_request_id: None,
    };
    if let Err(response) = persist_webauthn_challenge(store, challenge, &request_id).await {
        return response;
    }
    with_request_id(
        Json(AuthenticationOptionsResponseDto {
            challenge_id,
            options,
        })
        .into_response(),
        &request_id,
    )
}

/// Verifies a passkey assertion, applies the rollback guard and issues a browser session cookie.
pub(in crate::http::endpoints) async fn authentication_verify(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<AuthenticationVerifyDto>,
) -> Response {
    let request_id = request_id(&headers);
    if !trusted_browser_proxy_request(&state, &headers) {
        return untrusted_request_response(&request_id);
    }
    let Some(store) = state.account_store.clone() else {
        return account_service_unavailable_response(&request_id);
    };
    let Some(encoded) = load_webauthn_challenge_state(&store, payload.challenge_id).await else {
        return challenge_expired_response(&request_id);
    };
    let state_blob: webauthn::AuthenticationStateContext = match webauthn::decode_state(&encoded) {
        Ok(value) => value,
        Err(_) => return invalid_challenge_response(&request_id),
    };
    let user_id = match resolve_assertion_user(&state_blob, &payload.response, &request_id) {
        Ok(user_id) => user_id,
        Err(response) => return response,
    };
    if let Err(response) =
        verify_and_consume_assertion(&store, &state_blob, user_id, &payload, &request_id).await
    {
        return response;
    }
    let session_token = Uuid::new_v4().simple().to_string();
    let csrf_token = Uuid::new_v4().simple().to_string();
    let session = NewBrowserSession {
        session_id: Uuid::new_v4(),
        user_id,
        session_token_hash: &token_hash(&session_token),
        csrf_hash: &token_hash(&csrf_token),
        passkey_reauthenticated_at_rfc3339: "unused: database clock",
        expires_at_rfc3339: "unused: database clock",
        absolute_expires_at_rfc3339: "unused: database clock",
    };
    if !store
        .create_browser_session_with_policy(session)
        .await
        .unwrap_or(false)
    {
        return authentication_unavailable_response(&request_id);
    }
    let mut response = with_request_id(
        Json(json!({"csrf_token": csrf_token})).into_response(),
        &request_id,
    );
    attach_browser_session_cookie(&mut response, &session_token);
    response
}

/// Resolves the discoverable assertion's account handle and enforces the legacy state binding.
fn resolve_assertion_user(
    state_blob: &webauthn::AuthenticationStateContext,
    response: &AuthenticationResponse,
    request_id: &str,
) -> Result<Uuid, Response> {
    let user_id = webauthn::user_id_from_handle(response.user_handle.as_deref())
        .map_err(|_| webauthn_rejected_response(request_id))?;
    if state_blob
        .user_id
        .is_some_and(|expected| expected != user_id)
    {
        return Err(webauthn_rejected_response(request_id));
    }
    Ok(user_id)
}

/// Verifies the assertion against the stored credential, then consumes the challenge and advances
/// the authenticator sign counter, rejecting replay and rollback attempts.
async fn verify_and_consume_assertion(
    store: &PostgresAccountStore,
    state_blob: &webauthn::AuthenticationStateContext,
    user_id: Uuid,
    payload: &AuthenticationVerifyDto,
    request_id: &str,
) -> Result<(), Response> {
    let credential_id = CredentialId::from_b64url(&payload.response.id)
        .map_err(|_| webauthn_rejected_response(request_id))?;
    let Some(credential) = store
        .find_passkey_credential_for_user(user_id, credential_id.as_bytes())
        .await
        .ok()
        .flatten()
    else {
        return Err(webauthn_rejected_response(request_id));
    };
    let outcome = webauthn::finish_authentication(state_blob, &payload.response, &credential)
        .map_err(|_| webauthn_rejected_response(request_id))?;
    if !store
        .consume_webauthn_challenge(
            payload.challenge_id,
            &token_hash(&state_blob.state.challenge.to_b64url()),
            WebAuthnCeremony::Authentication,
            webauthn::ORIGIN,
            webauthn::RP_ID,
        )
        .await
        .unwrap_or(false)
        || !store
            .advance_passkey_sign_count(credential_id.as_bytes(), i64::from(outcome.new_counter))
            .await
            .unwrap_or(false)
    {
        return Err(challenge_replay_rejected_response(request_id));
    }
    Ok(())
}
