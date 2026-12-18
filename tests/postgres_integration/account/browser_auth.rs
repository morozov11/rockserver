//! Passkey credential, WebAuthn challenge, and browser-session reauthentication checks.

use rockserver::auth::{NewBrowserSession, NewWebAuthnChallenge, SecretHash, WebAuthnCeremony};
use rockserver::persistence::PostgresAccountStore;
use uuid::Uuid;

use crate::common::repository_pool;

/// Verifies passkey credential ownership, sign-count advancement, and user isolation.
pub(super) async fn assert_passkey_credential_invariants(
    store: &PostgresAccountStore,
    user_id: Uuid,
    other_user_id: Uuid,
) {
    assert!(
        store
            .create_passkey_credential(
                Uuid::new_v4(),
                user_id,
                b"credential-id",
                b"public-key",
                0,
                &[],
            )
            .await
            .unwrap()
    );
    assert!(
        store
            .advance_passkey_sign_count(b"credential-id", 1)
            .await
            .unwrap()
    );
    assert!(
        store
            .find_passkey_credential_for_user(user_id, b"credential-id")
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        store
            .find_passkey_credential_for_user(other_user_id, b"credential-id")
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        store
            .find_passkey_credential(other_user_id.as_bytes())
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        !store
            .advance_passkey_sign_count(b"credential-id", 0)
            .await
            .unwrap()
    );
}

/// Creates a browser session and proves a single-use WebAuthn challenge.
pub(super) async fn create_browser_session_and_challenge(
    store: &PostgresAccountStore,
    user_id: Uuid,
) -> Uuid {
    let browser_session_id = Uuid::new_v4();
    assert!(
        store
            .create_browser_session(NewBrowserSession {
                session_id: browser_session_id,
                user_id,
                session_token_hash: &SecretHash::new([11; 32]),
                csrf_hash: &SecretHash::new([1; 32]),
                passkey_reauthenticated_at_rfc3339: "2035-01-01T00:00:00Z",
                expires_at_rfc3339: "2035-02-01T00:00:00Z",
                absolute_expires_at_rfc3339: "2035-08-01T00:00:00Z",
            })
            .await
            .unwrap()
    );

    let challenge_id = Uuid::new_v4();
    let challenge_hash = SecretHash::new([2; 32]);
    assert!(
        store
            .create_webauthn_challenge(NewWebAuthnChallenge {
                challenge_id,
                challenge_hash: &challenge_hash,
                state_blob: b"{}",
                ceremony: WebAuthnCeremony::Authentication,
                rp_id: "alex.vault57.ru",
                origin: "https://alex.vault57.ru",
                expires_at_rfc3339: "2035-01-01T00:00:00Z",
                user_id: Some(user_id),
                browser_session_id: Some(browser_session_id),
                pairing_request_id: None,
            })
            .await
            .unwrap()
    );
    assert!(
        store
            .consume_webauthn_challenge(
                challenge_id,
                &challenge_hash,
                WebAuthnCeremony::Authentication,
                "https://alex.vault57.ru",
                "alex.vault57.ru",
            )
            .await
            .unwrap()
    );
    assert!(
        !store
            .consume_webauthn_challenge(
                challenge_id,
                &challenge_hash,
                WebAuthnCeremony::Authentication,
                "https://alex.vault57.ru",
                "alex.vault57.ru",
            )
            .await
            .unwrap()
    );
    browser_session_id
}

/// Ages the browser session's passkey reauthentication stamp past the short window.
pub(super) async fn expire_passkey_reauthentication(database_url: &str, browser_session_id: Uuid) {
    let aging_pool = repository_pool(database_url).await;
    sqlx::query("UPDATE browser_sessions SET passkey_reauthenticated_at = now() - interval '3 minutes' WHERE id = $1")
        .bind(browser_session_id)
        .execute(&aging_pool)
        .await
        .unwrap();
    aging_pool.close().await;
}
