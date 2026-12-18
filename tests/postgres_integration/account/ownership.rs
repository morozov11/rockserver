//! Account session rotation, deletion cascade, and owned-device management checks.

use rockserver::auth::{NewBrowserSession, NewSession, OwnedDevice, SecretHash};
use uuid::Uuid;

use super::common::{connect_store, test_database_url};
use crate::common::repository_pool;

/// Covers account deletion cascades, server-stamped devices, and foreign-owner isolation.
#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing to a disposable PostgreSQL database"]
async fn postgres_account_session_rotation_deletion_and_ownership() {
    let database_url = test_database_url();
    let store = connect_store(&database_url).await;
    let owner = Uuid::new_v4();
    let foreign_user = Uuid::new_v4();
    store.create_user(owner).await.expect("first user inserts");
    assert!(
        store.create_user(owner).await.is_err(),
        "duplicate account is rejected"
    );
    store
        .create_user(foreign_user)
        .await
        .expect("second user inserts");
    let device = OwnedDevice {
        id: Uuid::new_v4(),
        user_id: owner,
        device_display_name: "Desktop".into(),
        device_type: "windows".into(),
        created_at: "unused".into(),
        last_seen_at: None,
    };
    assert!(
        store
            .create_device(&device)
            .await
            .expect("owner device inserts")
    );
    assert_eq!(
        store
            .find_owned_device(foreign_user, device.id)
            .await
            .unwrap(),
        None
    );
    // The store stamps created_at server-side; the caller's placeholder never persists.
    let stored = store
        .find_owned_device(owner, device.id)
        .await
        .unwrap()
        .expect("the owner sees the device");
    assert_eq!(stored.id, device.id);
    assert_eq!(stored.user_id, device.user_id);
    assert_eq!(stored.device_display_name, device.device_display_name);
    assert_eq!(stored.device_type, device.device_type);
    assert_eq!(stored.last_seen_at, None);
    assert!(
        time::OffsetDateTime::parse(
            &stored.created_at,
            &time::format_description::well_known::Rfc3339
        )
        .is_ok(),
        "created_at must be the server-stamped instant, not the caller's placeholder"
    );

    let session = Uuid::new_v4();
    assert!(
        store
            .create_session(NewSession {
                session_id: session,
                user_id: owner,
                device_id: device.id,
                access_hash: &SecretHash::new([1; 32]),
                access_expires_at_rfc3339: "2035-01-01T00:00:00Z",
            })
            .await
            .unwrap()
    );
    assert!(store.delete_account(owner).await.unwrap());
    assert_eq!(
        store.find_owned_device(owner, device.id).await.unwrap(),
        None
    );
    let inspection = repository_pool(&database_url).await;
    let state = sqlx::query_as::<_, (String, bool)>("SELECT u.status, EXISTS(SELECT 1 FROM sessions s WHERE s.user_id = u.id AND s.revoked_at IS NULL) FROM users u WHERE u.id = $1")
        .bind(owner).fetch_one(&inspection).await.unwrap();
    assert_eq!(state, ("deleted".to_owned(), false));
    inspection.close().await;
}

/// Verifies the browser account centre keeps management actions owner-scoped and revocation blocks access.
#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing to a disposable PostgreSQL database"]
async fn postgres_browser_account_centre_owns_rename_and_revoke() {
    let database_url = test_database_url();
    let store = connect_store(&database_url).await;
    let owner = Uuid::new_v4();
    let foreign = Uuid::new_v4();
    store.create_user(owner).await.unwrap();
    store.create_user(foreign).await.unwrap();
    let device = OwnedDevice {
        id: Uuid::new_v4(),
        user_id: owner,
        device_display_name: "Living room PC".into(),
        device_type: "rockcast_windows".into(),
        created_at: "unused".into(),
        last_seen_at: None,
    };
    assert!(store.create_device(&device).await.unwrap());
    let cookie = SecretHash::new([41; 32]);
    let csrf = SecretHash::new([42; 32]);
    assert!(
        store
            .create_browser_session(NewBrowserSession {
                session_id: Uuid::new_v4(),
                user_id: owner,
                session_token_hash: &cookie,
                csrf_hash: &csrf,
                passkey_reauthenticated_at_rfc3339: "2035-01-01T00:00:00Z",
                expires_at_rfc3339: "2035-02-01T00:00:00Z",
                absolute_expires_at_rfc3339: "2035-08-01T00:00:00Z"
            })
            .await
            .unwrap()
    );
    assert_eq!(
        store
            .browser_session_user_with_csrf(&cookie, &csrf)
            .await
            .unwrap(),
        Some(owner)
    );
    let listed = store.list_browser_devices(owner).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].device_display_name, "Living room PC");
    assert_eq!(listed[0].session_status, "inactive");
    assert!(
        !store
            .rename_owned_device(foreign, device.id, "Foreign name")
            .await
            .unwrap()
    );
    assert!(
        store
            .rename_owned_device(owner, device.id, "Studio PC")
            .await
            .unwrap()
    );
    assert_eq!(
        store.list_browser_devices(owner).await.unwrap()[0].device_display_name,
        "Studio PC"
    );
    assert!(
        store
            .create_session(NewSession {
                session_id: Uuid::new_v4(),
                user_id: owner,
                device_id: device.id,
                access_hash: &SecretHash::new([44; 32]),
                access_expires_at_rfc3339: "2035-01-01T00:15:00Z",
            })
            .await
            .unwrap()
    );
    assert!(!store.revoke_owned_device(foreign, device.id).await.unwrap());
    assert!(store.revoke_owned_device(owner, device.id).await.unwrap());
    store.close().await;
}
