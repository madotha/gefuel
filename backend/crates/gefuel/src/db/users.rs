//! `users`.

use sqlx::{PgExecutor, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

/// What a login needs to know about a user.
#[derive(Debug, Clone)]
pub struct LoginUser {
    pub id: Uuid,
    pub username: String,
    pub password_hash: Option<String>,
    pub is_admin: bool,
    pub disabled: bool,
}

/// By canonical username (see `auth::username::canonical`).
pub async fn find_for_login(
    pool: &PgPool,
    username: &str,
) -> Result<Option<LoginUser>, sqlx::Error> {
    sqlx::query_as!(
        LoginUser,
        r#"SELECT id, username, password_hash, is_admin, disabled_at IS NOT NULL AS "disabled!"
           FROM users WHERE username = $1"#,
        username,
    )
    .fetch_optional(pool)
    .await
}

/// The signed-in user's own view of their account.
#[derive(Debug, Clone)]
pub struct Profile {
    pub id: Uuid,
    pub username: String,
    pub display_name: String,
    pub is_admin: bool,
    pub must_change_password: bool,
    pub language: Option<String>,
    pub color_mode: String,
    pub password_changed_at: Option<OffsetDateTime>,
}

pub async fn profile(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> Result<Option<Profile>, sqlx::Error> {
    sqlx::query_as!(
        Profile,
        "SELECT id, username, display_name, is_admin, must_change_password, language, color_mode,
                password_changed_at
         FROM users WHERE id = $1",
        id,
    )
    .fetch_optional(executor)
    .await
}

pub async fn password_hash(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar!("SELECT password_hash FROM users WHERE id = $1", id)
        .fetch_optional(executor)
        .await
        .map(Option::flatten)
}

/// A new password chosen by the user: clears `must_change_password`.
pub async fn set_password(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    hash: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE users SET password_hash = $2, must_change_password = false, password_changed_at = now()
         WHERE id = $1",
        id,
        hash,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// The same password, hashed again with the current parameters. Only replaces `old`: if the
/// password changed in the meantime nothing happens. True if the hash was replaced.
pub async fn replace_hash(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    old: &str,
    new: &str,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE users SET password_hash = $3 WHERE id = $1 AND password_hash = $2",
        id,
        old,
        new
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// The stored hash, locking the row until the transaction ends.
pub async fn password_hash_for_update(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT password_hash FROM users WHERE id = $1 FOR UPDATE",
        id
    )
    .fetch_optional(executor)
    .await
    .map(Option::flatten)
}
