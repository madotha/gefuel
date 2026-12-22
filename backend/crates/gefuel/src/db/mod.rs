//! PostgreSQL access: pool, embedded migrations, queries.
//!
//! Queries use `sqlx::query!` and friends, checked at compile time against the
//! committed metadata in `backend/.sqlx/` (refresh it with `./dev prepare`).

use std::{str::FromStr, time::Duration};

use sqlx::{
    PgPool,
    migrate::Migrator,
    postgres::{PgConnectOptions, PgPoolOptions},
};

use crate::config::Config;

/// The migrations, embedded in the binary. Forward only; they run at startup
/// under sqlx's advisory lock, so several instances can start together.
pub static MIGRATOR: Migrator = sqlx::migrate!("../../migrations");

const MAX_CONNECTIONS: u32 = 10;
const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(5);

pub async fn connect(config: &Config) -> Result<PgPool, sqlx::Error> {
    // The URL (with its password) is only handed to sqlx, never logged.
    let options = PgConnectOptions::from_str(config.database_url.expose())?;
    PgPoolOptions::new()
        .max_connections(MAX_CONNECTIONS)
        .acquire_timeout(ACQUIRE_TIMEOUT)
        .connect_with(options)
        .await
}

pub async fn migrate(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    MIGRATOR.run(pool).await
}

/// Cheap round trip, for the health route.
pub async fn ping(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query!("SELECT 1 AS ok").fetch_one(pool).await?;
    Ok(())
}

pub mod audit;
pub mod fuel_stops;
pub mod instance;
pub mod invitations;
pub mod login_failures;
pub mod oidc;
pub mod sessions;
pub mod totp;
pub mod users;
pub mod vehicles;
