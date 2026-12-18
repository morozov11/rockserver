//! Device-facing conditional dashboard read authenticated by native device sessions.

use axum::{
    Json,
    extract::{Query, State, rejection::QueryRejection},
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::json;

use super::super::{
    control_auth::authenticate_and_throttle,
    state::{AppState, PublicLimit},
    transport::{error_response, request_id, with_request_id},
};
use super::common::current_device_snapshot;

const DEVICE_DASHBOARD_LIMIT: PublicLimit = PublicLimit {
    requests: 60,
    burst: 20,
};
const DASHBOARD_CACHE_CONTROL: &str = "private, no-cache";
const DASHBOARD_REVISION_HEADER: HeaderName = HeaderName::from_static("x-dashboard-revision");

/// Empty query model rejecting unknown parameters instead of guessing owner identity.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::http) struct DeviceDashboardQuery {}

/// Serves `GET /api/v1/device-control/dashboard` for one active native device session.
///
/// The owner is derived from the device session. The response carries a monotonic
/// owner-scoped `revision` and strong ETag; a matching `If-None-Match` returns `304` with
/// no body so unchanged snapshots never force a device redraw.
pub(in crate::http) async fn device_snapshot(
    State(state): State<AppState>,
    headers: HeaderMap,
    query: Result<Query<DeviceDashboardQuery>, QueryRejection>,
) -> Response {
    let request_id = request_id(&headers);
    let principal = match authenticate_and_throttle(
        &state,
        &headers,
        "device_dashboard",
        DEVICE_DASHBOARD_LIMIT,
        &request_id,
    )
    .await
    {
        Ok(principal) => principal,
        Err(response) => return *response,
    };
    if query.is_err() {
        return error_response(
            StatusCode::BAD_REQUEST,
            "malformed_request",
            "Device dashboard request is invalid.",
            &request_id,
            json!({"field":"query"}),
        );
    }
    let current = current_device_snapshot(&state, principal.user_id).await;
    let not_modified = if_none_match_matches(&headers, &current.etag);
    let mut response = if not_modified {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        Json(&current).into_response()
    };
    let response_headers = response.headers_mut();
    response_headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(DASHBOARD_CACHE_CONTROL),
    );
    response_headers.insert(
        header::ETAG,
        HeaderValue::from_str(&current.etag).expect("dashboard content ETag is valid"),
    );
    response_headers.insert(
        DASHBOARD_REVISION_HEADER,
        HeaderValue::from_str(&current.revision.to_string())
            .expect("dashboard revision is a valid header"),
    );
    tracing::info!(
        %request_id,
        endpoint = "device_dashboard",
        status = if not_modified { 304 } else { 200 },
        revision = current.revision,
        "device dashboard request completed"
    );
    with_request_id(response, &request_id)
}

/// Checks whether `If-None-Match` matches the strong ETag using weak comparison semantics.
fn if_none_match_matches(headers: &HeaderMap, etag: &str) -> bool {
    headers
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .any(|value| {
            value.split(',').any(|candidate| {
                let candidate = candidate.trim();
                candidate == "*" || candidate == etag || candidate.strip_prefix("W/") == Some(etag)
            })
        })
}
