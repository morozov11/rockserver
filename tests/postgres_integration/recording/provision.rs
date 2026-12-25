//! Disposable PostgreSQL test for operator CLI bridge provisioning semantics.

use std::env;
use std::process::Command;

use rockserver::{
    ha_bridge::{BridgeStore, credential_hash},
    persistence::{PostgresAccountStore, PostgresHaBridgeStore, PostgresRecordingStore},
    recording::RecordingStore,
};
use sqlx::PgPool;
use uuid::Uuid;

fn run_admin_provision(database_url: &str, owner: Uuid) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_ha_bridge_admin"))
        .args([
            "provision",
            &owner.to_string(),
            "weather.home",
            "sensor.room_temperature",
        ])
        .env("DATABASE_URL", database_url)
        .output()
        .expect("ha_bridge_admin must spawn");
    assert!(
        output.status.success(),
        "ha_bridge_admin provision failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let secret = String::from_utf8(output.stdout)
        .expect("ha_bridge_admin stdout must be UTF-8")
        .trim()
        .to_owned();
    assert!(secret.starts_with("ha1."));
    secret
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing to a disposable PostgreSQL database"]
async fn ha_bridge_admin_provision_resets_recording_opt_in_and_ingest_state() {
    let url = env::var("TEST_DATABASE_URL").expect("isolated disposable database URL");
    let accounts = PostgresAccountStore::connect(&url).await.unwrap();
    let store = PostgresRecordingStore::connect(&url).await.unwrap();
    let pool = PgPool::connect(&url).await.unwrap();
    let owner = Uuid::new_v4();
    accounts.create_user(owner).await.unwrap();
    let bridge = PostgresHaBridgeStore::from_pool(pool.clone());

    assert!(
        bridge
            .provision(
                owner,
                &credential_hash("ha1.initial-cli-provision"),
                &[],
                "weather.home",
            )
            .await
            .unwrap()
    );
    assert!(store.set_record_tracks_enabled(owner, true).await.unwrap());
    sqlx::query("UPDATE home_assistant_integrations SET last_ingest_at = now() WHERE user_id = $1")
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();

    let secret = run_admin_provision(&url, owner);
    let state: (bool, bool, bool) = sqlx::query_as(
        "SELECT record_tracks, last_ingest_at IS NULL, revoked_at IS NULL \
         FROM home_assistant_integrations WHERE user_id = $1",
    )
    .bind(owner)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(state, (false, true, true));
    assert!(
        bridge
            .authenticate(&credential_hash(&secret))
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        bridge
            .authenticate(&credential_hash("ha1.initial-cli-provision"))
            .await
            .unwrap()
            .is_none()
    );

    assert!(store.set_record_tracks_enabled(owner, true).await.unwrap());
    bridge.revoke(owner).await.unwrap();
    sqlx::query("UPDATE home_assistant_integrations SET last_ingest_at = now() WHERE user_id = $1")
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    let secret = run_admin_provision(&url, owner);
    let state: (bool, bool, bool) = sqlx::query_as(
        "SELECT record_tracks, last_ingest_at IS NULL, revoked_at IS NULL \
         FROM home_assistant_integrations WHERE user_id = $1",
    )
    .bind(owner)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(state, (false, true, true));
    assert!(
        bridge
            .authenticate(&credential_hash(&secret))
            .await
            .unwrap()
            .is_some()
    );
    assert!(!store.record_tracks_enabled(owner).await.unwrap());

    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    accounts.close().await;
    store.close().await;
    pool.close().await;
}
