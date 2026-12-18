//! Browser-safe wire DTOs for the desktop pairing flow.

use serde::{Deserialize, Serialize};

/// Desktop request body describing the device that wants to pair.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CreatePairingRequestDto {
    pub(super) device_display_name: String,
    pub(super) device_type: String,
    #[serde(default)]
    pub(super) app_version: Option<String>,
}

/// One-time desktop credentials and browser-visible pairing context.
#[derive(Serialize)]
pub(super) struct CreatedPairingRequestDto {
    pub(super) pairing_request_id: String,
    pub(super) desktop_token: String,
    pub(super) approval_secret: String,
    pub(super) short_code: String,
    pub(super) verification_phrase: String,
    pub(super) device_display_name: String,
    pub(super) device_type: String,
    pub(super) expires_at: String,
    pub(super) status: &'static str,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
/// Short code submitted by a browser pairing lookup.
pub(in crate::http::endpoints) struct PairingLookupDto {
    pub(super) code: String,
}

/// Non-secret pairing details resolved for the browser approval screen.
#[derive(Serialize)]
pub(super) struct PairingPreviewDto {
    pub(super) request_id: String,
    pub(super) device_display_name: String,
    pub(super) device_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) app_version: Option<String>,
    pub(super) verification_phrase: String,
    pub(super) short_code: String,
    pub(super) expires_at: String,
    pub(super) status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) account_display_name: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
/// Browser proof submitted to approve a pairing request.
pub(in crate::http::endpoints) struct PairingApprovalDto {
    pub(super) approval_secret: String,
    pub(super) verification_phrase: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
/// Native proof submitted to complete an approved pairing request.
pub(in crate::http::endpoints) struct PairingCompletionDto {
    pub(super) desktop_token: String,
}

/// Native bearer credentials and device context returned after pairing completes.
#[derive(Serialize)]
pub(super) struct PairingCompletionResponseDto {
    pub(super) user_id: String,
    pub(super) device_id: String,
    pub(super) session_id: String,
    pub(super) access_token: String,
    pub(super) access_expires_at: String,
    pub(super) device_secret: String,
    pub(super) account_display_name: String,
    pub(super) device_display_name: String,
    pub(super) device_type: String,
}
