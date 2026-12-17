//! Administrator metrics export (E10): the process-local registry rendered in
//! the Prometheus text format behind the administrator session boundary.
//!
//! No external collector or new deployment service is required: the endpoint
//! is scrapeable by any Prometheus-compatible agent, and the process entry
//! point logs the same snapshot periodically for operators without a scraper.
//! The response carries no user content - only aggregated counters, gauges,
//! and latency histograms with bounded labels.

use std::time::Instant;

use axum::{
    extract::State,
    http::{HeaderMap, header},
    response::{IntoResponse, Response},
};

use super::{
    admin_auth::{active_session, record_request},
    state::AppState,
    transport::request_id,
};
use crate::admin::AdminRequestOutcome;
use crate::metrics::render_prometheus;

/// Serves the current metrics snapshot in the Prometheus text format.
///
/// Requires an active administrator bearer session like every other
/// `/api/v1/admin/*` endpoint; the export is a plain-text scrape document with
/// `no-store` semantics.
pub(super) async fn metrics(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let request_id = request_id(&headers);
    let started = Instant::now();
    let session = match active_session(&state, &headers, &request_id).await {
        Ok(session) => session,
        Err(response) => return *response,
    };
    let body = render_prometheus(&crate::metrics::Registry::global().snapshot());
    record_request(
        &state,
        &session,
        &request_id,
        "/api/v1/admin/metrics",
        AdminRequestOutcome::Succeeded,
        started,
    )
    .await;
    let mut response =
        ([(header::CONTENT_TYPE, "text/plain; version=0.0.4")], body).into_response();
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}
