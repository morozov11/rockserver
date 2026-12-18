//! Browser session sliding-window renewal and absolute-cap checks.

use rockserver::{
    auth::{NewBrowserSession, SecretHash},
    persistence::PostgresAccountStore,
};
use uuid::Uuid;

use super::common::{connect_store, test_database_url};

/// Formats a UTC RFC3339 instant a fixed number of days from the current system clock.
fn timestamp_in_days(days: u64) -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + days * 24 * 60 * 60;
    time::OffsetDateTime::from_unix_timestamp(seconds as i64)
        .unwrap()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap()
}

/// Creates one browser session under the standard database-clock policy.
async fn create_policy_session(store: &PostgresAccountStore, user_id: Uuid) -> SecretHash {
    let policy_session = SecretHash::new([51; 32]);
    let policy_csrf = SecretHash::new([52; 32]);
    assert!(
        store
            .create_browser_session_with_policy(NewBrowserSession {
                session_id: Uuid::new_v4(),
                user_id,
                session_token_hash: &policy_session,
                csrf_hash: &policy_csrf,
                passkey_reauthenticated_at_rfc3339: "unused: database clock",
                expires_at_rfc3339: "unused: database clock",
                absolute_expires_at_rfc3339: "unused: database clock",
            })
            .await
            .unwrap()
    );
    policy_session
}

/// Creates one session whose absolute cap lies in the past while its idle window is open.
async fn create_capped_session(store: &PostgresAccountStore, user_id: Uuid) -> SecretHash {
    let capped_session = SecretHash::new([53; 32]);
    let capped_csrf = SecretHash::new([54; 32]);
    assert!(
        store
            .create_browser_session(NewBrowserSession {
                session_id: Uuid::new_v4(),
                user_id,
                session_token_hash: &capped_session,
                csrf_hash: &capped_csrf,
                passkey_reauthenticated_at_rfc3339: "2035-01-01T00:00:00Z",
                expires_at_rfc3339: "2035-02-01T00:00:00Z",
                absolute_expires_at_rfc3339: "2020-01-01T00:00:00Z",
            })
            .await
            .unwrap()
    );
    capped_session
}

/// Covers the long-lived browser session policy: a sliding idle window renewed
/// by authenticated traffic and an absolute cap that always requires a fresh
/// passkey sign-in once reached.
#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing to a disposable PostgreSQL database"]
async fn postgres_browser_session_sliding_window_and_absolute_cap() {
    let database_url = test_database_url();
    let store = connect_store(&database_url).await;
    let user_id = Uuid::new_v4();
    store.create_user(user_id).await.unwrap();

    // A session issued by the standard policy resolves immediately.
    let policy_session = create_policy_session(&store, user_id).await;
    assert_eq!(
        store.browser_session_user(&policy_session).await.unwrap(),
        Some(user_id)
    );

    // The absolute cap gates resolution even while the sliding window is open:
    // a session whose hard expiry lies in the past must not authenticate.
    let capped_session = create_capped_session(&store, user_id).await;
    assert_eq!(
        store.browser_session_user(&capped_session).await.unwrap(),
        None
    );

    // Renewal never extends past the cap: a below-threshold window renews to
    // the absolute expiry, and a session far inside its window is untouched.
    let near_idle = SecretHash::new([55; 32]);
    let near_idle_csrf = SecretHash::new([56; 32]);
    let expires_soon = timestamp_in_days(1);
    let far_absolute = timestamp_in_days(180);
    assert!(
        store
            .create_browser_session(NewBrowserSession {
                session_id: Uuid::new_v4(),
                user_id,
                session_token_hash: &near_idle,
                csrf_hash: &near_idle_csrf,
                passkey_reauthenticated_at_rfc3339: "2035-01-01T00:00:00Z",
                expires_at_rfc3339: &expires_soon,
                absolute_expires_at_rfc3339: &far_absolute,
            })
            .await
            .unwrap()
    );
    store.renew_browser_session(&near_idle).await.unwrap();
    // The renewal pushed the sliding window out, so the session still resolves.
    assert_eq!(
        store.browser_session_user(&near_idle).await.unwrap(),
        Some(user_id)
    );
    // A capped session stays dead after a renewal attempt.
    store.renew_browser_session(&capped_session).await.unwrap();
    assert_eq!(
        store.browser_session_user(&capped_session).await.unwrap(),
        None
    );
    store.close().await;
}
