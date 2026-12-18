//! Passkey registration option and verification HTTP handlers.

#![allow(clippy::result_large_err)]

use axum::{
    Json,
    body::Body,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use passkey_auth::PasskeyCredential;
use serde_json::json;
use uuid::Uuid;

use crate::{
    auth::{
        NewBrowserSession, NewPasskeyRegistration, NewWebAuthnChallenge,
        PasskeyRegistrationOutcome, WebAuthnCeremony, webauthn,
    },
    persistence::PostgresAccountStore,
};

use super::super::{
    state::AppState,
    transport::{error_response, parse_json_request, request_id, token_hash, with_request_id},
};
use super::{
    RegistrationVerifyDto,
    common::{
        account_service_unavailable_response, attach_browser_session_cookie,
        authentication_unavailable_response, challenge_expired_response, encode_ceremony_state,
        invalid_challenge_response, load_webauthn_challenge_state, persist_webauthn_challenge,
        trusted_browser_proxy_request, untrusted_request_response, webauthn_rejected_response,
    },
    dto::{RegistrationOptionsDto, RegistrationOptionsRequestDto, RegistrationStateContext},
};

/// Validates the requested account label and returns it trimmed for ceremony state.
fn validated_account_display_name<'a>(
    payload: &'a RegistrationOptionsRequestDto,
    request_id: &str,
) -> Result<&'a str, Response> {
    let account_display_name = payload.account_display_name.trim();
    if account_display_name.is_empty() || account_display_name.len() > 128 {
        return Err(error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
            "Request validation failed.",
            request_id,
            json!({"field":"account_display_name"}),
        ));
    }
    Ok(account_display_name)
}

/// Starts a first-party passkey registration and persists its opaque verifier state.
pub(in crate::http::endpoints) async fn registration_options(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let request_id = request_id(&headers);
    let payload: RegistrationOptionsRequestDto =
        match parse_json_request(&headers, body, &request_id).await {
            Ok(payload) => payload,
            Err(response) => return *response,
        };
    let account_display_name = match validated_account_display_name(&payload, &request_id) {
        Ok(account_display_name) => account_display_name,
        Err(response) => return response,
    };
    if !trusted_browser_proxy_request(&state, &headers) {
        return untrusted_request_response(&request_id);
    }
    let Some(store) = state.account_store.as_ref() else {
        return account_service_unavailable_response(&request_id);
    };
    let user_id = Uuid::new_v4();
    let (options, state_blob) = webauthn::start_registration(user_id, account_display_name);
    let state_blob = RegistrationStateContext {
        user_id,
        account_display_name: account_display_name.to_owned(),
        state: state_blob,
    };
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
        ceremony: WebAuthnCeremony::Registration,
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
        Json(RegistrationOptionsDto {
            challenge_id,
            options,
        })
        .into_response(),
        &request_id,
    )
}

/// Verifies a passkey registration and establishes a Secure, HttpOnly browser session.
pub(in crate::http::endpoints) async fn registration_verify(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<RegistrationVerifyDto>,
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
    let state_blob: RegistrationStateContext = match webauthn::decode_state(&encoded) {
        Ok(value) => value,
        Err(_) => return invalid_challenge_response(&request_id),
    };
    let credential = match webauthn::finish_registration(&state_blob.state, &payload.response) {
        Ok(value) => value,
        Err(_) => return webauthn_rejected_response(&request_id),
    };
    let (session_token, csrf_token) = match commit_passkey_registration(
        &store,
        &state_blob,
        payload.challenge_id,
        &credential,
        &request_id,
    )
    .await
    {
        Ok(tokens) => tokens,
        Err(response) => return response,
    };
    registration_success_response(
        state_blob.account_display_name,
        &csrf_token,
        &session_token,
        &request_id,
    )
}

/// Generates fresh browser-session secrets and commits the passkey, session, and challenge
/// consumption in one account transaction, mapping persistence outcomes to contract responses.
async fn commit_passkey_registration(
    store: &PostgresAccountStore,
    state_blob: &RegistrationStateContext,
    challenge_id: Uuid,
    credential: &PasskeyCredential,
    request_id: &str,
) -> Result<(String, String), Response> {
    let session_token = Uuid::new_v4().simple().to_string();
    let csrf_token = Uuid::new_v4().simple().to_string();
    let session_token_hash = token_hash(&session_token);
    let csrf_hash = token_hash(&csrf_token);
    let challenge_hash = token_hash(&state_blob.state.challenge.to_b64url());
    let browser = NewBrowserSession {
        session_id: Uuid::new_v4(),
        user_id: state_blob.user_id,
        session_token_hash: &session_token_hash,
        csrf_hash: &csrf_hash,
        passkey_reauthenticated_at_rfc3339: "unused: database clock",
        expires_at_rfc3339: "unused: database clock",
        absolute_expires_at_rfc3339: "unused: database clock",
    };
    let registration = NewPasskeyRegistration {
        user_id: state_blob.user_id,
        account_display_name: &state_blob.account_display_name,
        challenge_id,
        challenge_hash: &challenge_hash,
        credential_id: Uuid::new_v4(),
        credential_bytes: credential.id.as_bytes(),
        public_key: credential.public_key_cose.as_bytes(),
        sign_count: i64::from(credential.counter),
        transports: &credential.transports,
        browser_session: browser,
    };
    let registration_outcome = store
        .complete_passkey_registration(registration)
        .await
        .map_err(|_| authentication_unavailable_response(request_id))?;
    match registration_outcome {
        PasskeyRegistrationOutcome::ChallengeRejected => {
            Err(challenge_expired_response(request_id))
        }
        PasskeyRegistrationOutcome::CredentialAlreadyRegistered => Err(error_response(
            StatusCode::CONFLICT,
            "credential_rejected",
            "The passkey credential is already registered.",
            request_id,
            json!({}),
        )),
        PasskeyRegistrationOutcome::Created => Ok((session_token, csrf_token)),
    }
}

/// Builds the registration success body and attaches the browser session cookie.
fn registration_success_response(
    account_display_name: String,
    csrf_token: &str,
    session_token: &str,
    request_id: &str,
) -> Response {
    let mut response = with_request_id(
        Json(json!({
            "account_display_name": account_display_name,
            "csrf_token": csrf_token,
        }))
        .into_response(),
        request_id,
    );
    attach_browser_session_cookie(&mut response, session_token);
    response
}
