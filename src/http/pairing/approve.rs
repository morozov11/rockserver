//! Browser approval of a pending pairing request with session and CSRF proofs.

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use serde_json::json;
use uuid::Uuid;

use super::super::{
    state::AppState,
    transport::{cookie_value, error_response, request_id, token_hash, with_request_id},
};
use super::{
    PairingApprovalDto,
    common::{
        account_service_unavailable_response, pairing_unavailable_response,
        trusted_browser_proxy_request, untrusted_request_response,
    },
};

/// Approves a pairing request with an active browser session and double-submit CSRF proof.
pub(in crate::http::endpoints) async fn approve_pairing_request(
    State(state): State<AppState>,
    Path(pairing_id): Path<Uuid>,
    headers: HeaderMap,
    Json(payload): Json<PairingApprovalDto>,
) -> Response {
    let request_id_header = request_id(&headers);
    if !trusted_browser_proxy_request(&state, &headers) {
        return untrusted_request_response(&request_id_header);
    }
    let Some(cookie) = cookie_value(&headers, "rockserver_browser") else {
        return error_response(
            StatusCode::UNAUTHORIZED,
            "authentication_required",
            "A browser session is required.",
            &request_id_header,
            json!({}),
        );
    };
    let Some(csrf) = headers
        .get("x-csrf-token")
        .and_then(|value| value.to_str().ok())
        .filter(|value| !value.is_empty() && value.len() <= 256)
    else {
        return error_response(
            StatusCode::FORBIDDEN,
            "csrf_failed",
            "A valid CSRF token is required.",
            &request_id_header,
            json!({}),
        );
    };
    let Some(store) = state.account_store.clone() else {
        return account_service_unavailable_response(&request_id_header);
    };
    let approval_hash = token_hash(&payload.approval_secret);
    let session_hash = token_hash(cookie);
    let csrf_hash = token_hash(csrf);
    let approved = store
        .approve_pairing_request_with_browser_proof(
            pairing_id,
            &approval_hash,
            &payload.verification_phrase,
            &session_hash,
            &csrf_hash,
        )
        .await;
    match approved {
        Ok(true) => with_request_id(StatusCode::NO_CONTENT.into_response(), &request_id_header),
        Ok(false) => error_response(
            StatusCode::CONFLICT,
            "pairing_not_approvable",
            "Pairing request cannot be approved.",
            &request_id_header,
            json!({}),
        ),
        Err(_) => pairing_unavailable_response(&request_id_header),
    }
}
