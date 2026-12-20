//! `instance_settings` (one row).

use sqlx::PgPool;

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
