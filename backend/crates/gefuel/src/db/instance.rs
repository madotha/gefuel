//! `instance_settings` (one row).

use sqlx::{PgExecutor, PgPool};
use time::OffsetDateTime;

#[derive(Debug, Clone)]
pub struct PublicSettings {
    pub instance_name: String,
    pub default_language: String,
    pub password_login: String,
}

/// The settings anyone may see.
pub async fn public_settings(pool: &PgPool) -> Result<PublicSettings, sqlx::Error> {
    sqlx::query_as!(
        PublicSettings,
        "SELECT instance_name, default_language, password_login FROM instance_settings"
    )
    .fetch_one(pool)
    .await
}

/// All settings, for admins.
#[derive(Debug, Clone)]
pub struct Settings {
    pub instance_name: String,
    pub default_language: String,
    pub default_currency: String,
    pub password_login: String,
    pub invite_new_users: String,
    pub setup_completed_at: Option<OffsetDateTime>,
}

pub async fn settings(executor: impl PgExecutor<'_>) -> Result<Settings, sqlx::Error> {
    sqlx::query_as!(
        Settings,
        r#"SELECT instance_name, default_language, default_currency AS "default_currency!",
                  password_login, invite_new_users, setup_completed_at
           FROM instance_settings"#
    )
    .fetch_one(executor)
    .await
}

/// The basic settings the setup wizard asks for (already validated).
pub async fn update_basics(
    executor: impl PgExecutor<'_>,
    instance_name: &str,
    default_language: &str,
    default_currency: &str,
) -> Result<Settings, sqlx::Error> {
    sqlx::query_as!(
        Settings,
        r#"UPDATE instance_settings
           SET instance_name = $1, default_language = $2, default_currency = $3
           RETURNING instance_name, default_language, default_currency AS "default_currency!",
                     password_login, invite_new_users, setup_completed_at"#,
        instance_name,
        default_language,
        default_currency,
    )
    .fetch_one(executor)
    .await
}

/// Marks the setup as finished; true if it was not before.
pub async fn complete_setup(executor: impl PgExecutor<'_>) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE instance_settings SET setup_completed_at = now() WHERE setup_completed_at IS NULL"
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}
