//! OAuth token handling, AEAD token storage, and Yandex Smart Home HTTP reads.

use std::{env, fmt, time::Duration};

use reqwest::{Client, StatusCode};
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use url::Url;
use uuid::Uuid;

use crate::auth::webauthn::ORIGIN;

use super::parsing::parse_home_devices;
use super::types::{YandexHomeDevice, YandexHomeError, YandexTemperatureSensor};

/// Environment variable containing the Yandex OAuth application identifier.
pub const CLIENT_ID_ENV: &str = "YANDEX_HOME_CLIENTID";
/// Environment variable containing the Yandex OAuth application secret.
pub const CLIENT_SECRET_ENV: &str = "YANDEX_HOME_SECRET";
const AUTHORIZE_URL: &str = "https://oauth.yandex.com/authorize";
const TOKEN_URL: &str = "https://oauth.yandex.com/token";
const USER_INFO_URL: &str = "https://api.iot.yandex.net/v1.0/user/info";
const CALLBACK_PATH: &str = "/api/v1/browser/yandex-home/callback";
const TOKEN_AAD: &[u8] = b"rockserver:yandex-home-token:v1";

/// Read-only Yandex OAuth configuration that intentionally redacts its secret in debug output.
#[derive(Clone)]
pub struct YandexHomeClient {
    client_id: String,
    client_secret: String,
    http: Client,
}

impl fmt::Debug for YandexHomeClient {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("YandexHomeClient")
            .field("client_id", &"[CONFIGURED]")
            .field("client_secret", &"[REDACTED]")
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct OAuthTokenResponse {
    access_token: String,
}

impl YandexHomeClient {
    /// Loads the optional integration only when both OAuth values are configured.
    pub fn optional_from_env() -> Result<Option<Self>, YandexHomeError> {
        Self::from_lookup(|name| env::var(name).ok())
    }

    /// Builds an authorization URL with a one-time server-owned state value.
    pub fn authorization_url(&self, state: &str) -> Result<String, YandexHomeError> {
        let mut url = Url::parse(AUTHORIZE_URL).map_err(|_| YandexHomeError::Unavailable)?;
        url.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", &self.client_id)
            .append_pair("redirect_uri", &callback_url())
            .append_pair("scope", "iot:view")
            .append_pair("state", state);
        Ok(url.into())
    }

    /// Exchanges a short-lived OAuth confirmation code for an encrypted-at-rest user token.
    pub async fn exchange_code(&self, code: &str) -> Result<(Vec<u8>, [u8; 12]), YandexHomeError> {
        if code.is_empty() || code.len() > 2048 {
            return Err(YandexHomeError::InvalidAuthorizationCode);
        }
        let response = self
            .http
            .post(TOKEN_URL)
            .basic_auth(&self.client_id, Some(&self.client_secret))
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", &callback_url()),
            ])
            .send()
            .await
            .map_err(|_| YandexHomeError::UpstreamUnavailable)?;
        if response.status().is_client_error() {
            return Err(YandexHomeError::AuthorizationRejected);
        }
        if !response.status().is_success() {
            return Err(YandexHomeError::UpstreamUnavailable);
        }
        let token = response
            .json::<OAuthTokenResponse>()
            .await
            .map_err(|_| YandexHomeError::UpstreamUnavailable)?;
        if token.access_token.is_empty() || token.access_token.len() > 4096 {
            return Err(YandexHomeError::AuthorizationRejected);
        }
        Ok(self.encrypt_token(&token.access_token))
    }

    /// Decrypts a token and returns all devices with readable sensor properties in the user's home.
    pub async fn home_devices(
        &self,
        ciphertext: &[u8],
        nonce: &[u8],
    ) -> Result<Vec<YandexHomeDevice>, YandexHomeError> {
        let token = self.decrypt_token(ciphertext, nonce)?;
        let response = self
            .http
            .get(USER_INFO_URL)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|_| YandexHomeError::UpstreamUnavailable)?;
        if response.status() == StatusCode::UNAUTHORIZED
            || response.status() == StatusCode::FORBIDDEN
        {
            return Err(YandexHomeError::AuthorizationRejected);
        }
        if !response.status().is_success() {
            return Err(YandexHomeError::UpstreamUnavailable);
        }
        let value = response
            .json::<Value>()
            .await
            .map_err(|_| YandexHomeError::UpstreamUnavailable)?;
        Ok(parse_home_devices(&value))
    }

    /// Decrypts a token and returns temperature readings in the user's home.
    pub async fn temperature_sensors(
        &self,
        ciphertext: &[u8],
        nonce: &[u8],
    ) -> Result<Vec<YandexTemperatureSensor>, YandexHomeError> {
        let devices = self.home_devices(ciphertext, nonce).await?;
        let mut sensors = Vec::new();
        for device in devices {
            for prop in device.properties {
                if prop.instance == "temperature"
                    && let Some(temp) = prop.value.as_f64()
                {
                    let unit = if prop.unit.as_deref() == Some("K") {
                        "K"
                    } else {
                        "°C"
                    };
                    sensors.push(YandexTemperatureSensor {
                        device_name: device.name.clone(),
                        room_name: device.room_name.clone(),
                        temperature: temp,
                        unit,
                        updated_at: prop.updated_at,
                    });
                }
            }
        }
        sensors.sort_by(|left, right| {
            left.room_name
                .cmp(&right.room_name)
                .then_with(|| left.device_name.cmp(&right.device_name))
        });
        Ok(sensors)
    }

    // Reads the OAuth pair from a lookup boundary so tests need no process-global environment.
    pub(super) fn from_lookup(
        lookup: impl Fn(&str) -> Option<String>,
    ) -> Result<Option<Self>, YandexHomeError> {
        let client_id = lookup(CLIENT_ID_ENV).filter(|value| !value.trim().is_empty());
        let client_secret = lookup(CLIENT_SECRET_ENV).filter(|value| !value.trim().is_empty());
        let (client_id, client_secret) = match (client_id, client_secret) {
            (None, None) => return Ok(None),
            (Some(client_id), Some(client_secret)) => (client_id, client_secret),
            _ => return Err(YandexHomeError::Unavailable),
        };
        let http = Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|_| YandexHomeError::Unavailable)?;
        Ok(Some(Self {
            client_id,
            client_secret,
            http,
        }))
    }

    // Seals a token with a random 96-bit nonce under the secret-derived AEAD key.
    fn encrypt_token(&self, token: &str) -> (Vec<u8>, [u8; 12]) {
        let mut nonce = [0_u8; 12];
        nonce.copy_from_slice(&Uuid::new_v4().into_bytes()[..12]);
        let mut ciphertext = token.as_bytes().to_vec();
        self.aead()
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(TOKEN_AAD),
                &mut ciphertext,
            )
            .expect("AES-GCM accepts a 12-byte nonce and bounded token");
        (ciphertext, nonce)
    }

    // Authenticates stored ciphertext and rejects malformed or oversized inputs first.
    fn decrypt_token(&self, ciphertext: &[u8], nonce: &[u8]) -> Result<String, YandexHomeError> {
        if nonce.len() != 12 || ciphertext.len() < 16 || ciphertext.len() > 8192 {
            return Err(YandexHomeError::StoredTokenInvalid);
        }
        let mut nonce_bytes = [0_u8; 12];
        nonce_bytes.copy_from_slice(nonce);
        let mut plaintext = ciphertext.to_vec();
        let plaintext = self
            .aead()
            .open_in_place(
                Nonce::assume_unique_for_key(nonce_bytes),
                Aad::from(TOKEN_AAD),
                &mut plaintext,
            )
            .map_err(|_| YandexHomeError::StoredTokenInvalid)?;
        String::from_utf8(plaintext.to_vec()).map_err(|_| YandexHomeError::StoredTokenInvalid)
    }

    // Derives the deterministic AES-256-GCM key from the configured application secret.
    fn aead(&self) -> LessSafeKey {
        let mut hasher = Sha256::new();
        hasher.update(b"rockserver:yandex-home-encryption-key:v1");
        hasher.update(self.client_secret.as_bytes());
        LessSafeKey::new(
            UnboundKey::new(&AES_256_GCM, &hasher.finalize())
                .expect("SHA-256 is a valid AES-256 key"),
        )
    }
}

// Builds the fixed HTTPS OAuth callback registered for the server origin.
fn callback_url() -> String {
    format!("{ORIGIN}{CALLBACK_PATH}")
}
