//! `sessions`: server-side login sessions, looked up by the SHA-256 of the token.

use serde_json::json;
use sqlx::{PgConnection, PgExecutor, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{
    auth::{
        SessionState,
        session::{ABSOLUTE_LIFETIME, IDLE_LIFETIME, TOUCH_INTERVAL},
    },
    db::{
        audit::{self, Action},
        limits::SESSIONS_MAX,
    },
};

fn days(duration: time::Duration) -> i32 {
    i32::try_from(duration.whole_days()).expect("lifetime in days fits i32")
}

/// A new session; returns its ID. It ends [`ABSOLUTE_LIFETIME`] from now at the latest. Of more than
/// [`SESSIONS_MAX`] devices the one that was not used for the longest time is signed out, with an audit entry; a
/// password step that waits for its code signs nobody out. To be called in a transaction.
pub async fn create(
    conn: &mut PgConnection,
    token_hash: &[u8],
    user_id: Uuid,
    state: &str,
    auth_method: &str,
    user_agent: Option<&str>,
) -> Result<Uuid, sqlx::Error> {
    if state == SessionState::Active.as_str() {
        let ended = sqlx::query_scalar!(
            "DELETE FROM sessions WHERE id IN (
                 SELECT id FROM sessions WHERE user_id = $1 AND state = 'active'
                 ORDER BY last_seen_at DESC, id DESC OFFSET $2)
             RETURNING id",
            user_id,
            // With the new one.
            SESSIONS_MAX - 1,
        )
        .fetch_all(&mut *conn)
        .await?;
        for id in ended {
            audit::record(
                &mut *conn,
                Some(user_id),
                Action::SessionEnded,
                Some(("session", id)),
                json!({ "reason": "too_many_devices" }),
            )
            .await?;
        }
    }
    sqlx::query_scalar!(
        "INSERT INTO sessions (token_hash, user_id, state, auth_method, authenticated_at,
                               last_seen_at, idle_expires_at, absolute_expires_at, user_agent)
         VALUES ($1, $2, $3, $4, now(), now(),
                 now() + make_interval(days => $5), now() + make_interval(days => $6), $7)
         RETURNING id",
        token_hash,
        user_id,
        state,
        auth_method,
        days(IDLE_LIFETIME),
        days(ABSOLUTE_LIFETIME),
        user_agent,
    )
    .fetch_one(conn)
    .await
}

/// A live session and the user it belongs to.
#[derive(Debug, Clone)]
pub struct Found {
    pub id: Uuid,
    pub user_id: Uuid,
    pub state: String,
    pub auth_method: String,
    pub authenticated_at: OffsetDateTime,
    pub last_seen_at: OffsetDateTime,
    pub username: String,
    pub is_admin: bool,
    pub must_change_password: bool,
    pub now: OffsetDateTime,
}

/// The session for a token hash, if it has not expired (idle or absolute; a
/// session waiting for its second factor after 5 minutes) and its user is not
/// disabled.
pub async fn find(pool: &PgPool, token_hash: &[u8]) -> Result<Option<Found>, sqlx::Error> {
    sqlx::query_as!(
        Found,
        r#"SELECT s.id, s.user_id, s.state, s.auth_method, s.authenticated_at, s.last_seen_at,
                  u.username, u.is_admin, u.must_change_password, now() AS "now!"
           FROM sessions s JOIN users u ON u.id = s.user_id
           WHERE s.token_hash = $1
             AND s.idle_expires_at > now()
             AND s.absolute_expires_at > now()
             AND (s.state = 'active' OR s.created_at > now() - interval '5 minutes')
             AND u.disabled_at IS NULL"#,
        token_hash,
    )
    .fetch_optional(pool)
    .await
}

/// Records use and extends the idle lifetime (never past the absolute end).
/// Written at most once per [`TOUCH_INTERVAL`].
pub async fn touch(pool: &PgPool, found: &Found) -> Result<(), sqlx::Error> {
    if found.now - found.last_seen_at < TOUCH_INTERVAL {
        return Ok(());
    }
    sqlx::query!(
        "UPDATE sessions
         SET last_seen_at = now(),
             idle_expires_at = LEAST(now() + make_interval(days => $2), absolute_expires_at)
         WHERE id = $1",
        found.id,
        days(IDLE_LIFETIME),
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Ends a session waiting for its second factor and returns its user, if it
/// is still live (5 minutes from its start). Only one request can take it, so
/// one password step never yields two sessions.
pub async fn take_pending(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "DELETE FROM sessions
         WHERE id = $1 AND state = 'totp_pending' AND created_at > now() - interval '5 minutes'
         RETURNING user_id",
        id
    )
    .fetch_optional(executor)
    .await
}

/// Counts a wrong code typed in a session waiting for its second factor;
/// returns the new count (`None`: the session is gone).
pub async fn add_code_failure(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> Result<Option<i32>, sqlx::Error> {
    sqlx::query_scalar!(
        "UPDATE sessions SET code_failures = code_failures + 1
         WHERE id = $1 AND state = 'totp_pending'
         RETURNING code_failures",
        id
    )
    .fetch_optional(executor)
    .await
}

/// Records that the password was typed again now (step-up).
pub async fn reauthenticated(executor: impl PgExecutor<'_>, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE sessions SET authenticated_at = now() WHERE id = $1",
        id
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Sets when the session's user last proved who they are (step-up), at most
/// now: the provider's `auth_time` for a sign-in through it, or the previous
/// session's value when a session is replaced.
pub async fn set_authenticated_at(
    executor: impl PgExecutor<'_>,
    token_hash: &[u8],
    at: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE sessions SET authenticated_at = least($2, now()) WHERE token_hash = $1",
        token_hash,
        at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Ends the session with this token hash, whatever its state: `next` signs in with the same browser. Push
/// messages to it go on if it is the same person, and end if it was someone else's.
pub async fn replace_by_token(
    executor: impl PgExecutor<'_>,
    token_hash: &[u8],
    next: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "WITH kept AS (
             UPDATE push_devices d SET session_id = NULL FROM sessions s
             WHERE s.token_hash = $1 AND d.session_id = s.id AND d.user_id = $2)
         DELETE FROM sessions WHERE token_hash = $1",
        token_hash,
        next,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Ends a session, and the push messages to its browser.
pub async fn delete(executor: impl PgExecutor<'_>, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!("DELETE FROM sessions WHERE id = $1", id)
        .execute(executor)
        .await?;
    Ok(())
}

/// Ends a session of `user_id`, with the push messages to its browser; false when there is no such session of theirs.
pub async fn delete_own(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    user_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query!(
        "DELETE FROM sessions WHERE id = $1 AND user_id = $2",
        id,
        user_id
    )
    .execute(executor)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Ends every session of a user (password reset, account disabled), and push messages to every device.
/// Returns how many sessions there were.
pub async fn delete_all_of_user(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<u64, sqlx::Error> {
    let done = sqlx::query!(
        "WITH devices AS (DELETE FROM push_devices WHERE user_id = $1)
         DELETE FROM sessions WHERE user_id = $1",
        user_id
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected())
}

/// Ends every session of a user but `keep` (the person asked for it, or the second factor changed: other
/// devices must sign in again), with the push messages to them. Returns how many were ended.
pub async fn delete_others_of_user(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    keep: Uuid,
) -> Result<u64, sqlx::Error> {
    let done = sqlx::query!(
        "WITH devices AS (DELETE FROM push_devices WHERE user_id = $1 AND session_id IS DISTINCT FROM $2)
         DELETE FROM sessions WHERE user_id = $1 AND id <> $2",
        user_id,
        keep
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected())
}

/// Ends the sessions of a user that began at the identity provider, but `keep` (an identity was
/// unlinked: whoever signed in with it must not stay), with the push messages to them. Returns how
/// many were ended.
pub async fn delete_other_oidc_of_user(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    keep: Option<Uuid>,
) -> Result<u64, sqlx::Error> {
    let done = sqlx::query!(
        "DELETE FROM sessions WHERE user_id = $1 AND id IS DISTINCT FROM $2 AND auth_method = 'oidc'",
        user_id,
        keep
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected())
}

/// Removes a user's expired sessions (they no longer work anyway; push messages to their browsers go on:
/// nobody signed out), including password steps whose 5 minutes for the second factor are over.
pub async fn purge_expired_of_user(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "WITH kept AS (
             UPDATE push_devices d SET session_id = NULL FROM sessions s
             WHERE s.user_id = $1 AND d.session_id = s.id
               AND (s.idle_expires_at <= now() OR s.absolute_expires_at <= now()))
         DELETE FROM sessions
         WHERE user_id = $1
           AND (idle_expires_at <= now() OR absolute_expires_at <= now()
                OR (state = 'totp_pending' AND created_at <= now() - interval '5 minutes'))",
        user_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct Listed {
    pub id: Uuid,
    pub auth_method: String,
    pub created_at: OffsetDateTime,
    pub last_seen_at: OffsetDateTime,
    pub user_agent: Option<String>,
}

/// The user's live sessions, most recently used first.
pub async fn list_of_user(pool: &PgPool, user_id: Uuid) -> Result<Vec<Listed>, sqlx::Error> {
    sqlx::query_as!(
        Listed,
        "SELECT id, auth_method, created_at, last_seen_at, user_agent
         FROM sessions
         WHERE user_id = $1 AND state = 'active'
           AND idle_expires_at > now() AND absolute_expires_at > now()
         ORDER BY last_seen_at DESC, id DESC",
        user_id
    )
    .fetch_all(pool)
    .await
}

/// Counts a wrong current password typed in this session; returns the new count.
pub async fn add_password_failure(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> Result<i32, sqlx::Error> {
    sqlx::query_scalar!(
        "UPDATE sessions SET password_failures = password_failures + 1 WHERE id = $1
         RETURNING password_failures",
        id
    )
    .fetch_optional(executor)
    .await
    .map(|count| count.unwrap_or(i32::MAX))
}
