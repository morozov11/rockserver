//! Shared PostgreSQL connection helpers for the account persistence integration tests.

use std::env;

use rockserver::persistence::PostgresAccountStore;

/// Reads the isolated PostgreSQL URL required by the ignored account tests.
pub(super) fn test_database_url() -> String {
    env::var("TEST_DATABASE_URL").expect("set TEST_DATABASE_URL to an isolated PostgreSQL database")
}

/// Connects the account store and runs its migrations against the test database.
pub(super) async fn connect_store(database_url: &str) -> PostgresAccountStore {
    PostgresAccountStore::connect(database_url)
        .await
        .expect("account migrations must succeed")
}
