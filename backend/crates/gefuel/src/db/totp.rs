//! `totp_credentials` and `totp_recovery_codes`.

use sqlx::{PgConnection, PgExecutor};
use time::OffsetDateTime;
use uuid::Uuid;

/// A user's authenticator (confirmed or still being set up).
#[derive(Debug, Clone)]
pub struct Credential {
    pub secret_enc: Vec<u8>,
    pub confirmed_at: Option<OffsetDateTime>,
    pub last_used_step: Option<i64>,
    /// Wrong codes since the last accepted second factor.
    pub failed_codes: i32,
}

impl Credential {
    #[must_use]
    pub fn confirmed(&self) -> bool {
        self.confirmed_at.is_some()
    }

    /// The last accepted step as the TOTP check takes it.
    #[must_use]
    pub fn last_step(&self) -> Option<u64> {
        self.last_used_step
            .and_then(|step| u64::try_from(step).ok())
    }
}

pub async fn find(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<Option<Credential>, sqlx::Error> {
    sqlx::query_as!(
        Credential,
        "SELECT secret_enc, confirmed_at, last_used_step, failed_codes FROM totp_credentials
         WHERE user_id = $1",
        user_id
    )
    .fetch_optional(executor)
    .await
}

/// Like [`find`], and locks the row until the transaction ends, so two requests
/// with the same code cannot both pass the replay check.
pub async fn find_for_update(
    conn: &mut PgConnection,
    user_id: Uuid,
) -> Result<Option<Credential>, sqlx::Error> {
    sqlx::query_as!(
        Credential,
        "SELECT secret_enc, confirmed_at, last_used_step, failed_codes FROM totp_credentials
         WHERE user_id = $1 FOR UPDATE",
        user_id
    )
    .fetch_optional(conn)
    .await
}

/// Whether the user has a confirmed authenticator (login then asks for a code).
pub async fn is_enabled(executor: impl PgExecutor<'_>, user_id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM totp_credentials
                          WHERE user_id = $1 AND confirmed_at IS NOT NULL) AS "enabled!""#,
        user_id
    )
    .fetch_one(executor)
    .await
}

/// Starts (or restarts) an enrolment with a new secret. False when the user
/// already has a confirmed authenticator, which is never replaced here.
pub async fn start(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    secret_enc: &[u8],
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "INSERT INTO totp_credentials (user_id, secret_enc) VALUES ($1, $2)
         ON CONFLICT (user_id) DO UPDATE
             SET secret_enc = EXCLUDED.secret_enc, last_used_step = NULL, failed_codes = 0,
                 created_at = now()
             WHERE totp_credentials.confirmed_at IS NULL",
        user_id,
        secret_enc,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Confirms the enrolment; `step` is the step of the code that confirmed it.
pub async fn confirm(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    step: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE totp_credentials SET confirmed_at = now(), last_used_step = $2
         WHERE user_id = $1",
        user_id,
        step,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Records an accepted step; it and older steps are refused from now on.
pub async fn use_step(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    step: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE totp_credentials SET last_used_step = GREATEST(COALESCE(last_used_step, 0), $2)
         WHERE user_id = $1",
        user_id,
        step,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// A second factor was accepted: the count of wrong codes starts again.
pub async fn clear_failures(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE totp_credentials SET failed_codes = 0 WHERE user_id = $1 AND failed_codes > 0",
        user_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Counts a wrong code for a user with TOTP on; returns the new count (`None`
/// without TOTP).
pub async fn count_failure(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<Option<i32>, sqlx::Error> {
    sqlx::query_scalar!(
        "UPDATE totp_credentials SET failed_codes = failed_codes + 1
         WHERE user_id = $1 AND confirmed_at IS NOT NULL
         RETURNING failed_codes",
        user_id
    )
    .fetch_optional(executor)
    .await
}

/// Replaces the user's recovery codes with new ones (hashes only).
pub async fn replace_recovery_codes(
    conn: &mut PgConnection,
    user_id: Uuid,
    hashes: &[Vec<u8>],
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM totp_recovery_codes WHERE user_id = $1",
        user_id
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "INSERT INTO totp_recovery_codes (user_id, code_hash) SELECT $1, unnest($2::bytea[])",
        user_id,
        hashes,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Uses up an unused recovery code; false when there is no such unused code.
pub async fn use_recovery_code(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    hash: &[u8],
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE totp_recovery_codes SET used_at = now()
         WHERE user_id = $1 AND code_hash = $2 AND used_at IS NULL",
        user_id,
        hash,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Unused recovery codes of the user.
pub async fn recovery_codes_left(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM totp_recovery_codes
           WHERE user_id = $1 AND used_at IS NULL"#,
        user_id
    )
    .fetch_one(executor)
    .await
}

/// Removes the authenticator and the recovery codes. Returns whether a
/// confirmed authenticator was removed.
pub async fn remove(conn: &mut PgConnection, user_id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query!(
        "DELETE FROM totp_recovery_codes WHERE user_id = $1",
        user_id
    )
    .execute(&mut *conn)
    .await?;
    let removed = sqlx::query_scalar!(
        r#"DELETE FROM totp_credentials WHERE user_id = $1
           RETURNING confirmed_at IS NOT NULL AS "confirmed!""#,
        user_id
    )
    .fetch_optional(conn)
    .await?;
    Ok(removed.unwrap_or(false))
}
