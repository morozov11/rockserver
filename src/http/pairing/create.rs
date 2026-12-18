//! Desktop pairing-request creation and its bounded creation rate limit.

#![allow(clippy::result_large_err)]

use axum::{
    body::Body,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::Response,
};
use serde_json::json;
use uuid::Uuid;

use crate::{auth::NewPairingRequest, persistence::PostgresAccountStore};

use super::super::{
    state::AppState,
    transport::{
        error_response, no_store_json_response, parse_json_request, request_id,
        request_rate_limit_scope, retry_after, token_hash,
    },
};
use super::{
    common::{account_service_unavailable_response, pairing_unavailable_response},
    dto::{CreatePairingRequestDto, CreatedPairingRequestDto},
};

const PAIRING_LIFETIME_MINUTES: i32 = 10;
const PAIRING_CREATE_LIMIT: i64 = 10;
const PAIRING_RATE_LIMIT_MINUTES: i32 = 15;

/// Produces a human-verifiable phrase from random server-generated request material.
fn pairing_phrase(request_id: &Uuid) -> String {
    const WORDS: [&str; 16] = [
        "AMBER", "BIRCH", "CORAL", "DAWN", "EMBER", "FJORD", "GROVE", "HARBOR", "IVORY", "JUNIPER",
        "KITE", "LUNAR", "MAPLE", "NOVA", "OCEAN", "PINE",
    ];
    let bytes = request_id.as_bytes();
    format!(
        "{}-{}",
        WORDS[usize::from(bytes[0] & 15)],
        WORDS[usize::from(bytes[1] & 15)]
    )
}

/// Validates desktop-supplied device metadata before consuming a pairing rate-limit slot.
fn validate_create_request(
    payload: &CreatePairingRequestDto,
    request_id: &str,
) -> Result<(), Response> {
    if payload.device_display_name.trim().is_empty()
        || payload.device_display_name.len() > 128
        || payload.device_type.trim().is_empty()
        || payload.device_type.len() > 64
        || payload
            .app_version
            .as_ref()
            .is_some_and(|value| value.len() > 64)
    {
        return Err(error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
            "Request validation failed.",
            request_id,
            json!({"field":"device_display_name or device_type"}),
        ));
    }
    Ok(())
}

/// Consumes one pairing-creation slot for the caller's rate-limit scope.
async fn enforce_create_rate_limit(
    store: &PostgresAccountStore,
    state: &AppState,
    headers: &HeaderMap,
    request_id: &str,
) -> Result<(), Response> {
    let rate_scope = request_rate_limit_scope(headers, state.trusted_proxy_token.as_deref());
    let rate_key = token_hash(&format!("pairing-create:{rate_scope}"));
    match store
        .consume_rate_limit_for_minutes(&rate_key, PAIRING_RATE_LIMIT_MINUTES, PAIRING_CREATE_LIMIT)
        .await
    {
        Ok(true) => Ok(()),
        Ok(false) => Err(retry_after(
            error_response(
                StatusCode::TOO_MANY_REQUESTS,
                "rate_limited",
                "Request rate limit exceeded.",
                request_id,
                json!({"limit_scope":"pairing_create"}),
            ),
            (PAIRING_RATE_LIMIT_MINUTES as u64) * 60,
        )),
        Err(_) => Err(pairing_unavailable_response(request_id)),
    }
}

/// Starts a short-lived desktop pairing request without disclosing its hashed server-side proofs.
pub(in crate::http::endpoints) async fn create_pairing_request(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let request_id = request_id(&headers);
    let payload: CreatePairingRequestDto =
        match parse_json_request(&headers, body, &request_id).await {
            Ok(payload) => payload,
            Err(response) => return *response,
        };
    if let Err(response) = validate_create_request(&payload, &request_id) {
        return response;
    }
    let Some(store) = state.account_store.as_ref() else {
        return account_service_unavailable_response(&request_id);
    };
    if let Err(response) = enforce_create_rate_limit(store, &state, &headers, &request_id).await {
        return response;
    }
    let pairing_request_id = Uuid::new_v4();
    let desktop_token = Uuid::new_v4().simple().to_string();
    let approval_secret = Uuid::new_v4().simple().to_string();
    let short_code = Uuid::new_v4().simple().to_string()[..8].to_ascii_uppercase();
    let verification_phrase = pairing_phrase(&pairing_request_id);
    let desktop_token_hash = token_hash(&desktop_token);
    let approval_secret_hash = token_hash(&approval_secret);
    let short_code_hash = token_hash(&short_code);
    let request = NewPairingRequest {
        request_id: pairing_request_id,
        desktop_token_hash: &desktop_token_hash,
        approval_secret_hash: &approval_secret_hash,
        short_code_hash: &short_code_hash,
        verification_phrase: &verification_phrase,
        device_display_name: payload.device_display_name.trim(),
        device_type: payload.device_type.trim(),
        app_version: payload.app_version.as_deref(),
        expires_at_rfc3339: "unused: database clock",
    };
    let expires_at = match store
        .create_pairing_request_for_minutes(request, PAIRING_LIFETIME_MINUTES)
        .await
    {
        Ok(Some(expires_at)) => expires_at,
        Ok(None) | Err(_) => return pairing_unavailable_response(&request_id),
    };
    let mut response = no_store_json_response(
        CreatedPairingRequestDto {
            pairing_request_id: pairing_request_id.to_string(),
            desktop_token,
            approval_secret,
            short_code,
            verification_phrase,
            device_display_name: payload.device_display_name.trim().to_owned(),
            device_type: payload.device_type.trim().to_owned(),
            expires_at,
            status: "pending",
        },
        &request_id,
    );
    *response.status_mut() = StatusCode::CREATED;
    response
}
