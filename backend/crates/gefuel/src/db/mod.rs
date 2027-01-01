//! PostgreSQL access: pool, embedded migrations, queries.
//!
//! Queries use `sqlx::query!` and friends, checked at compile time against the
//! committed metadata in `backend/.sqlx/` (refresh it with `./dev prepare`).

use std::{str::FromStr, sync::LazyLock, time::Duration};

use sqlx::{
    PgConnection, PgPool,
    migrate::Migrator,
    postgres::{PgConnectOptions, PgPoolOptions},
};

use crate::config::Config;

/// The migrations, embedded in the binary. Forward only; they run at startup
/// under sqlx's advisory lock, so several instances can start together.
///
/// Applied migrations this binary does not know are ignored, so the previous
/// release starts on the schema of the next one (architecture, section 4). A known
/// migration whose content changed is still an error.
pub static MIGRATOR: LazyLock<Migrator> = LazyLock::new(|| {
    let mut migrator = sqlx::migrate!("../../migrations");
    migrator.set_ignore_missing(true);
    migrator
});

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
    MIGRATOR.run(pool).await?;
    let unknown = unknown_migrations(pool).await?;
    if let Some(newest) = unknown.last() {
        tracing::warn!(
            newest,
            count = unknown.len(),
            "the database is newer than this version of Gefuel: a later version has updated it"
        );
    }
    Ok(())
}

/// Versions of the applied migrations this binary does not have, oldest first: a
/// newer version of the app has updated the database.
pub async fn unknown_migrations(pool: &PgPool) -> Result<Vec<i64>, sqlx::Error> {
    // Not `query!`: the table is sqlx's own, not part of our migrations.
    let mut versions: Vec<i64> =
        sqlx::query_scalar("SELECT version FROM _sqlx_migrations ORDER BY version")
            .fetch_all(pool)
            .await?;
    versions.retain(|version| !MIGRATOR.version_exists(*version));
    Ok(versions)
}

/// Cheap round trip, for the health route.
pub async fn ping(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query!("SELECT 1 AS ok").fetch_one(pool).await?;
    Ok(())
}

/// Jobs that never run twice at once, however many instances of the app share the
/// database. The numbers are the keys of PostgreSQL advisory locks: never reuse one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobLock {
    Purge = 1,
    ExchangeRates = 2,
    Stations = 3,
    Reminders = 4,
}

/// First half of the advisory lock keys of the jobs ("GFUL"), apart from sqlx's own lock.
const JOB_LOCKS: i32 = 0x4746_554C;

/// Takes the job's lock until the transaction ends, however it ends. False: another
/// instance has it.
pub async fn try_job_lock(conn: &mut PgConnection, lock: JobLock) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT pg_try_advisory_xact_lock($1, $2) AS "taken!""#,
        JOB_LOCKS,
        lock as i32,
    )
    .fetch_one(conn)
    .await
}

/// A database error for the log, without anything of a row: the message of
/// PostgreSQL can quote values, its code and the constraint's name cannot.
#[must_use]
pub fn error_for_log(error: &sqlx::Error) -> String {
    match error {
        sqlx::Error::Database(error) => format!(
            "database error {} {}",
            error.code().unwrap_or_default(),
            error.constraint().unwrap_or_default()
        )
        .trim_end()
        .to_owned(),
        sqlx::Error::PoolTimedOut => "no database connection was free in time".to_owned(),
        sqlx::Error::Io(error) => format!("database connection: {}", error.kind()),
        _ => "database error".to_owned(),
    }
}

pub mod access_keys;
pub mod audit;
pub mod channels;
pub mod costs;
pub mod exchange_rates;
pub mod export;
pub mod fuel_stops;
pub mod imports;
pub mod inbox;
pub mod instance;
pub mod invitations;
pub mod limits;
pub mod login_failures;
pub mod map_stations;
pub mod members;
pub mod oidc;
pub mod plans;
pub mod purge;
pub mod push;
pub mod sessions;
pub mod totp;
pub mod users;
pub mod vehicles;
