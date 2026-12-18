//! Passkey, WebAuthn, browser pairing, and rate-limit persistence checks.

use rockserver::auth::{
    NewPairingRequest, NewPairingSession, PairingCompletionOutcome, SecretHash,
};
use rockserver::persistence::PostgresAccountStore;
use uuid::Uuid;

use super::browser_auth::{
    assert_passkey_credential_invariants, create_browser_session_and_challenge,
    expire_passkey_reauthentication,
};
use super::common::{connect_store, test_database_url};
use crate::common::repository_pool;

/// Covers the approved passkey-only account persistence invariants against PostgreSQL.
#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing to a disposable PostgreSQL database"]
async fn postgres_b2_browser_pairing_webauthn_and_rate_limits() {
    let database_url = test_database_url();
    let store = connect_store(&database_url).await;
    let user_id = Uuid::new_v4();
    store.create_user(user_id).await.unwrap();
    let other_user_id = Uuid::new_v4();
    store.create_user(other_user_id).await.unwrap();

    assert_passkey_credential_invariants(&store, user_id, other_user_id).await;

    let browser_session_id = create_browser_session_and_challenge(&store, user_id).await;

    expire_passkey_reauthentication(&database_url, browser_session_id).await;
    let request_id = create_and_approve_pairing_request(&store, user_id, browser_session_id).await;
    assert_wrong_desktop_proof_is_rejected(&store, request_id).await;
    let expired_request_id = create_and_approve_after_passkey_window(&store).await;
    expire_pairing_request(&database_url, expired_request_id).await;
    assert_expired_pairing_request_is_unavailable(&store, expired_request_id).await;
    complete_pairing_issues_owned_device(&store, user_id, request_id).await;

    assert_rate_limit_is_consumed_once(&store).await;
    assert_account_deletion_revokes_browser_sessions(
        &store,
        &database_url,
        user_id,
        browser_session_id,
    )
    .await;
    store.close().await;
}

/// Creates a pairing request and checks lookup plus approval-secret rejection.
async fn create_and_approve_pairing_request(
    store: &PostgresAccountStore,
    user_id: Uuid,
    browser_session_id: Uuid,
) -> Uuid {
    let request_id = Uuid::new_v4();
    assert!(
        store
            .create_pairing_request(NewPairingRequest {
                request_id,
                desktop_token_hash: &SecretHash::new([3; 32]),
                approval_secret_hash: &SecretHash::new([4; 32]),
                short_code_hash: &SecretHash::new([5; 32]),
                verification_phrase: "BLUE-MOON",
                device_display_name: "Test desktop",
                device_type: "rockcast_windows",
                app_version: Some("test"),
                expires_at_rfc3339: "2035-01-01T00:00:00Z",
            })
            .await
            .unwrap()
    );
    assert!(
        store
            .lookup_pairing_request(&SecretHash::new([5; 32]))
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        !store
            .approve_pairing_request(
                request_id,
                user_id,
                browser_session_id,
                &SecretHash::new([99; 32]),
                "BLUE-MOON",
            )
            .await
            .unwrap()
    );
    assert!(
        store
            .approve_pairing_request(
                request_id,
                user_id,
                browser_session_id,
                &SecretHash::new([4; 32]),
                "BLUE-MOON",
            )
            .await
            .unwrap()
    );
    request_id
}

/// Asserts a wrong desktop proof leaves the approved request unconsumed.
async fn assert_wrong_desktop_proof_is_rejected(store: &PostgresAccountStore, request_id: Uuid) {
    assert!(
        store
            .complete_pairing(
                request_id,
                &SecretHash::new([99; 32]),
                NewPairingSession {
                    session_id: Uuid::new_v4(),
                    device_id: Uuid::new_v4(),
                    access_hash: &SecretHash::new([98; 32]),
                    access_expires_at_rfc3339: "2035-01-01T00:10:00Z",
                    device_secret_hash: &SecretHash::new([97; 32]),
                },
            )
            .await
            .unwrap()
            == PairingCompletionOutcome::InvalidProof,
        "a wrong desktop proof must not consume the approved request"
    );
}

/// Creates and approves a second pairing request while the browser session is past the
/// two-minute passkey window, checking CSRF rejection along the way.
async fn create_and_approve_after_passkey_window(store: &PostgresAccountStore) -> Uuid {
    let expired_request_id = Uuid::new_v4();
    assert!(
        store
            .create_pairing_request(NewPairingRequest {
                request_id: expired_request_id,
                desktop_token_hash: &SecretHash::new([12; 32]),
                approval_secret_hash: &SecretHash::new([13; 32]),
                short_code_hash: &SecretHash::new([14; 32]),
                verification_phrase: "SILVER-STAR",
                device_display_name: "Expired desktop",
                device_type: "rockcast_windows",
                app_version: None,
                expires_at_rfc3339: "2035-01-01T00:00:00Z",
            })
            .await
            .unwrap()
    );
    assert!(
        !store
            .approve_pairing_request_with_browser_proof(
                expired_request_id,
                &SecretHash::new([13; 32]),
                "SILVER-STAR",
                &SecretHash::new([11; 32]),
                &SecretHash::new([99; 32]),
            )
            .await
            .unwrap(),
        "a wrong CSRF proof must not approve pairing"
    );
    assert!(
        store
            .approve_pairing_request_with_browser_proof(
                expired_request_id,
                &SecretHash::new([13; 32]),
                "SILVER-STAR",
                &SecretHash::new([11; 32]),
                &SecretHash::new([1; 32]),
            )
            .await
            .unwrap(),
        "an active browser session can approve after the two-minute passkey window"
    );
    expired_request_id
}

/// Moves the approved pairing request's timestamps into the past to expire it.
async fn expire_pairing_request(database_url: &str, expired_request_id: Uuid) {
    let expiry_pool = repository_pool(database_url).await;
    sqlx::query(
        "UPDATE pairing_requests SET created_at = now() - interval '2 minutes', \
         expires_at = now() - interval '1 minute' WHERE id = $1",
    )
    .bind(expired_request_id)
    .execute(&expiry_pool)
    .await
    .unwrap();
    expiry_pool.close().await;
}

/// Asserts an expired approved request cannot issue a pairing session.
async fn assert_expired_pairing_request_is_unavailable(
    store: &PostgresAccountStore,
    expired_request_id: Uuid,
) {
    assert!(
        store
            .complete_pairing(
                expired_request_id,
                &SecretHash::new([12; 32]),
                NewPairingSession {
                    session_id: Uuid::new_v4(),
                    device_id: Uuid::new_v4(),
                    access_hash: &SecretHash::new([15; 32]),
                    access_expires_at_rfc3339: "2035-01-01T00:10:00Z",
                    device_secret_hash: &SecretHash::new([16; 32]),
                },
            )
            .await
            .unwrap()
            == PairingCompletionOutcome::NoLongerAvailable,
        "an expired approved request must not issue a session"
    );
}

/// Completes an approved request once and verifies the derived owner and replay guard.
async fn complete_pairing_issues_owned_device(
    store: &PostgresAccountStore,
    user_id: Uuid,
    request_id: Uuid,
) {
    let device_id = Uuid::new_v4();
    let session_id = Uuid::new_v4();
    let completion = store
        .complete_pairing(
            request_id,
            &SecretHash::new([3; 32]),
            NewPairingSession {
                session_id,
                device_id,
                access_hash: &SecretHash::new([6; 32]),
                access_expires_at_rfc3339: "2035-01-01T00:10:00Z",
                device_secret_hash: &SecretHash::new([7; 32]),
            },
        )
        .await
        .unwrap();
    let PairingCompletionOutcome::Completed(completion) = completion else {
        panic!("approved request must derive its owner");
    };
    assert_eq!(completion.user_id, user_id);
    assert_eq!(completion.device_id, device_id);
    assert!(
        store
            .complete_pairing(
                request_id,
                &SecretHash::new([3; 32]),
                NewPairingSession {
                    session_id: Uuid::new_v4(),
                    device_id: Uuid::new_v4(),
                    access_hash: &SecretHash::new([8; 32]),
                    access_expires_at_rfc3339: "2035-01-01T00:10:00Z",
                    device_secret_hash: &SecretHash::new([9; 32]),
                },
            )
            .await
            .unwrap()
            == PairingCompletionOutcome::NoLongerAvailable
    );
}

/// Verifies one rate-limit key is accepted exactly once for a window.
async fn assert_rate_limit_is_consumed_once(store: &PostgresAccountStore) {
    let rate_key = SecretHash::new([10; 32]);
    assert!(
        store
            .consume_rate_limit(&rate_key, "2035-01-01T00:00:00Z", "2035-01-01T00:15:00Z", 1,)
            .await
            .unwrap()
    );
    assert!(
        !store
            .consume_rate_limit(&rate_key, "2035-01-01T00:00:00Z", "2035-01-01T00:15:00Z", 1,)
            .await
            .unwrap()
    );
}

/// Deletes the account and checks its browser sessions are revoked in PostgreSQL.
async fn assert_account_deletion_revokes_browser_sessions(
    store: &PostgresAccountStore,
    database_url: &str,
    user_id: Uuid,
    browser_session_id: Uuid,
) {
    store.delete_account(user_id).await.unwrap();
    let inspection = repository_pool(database_url).await;
    let browser_revoked = sqlx::query_scalar::<_, bool>(
        "SELECT revoked_at IS NOT NULL FROM browser_sessions WHERE id = $1",
    )
    .bind(browser_session_id)
    .fetch_one(&inspection)
    .await
    .unwrap();
    assert!(
        browser_revoked,
        "account deletion must revoke browser sessions"
    );
    inspection.close().await;
}
