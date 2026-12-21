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

/// The stored `password_login` mode (`all` or `break_glass`), locking the
/// settings row until the transaction ends.
pub async fn password_login_for_update(
    executor: impl PgExecutor<'_>,
) -> Result<String, sqlx::Error> {
    sqlx::query_scalar!("SELECT password_login FROM instance_settings FOR UPDATE")
        .fetch_one(executor)
        .await
}

/// The stored `invite_new_users` setting.
pub async fn invite_new_users(executor: impl PgExecutor<'_>) -> Result<String, sqlx::Error> {
    sqlx::query_scalar!("SELECT invite_new_users FROM instance_settings")
        .fetch_one(executor)
        .await
}

/// The stored `password_login` mode.
pub async fn password_login(executor: impl PgExecutor<'_>) -> Result<String, sqlx::Error> {
    sqlx::query_scalar!("SELECT password_login FROM instance_settings")
        .fetch_one(executor)
        .await
}

/// Sets `password_login` (`all` or `break_glass`; the database checks it).
pub async fn set_password_login(
    executor: impl PgExecutor<'_>,
    mode: &str,
) -> Result<Settings, sqlx::Error> {
    sqlx::query_as!(
        Settings,
        r#"UPDATE instance_settings SET password_login = $1
           RETURNING instance_name, default_language, default_currency AS "default_currency!",
                     password_login, invite_new_users, setup_completed_at"#,
        mode,
    )
    .fetch_one(executor)
    .await
}

/// Enabled instance admins with a local password: who can still sign in with
/// the password form while it is limited to admins (break-glass).
pub async fn break_glass_admins(executor: impl PgExecutor<'_>) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM users
           WHERE is_admin AND disabled_at IS NULL AND password_hash IS NOT NULL"#
    )
    .fetch_one(executor)
    .await
}

/// Sets `invite_new_users` (`admins` or `everyone`; the database checks it).
pub async fn set_invite_new_users(
    executor: impl PgExecutor<'_>,
    value: &str,
) -> Result<Settings, sqlx::Error> {
    sqlx::query_as!(
        Settings,
        r#"UPDATE instance_settings SET invite_new_users = $1
           RETURNING instance_name, default_language, default_currency AS "default_currency!",
                     password_login, invite_new_users, setup_completed_at"#,
        value,
    )
    .fetch_one(executor)
    .await
}
