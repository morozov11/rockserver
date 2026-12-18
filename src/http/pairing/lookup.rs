//! Browser short-code lookup for pending pairing requests.

use axum::{
    Json,
    extract::{Query, State},
    http::HeaderMap,
    response::{IntoResponse, Response},
};

use crate::persistence::PostgresAccountStore;

use super::super::{
    state::AppState,
    transport::{cookie_value, request_id, token_hash, with_request_id},
};
use super::{
    PairingLookupDto,
    common::{
        account_service_unavailable_response, pairing_not_found_response,
        pairing_unavailable_response,
    },
    dto::PairingPreviewDto,
};

/// Resolves the browser cookie to an account label when the session is active.
async fn browser_account_display_name(
    store: &PostgresAccountStore,
    headers: &HeaderMap,
) -> Option<String> {
    let cookie = cookie_value(headers, "rockserver_browser")?;
    store
        .browser_account_display_name(&token_hash(cookie))
        .await
        .ok()
        .flatten()
}

/// Resolves a short code to non-secret device information for a browser pairing screen.
pub(in crate::http::endpoints) async fn lookup_pairing_request(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<PairingLookupDto>,
) -> Response {
    let request_id = request_id(&headers);
    if query.code.len() != 8 || !query.code.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return pairing_not_found_response(&request_id);
    }
    let Some(store) = state.account_store.as_ref() else {
        return account_service_unavailable_response(&request_id);
    };
    let account_display_name = browser_account_display_name(store, &headers).await;
    match store
        .lookup_pairing_request(&token_hash(&query.code.to_ascii_uppercase()))
        .await
    {
        Ok(Some(preview)) => with_request_id(
            Json(PairingPreviewDto {
                request_id: preview.request_id.to_string(),
                device_display_name: preview.device_display_name,
                device_type: preview.device_type,
                app_version: preview.app_version,
                verification_phrase: preview.verification_phrase,
                short_code: query.code.to_ascii_uppercase(),
                expires_at: preview.expires_at,
                status: "pending",
                account_display_name,
            })
            .into_response(),
            &request_id,
        ),
        Ok(None) => pairing_not_found_response(&request_id),
        Err(_) => pairing_unavailable_response(&request_id),
    }
}
