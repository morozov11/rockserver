//! Atomic desktop completion of an approved pairing request.

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::Response,
};
use serde_json::json;
use uuid::Uuid;

use crate::auth::{
    MAX_ACCOUNT_DEVICES, NewPairingSession, PairingCompletion, PairingCompletionOutcome,
};

use super::super::{
    state::AppState,
    transport::{error_response, no_store_json_response, request_id, token_hash},
};
use super::{
    PairingCompletionDto,
    common::{
        account_service_unavailable_response, pairing_rejected_response,
        pairing_unavailable_response,
    },
    dto::PairingCompletionResponseDto,
};

/// Builds the no-store desktop credential response for a completed pairing session.
fn completed_pairing_response(
    result: PairingCompletion,
    access_token: String,
    device_secret: String,
    request_id: &str,
) -> Response {
    no_store_json_response(
        PairingCompletionResponseDto {
            user_id: result.user_id.to_string(),
            device_id: result.device_id.to_string(),
            session_id: result.session_id.to_string(),
            access_token,
            access_expires_at: result.access_expires_at,
            device_secret,
            account_display_name: result.account_display_name,
            device_display_name: result.device_display_name,
            device_type: result.device_type,
        },
        request_id,
    )
}

/// Atomically consumes an approved desktop request and returns native bearer credentials.
pub(in crate::http::endpoints) async fn complete_pairing_request(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(pairing_id): Path<Uuid>,
    Json(payload): Json<PairingCompletionDto>,
) -> Response {
    let request_id = request_id(&headers);
    if payload.desktop_token.len() < 16 || payload.desktop_token.len() > 128 {
        return pairing_rejected_response(&request_id);
    }
    let Some(store) = state.account_store.clone() else {
        return account_service_unavailable_response(&request_id);
    };
    let access_token = Uuid::new_v4().simple().to_string();
    let device_secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let device_id = Uuid::new_v4();
    let session_id = Uuid::new_v4();
    let access_hash = token_hash(&access_token);
    let device_secret_hash = token_hash(&device_secret);
    let session = NewPairingSession {
        session_id,
        device_id,
        access_hash: &access_hash,
        access_expires_at_rfc3339: "db:15m",
        device_secret_hash: &device_secret_hash,
    };
    match store
        .complete_pairing(pairing_id, &token_hash(&payload.desktop_token), session)
        .await
    {
        Ok(PairingCompletionOutcome::Completed(result)) => {
            completed_pairing_response(result, access_token, device_secret, &request_id)
        }
        Ok(PairingCompletionOutcome::Pending) => error_response(
            StatusCode::ACCEPTED,
            "pairing_pending",
            "Pairing is waiting for browser approval.",
            &request_id,
            json!({}),
        ),
        Ok(PairingCompletionOutcome::NoLongerAvailable) => error_response(
            StatusCode::GONE,
            "pairing_expired",
            "Pairing request is no longer available.",
            &request_id,
            json!({}),
        ),
        Ok(PairingCompletionOutcome::DeviceLimit) => {
            let message =
                format!("This account has reached the {MAX_ACCOUNT_DEVICES}-device limit.");
            error_response(
                StatusCode::CONFLICT,
                "device_limit_reached",
                &message,
                &request_id,
                json!({"limit": MAX_ACCOUNT_DEVICES}),
            )
        }
        Ok(PairingCompletionOutcome::InvalidProof) => pairing_rejected_response(&request_id),
        Err(_) => pairing_unavailable_response(&request_id),
    }
}
