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
    /// An admin, and the first-run setup is not finished yet.
    pub setup_pending: bool,
}

pub async fn profile(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> Result<Option<Profile>, sqlx::Error> {
    sqlx::query_as!(
        Profile,
        r#"SELECT u.id, u.username, u.display_name, u.is_admin, u.must_change_password, u.language,
                  u.color_mode, u.password_changed_at,
                  (u.is_admin AND s.setup_completed_at IS NULL) AS "setup_pending!"
           FROM users u CROSS JOIN instance_settings s WHERE u.id = $1"#,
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
        "UPDATE users SET password_hash = $2, must_change_password = false, password_changed_at = now(),
                          initial_password_generated_at = NULL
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

/// Number of users (first run: zero).
pub async fn count(executor: impl PgExecutor<'_>) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM users"#)
        .fetch_one(executor)
        .await
}

/// The first user: instance admin, must change the password. `generated`: the
/// password was generated and printed (replaced at every start until used).
pub async fn create_first_admin(
    executor: impl PgExecutor<'_>,
    username: &str,
    display_name: &str,
    hash: &str,
    generated: bool,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO users (username, display_name, password_hash, is_admin, must_change_password,
                            initial_password_generated_at)
         VALUES ($1, $2, $3, true, true, CASE WHEN $4 THEN now() END)
         RETURNING id",
        username,
        display_name,
        hash,
        generated,
    )
    .fetch_one(executor)
    .await
}

/// A user whose generated first-run password was never used.
#[derive(Debug, Clone)]
pub struct UnusedGenerated {
    pub id: Uuid,
    /// Since the password was generated (by the database's clock).
    pub age: time::Duration,
}

pub async fn unused_generated_password(
    executor: impl PgExecutor<'_>,
) -> Result<Option<UnusedGenerated>, sqlx::Error> {
    let row = sqlx::query!(
        r#"SELECT id, initial_password_generated_at AS "generated_at!", now() AS "now!"
           FROM users WHERE initial_password_generated_at IS NOT NULL
           ORDER BY initial_password_generated_at LIMIT 1"#
    )
    .fetch_optional(executor)
    .await?;
    Ok(row.map(|row| UnusedGenerated {
        id: row.id,
        age: row.now - row.generated_at,
    }))
}

/// Replaces an unused generated first-run password (at a start).
pub async fn replace_initial_password(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    hash: &str,
    generated: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE users
         SET password_hash = $2, must_change_password = true,
             initial_password_generated_at = CASE WHEN $3 THEN now() END
         WHERE id = $1",
        id,
        hash,
        generated,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// After a successful login: a generated first-run password has now been used
/// and is no longer replaced at the next start.
pub async fn mark_password_used(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE users SET initial_password_generated_at = NULL
         WHERE id = $1 AND initial_password_generated_at IS NOT NULL",
        id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// A password set by an operator (`gefuel admin reset-password`): the user
/// must change it at the next login.
pub async fn reset_password(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    hash: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE users SET password_hash = $2, must_change_password = true, password_changed_at = now(),
                          initial_password_generated_at = NULL
         WHERE id = $1",
        id,
        hash,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// The ID of the user with this canonical username.
pub async fn id_by_username(
    executor: impl PgExecutor<'_>,
    username: &str,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!("SELECT id FROM users WHERE username = $1", username)
        .fetch_optional(executor)
        .await
}

/// Renames a user (canonical username). False when the name is taken.
pub async fn rename(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    username: &str,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE users SET username = $2 WHERE id = $1
         AND NOT EXISTS (SELECT 1 FROM users WHERE username = $2 AND id <> $1)",
        id,
        username,
    )
    .execute(executor)
    .await;
    match done {
        Ok(done) => Ok(done.rows_affected() == 1),
        // Taken by a concurrent insert or rename.
        Err(sqlx::Error::Database(error)) if error.is_unique_violation() => Ok(false),
        Err(error) => Err(error),
    }
}
