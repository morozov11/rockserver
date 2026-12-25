//! Operator-only provisioning and revocation for one owner's Home Assistant bridge.

use ring::rand::{SecureRandom, SystemRandom};
use rockserver::{
    ha_bridge::{BridgeStore, valid_selection},
    persistence::PostgresHaBridgeStore,
};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::{env, error::Error};
use uuid::Uuid;

fn token() -> Result<(String, [u8; 32]), Box<dyn Error>> {
    let mut random = [0_u8; 32];
    SystemRandom::new()
        .fill(&mut random)
        .map_err(|_| "secure random source failed")?;
    let secret = random
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let token = format!("ha1.{secret}");
    let hash = Sha256::digest(token.as_bytes()).into();
    Ok((token, hash))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = env::args().collect();
    let (Some(command), Some(owner)) = (args.get(1), args.get(2)) else {
        return Err("usage: ha_bridge_admin provision|rotate|revoke USER_UUID [weather.entity sensor.entity ...]".into());
    };
    let owner = Uuid::parse_str(owner)?;
    let pool = PgPool::connect(&env::var("DATABASE_URL")?).await?;
    sqlx::migrate!().run(&pool).await?;
    match command.as_str() {
        "provision" => {
            let Some(weather) = args.get(3) else {
                return Err("one weather.entity is required".into());
            };
            let sensors = args.get(4..).unwrap_or(&[]).to_vec();
            if !valid_selection(&sensors, weather) {
                return Err("expected at most 128 sensor.entity IDs".into());
            }
            let (secret, hash) = token()?;
            let bridge = PostgresHaBridgeStore::from_pool(pool.clone());
            if !bridge
                .provision(owner, &hash, &sensors, weather)
                .await
                .map_err(|_| "home assistant bridge storage unavailable")?
            {
                return Err("active owner account not found".into());
            }
            // The operator captures this once in a protected secret; no token is persisted or logged.
            println!("{secret}");
        }
        "rotate" => {
            let id: Uuid = sqlx::query_scalar("SELECT id FROM home_assistant_integrations WHERE user_id = $1 AND revoked_at IS NULL")
                .bind(owner).fetch_one(&pool).await?;
            let (secret, hash) = token()?;
            sqlx::query("UPDATE home_assistant_integrations SET credential_hash = $2, epoch = NULL, revision = 0, last_payload_hash = NULL WHERE id = $1")
                .bind(id).bind(hash.to_vec()).execute(&pool).await?;
            println!("{secret}");
        }
        "revoke" => {
            let changed = sqlx::query("UPDATE home_assistant_integrations SET revoked_at = now(), epoch = NULL, revision = 0, last_payload_hash = NULL WHERE user_id = $1 AND revoked_at IS NULL")
                .bind(owner).execute(&pool).await?.rows_affected();
            println!("revoked={changed}");
        }
        _ => return Err("unknown command".into()),
    }
    Ok(())
}
