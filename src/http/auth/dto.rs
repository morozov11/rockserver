//! Wire DTOs for passkey, browser-session, and native device-session authentication.

use passkey_auth::{AuthenticationResponse, RegistrationResponse};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Supplies the migration-safe label for account records created before naming is configurable.
fn default_account_display_name() -> String {
    "Rock account".to_owned()
}

/// Browser-session response exposing the account label and tab-local CSRF proof.
#[derive(Serialize)]
pub(super) struct BrowserSessionDto {
    pub(super) account_display_name: String,
    pub(super) csrf_token: String,
}

/// Native device credentials submitted to mint a short-lived access token.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DeviceSessionRequestDto {
    pub(super) device_id: Uuid,
    pub(super) device_secret: String,
}

/// Short-lived native access token response for an already paired device.
#[derive(Serialize)]
pub(super) struct DeviceSessionResponseDto {
    pub(super) access_token: String,
    pub(super) access_expires_at: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
/// WebAuthn registration assertion plus its server-side challenge ID.
pub(in crate::http::endpoints) struct RegistrationVerifyDto {
    pub(super) challenge_id: Uuid,
    #[serde(flatten)]
    pub(super) response: RegistrationResponse,
}

/// Request body carrying the optional account label for a new passkey registration.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RegistrationOptionsRequestDto {
    #[serde(default = "default_account_display_name")]
    pub(super) account_display_name: String,
}

/// Registration challenge options returned to the browser.
#[derive(Serialize)]
pub(super) struct RegistrationOptionsDto {
    pub(super) challenge_id: Uuid,
    pub(super) options: passkey_auth::RegistrationChallenge,
}

/// Server-side ceremony state persisted with a registration challenge.
#[derive(Deserialize, Serialize)]
pub(super) struct RegistrationStateContext {
    pub(super) user_id: Uuid,
    pub(super) account_display_name: String,
    pub(super) state: passkey_auth::RegistrationState,
}

/// Authentication challenge options returned to the browser.
#[derive(Serialize)]
pub(super) struct AuthenticationOptionsResponseDto {
    pub(super) challenge_id: Uuid,
    pub(super) options: passkey_auth::AuthenticationChallenge,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
/// WebAuthn authentication assertion plus its server-side challenge ID.
pub(in crate::http::endpoints) struct AuthenticationVerifyDto {
    pub(super) challenge_id: Uuid,
    #[serde(flatten)]
    pub(super) response: AuthenticationResponse,
}
