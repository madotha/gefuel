//! `invitations`: links that let a new person create an account. Looked up by
//! the SHA-256 of the token; the token itself is never stored.
//!
//! An invitation is *open* while it is not accepted, not revoked, not expired,
//! and its creator may still invite: an enabled admin, or any enabled user
//! while `invite_new_users` is `everyone`. So disabling the inviter, or taking
//! the right to invite away, ends their open invitations too; disabling, an
//! admin's password or TOTP reset and losing the admin role (while only
//! admins may invite) also revoke them for good (`revoke_all_of`).

use sqlx::{PgConnection, PgExecutor};
use time::OffsetDateTime;
use uuid::Uuid;

/// An invitation is valid this long.
pub const LIFETIME_DAYS: i32 = 7;

/// A new invitation, as stored.
#[derive(Debug, Clone)]
pub struct Created {
    pub id: Uuid,
    pub created_at: OffsetDateTime,
    pub expires_at: OffsetDateTime,
}

pub async fn create(
    executor: impl PgExecutor<'_>,
    token_hash: &[u8],
    note: Option<&str>,
    created_by: Uuid,
) -> Result<Created, sqlx::Error> {
    sqlx::query_as!(
        Created,
        "INSERT INTO invitations (token_hash, kind, note, created_by, expires_at)
         VALUES ($1, 'instance', $2, $3, now() + make_interval(days => $4))
         RETURNING id, created_at, expires_at",
        token_hash,
        note,
        created_by,
        LIFETIME_DAYS,
    )
    .fetch_one(executor)
    .await
}

/// How many open invitations a user has made.
pub async fn open_count_of(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM invitations
           WHERE created_by = $1 AND kind = 'instance'
             AND accepted_at IS NULL AND revoked_at IS NULL AND expires_at > now()"#,
        user_id,
    )
    .fetch_one(executor)
    .await
}

/// An open invitation, as the invitation page sees it.
#[derive(Debug, Clone)]
pub struct Open {
    pub id: Uuid,
    pub created_by: Uuid,
    /// The inviter's display name.
    pub invited_by: String,
    pub expires_at: OffsetDateTime,
}

/// The open instance invitation with this token hash. `lock`: keep the
/// invitation locked (`FOR UPDATE`), and the inviter's row and the settings
/// row shared (`FOR SHARE`), until the transaction ends (accepting it). A
/// concurrent accept, revocation, disabling of the inviter or change of
/// `invite_new_users` waits, and the conditions are checked again on the
/// rows as they are then.
async fn find_open(
    conn: &mut PgConnection,
    token_hash: &[u8],
    lock: bool,
) -> Result<Option<Open>, sqlx::Error> {
    if lock {
        sqlx::query_as!(
            Open,
            r#"SELECT i.id, i.created_by, u.display_name AS invited_by, i.expires_at
               FROM invitations i
               JOIN users u ON u.id = i.created_by
               CROSS JOIN instance_settings s
               WHERE i.token_hash = $1 AND i.kind = 'instance'
                 AND i.accepted_at IS NULL AND i.revoked_at IS NULL AND i.expires_at > now()
                 AND u.disabled_at IS NULL
                 AND (u.is_admin OR s.invite_new_users = 'everyone')
               FOR UPDATE OF i FOR SHARE OF u, s"#,
            token_hash,
        )
        .fetch_optional(&mut *conn)
        .await
    } else {
        sqlx::query_as!(
            Open,
            r#"SELECT i.id, i.created_by, u.display_name AS invited_by, i.expires_at
               FROM invitations i
               JOIN users u ON u.id = i.created_by
               CROSS JOIN instance_settings s
               WHERE i.token_hash = $1 AND i.kind = 'instance'
                 AND i.accepted_at IS NULL AND i.revoked_at IS NULL AND i.expires_at > now()
                 AND u.disabled_at IS NULL
                 AND (u.is_admin OR s.invite_new_users = 'everyone')"#,
            token_hash,
        )
        .fetch_optional(&mut *conn)
        .await
    }
}

/// The open invitation with this token hash.
pub async fn find_open_by_token(
    conn: &mut PgConnection,
    token_hash: &[u8],
) -> Result<Option<Open>, sqlx::Error> {
    find_open(conn, token_hash, false).await
}

/// The same, locked until the transaction ends.
pub async fn lock_open_by_token(
    conn: &mut PgConnection,
    token_hash: &[u8],
) -> Result<Option<Open>, sqlx::Error> {
    find_open(conn, token_hash, true).await
}

/// The open invitation with this ID (sign-up through the identity provider:
/// the flow keeps the ID), locked until the transaction ends.
pub async fn lock_open_by_id(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<Option<Open>, sqlx::Error> {
    let token_hash = sqlx::query_scalar!("SELECT token_hash FROM invitations WHERE id = $1", id)
        .fetch_optional(&mut *conn)
        .await?;
    match token_hash {
        Some(hash) => find_open(conn, &hash, true).await,
        None => Ok(None),
    }
}

/// Marks a (locked, open) invitation as used by the new account.
pub async fn mark_accepted(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    user_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE invitations SET accepted_at = now(), accepted_by = $2 WHERE id = $1",
        id,
        user_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// An open invitation in a list.
#[derive(Debug, Clone)]
pub struct Listed {
    pub id: Uuid,
    pub note: Option<String>,
    pub created_by: Uuid,
    pub creator_username: String,
    pub created_at: OffsetDateTime,
    pub expires_at: OffsetDateTime,
}

/// Open invitations, newest first: all of them (`created_by` `None`, for
/// admins) or those of one user. Invitations that no longer work because
/// their creator was disabled or may no longer invite are not listed.
pub async fn list_open(
    executor: impl PgExecutor<'_>,
    created_by: Option<Uuid>,
) -> Result<Vec<Listed>, sqlx::Error> {
    sqlx::query_as!(
        Listed,
        r#"SELECT i.id, i.note, i.created_by, u.username AS creator_username, i.created_at,
                  i.expires_at
           FROM invitations i
           JOIN users u ON u.id = i.created_by
           CROSS JOIN instance_settings s
           WHERE i.kind = 'instance'
             AND i.accepted_at IS NULL AND i.revoked_at IS NULL AND i.expires_at > now()
             AND u.disabled_at IS NULL
             AND (u.is_admin OR s.invite_new_users = 'everyone')
             AND ($1::uuid IS NULL OR i.created_by = $1)
           ORDER BY i.id DESC"#,
        created_by,
    )
    .fetch_all(executor)
    .await
}

/// Revokes an invitation that is not used or revoked yet. `created_by`: only
/// if this user made it (`None`: anyone's, for admins). Returns its creator,
/// or `None` when there is no such invitation.
pub async fn revoke(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    created_by: Option<Uuid>,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "UPDATE invitations SET revoked_at = now()
         WHERE id = $1 AND kind = 'instance' AND accepted_at IS NULL AND revoked_at IS NULL
           AND expires_at > now() AND ($2::uuid IS NULL OR created_by = $2)
         RETURNING created_by",
        id,
        created_by,
    )
    .fetch_optional(executor)
    .await
}

/// Revokes all open invitations of a user: when the account is disabled, its
/// password or TOTP is reset by an admin (it may be in the wrong hands), or
/// it loses the right to invite. Returns how many.
pub async fn revoke_all_of(
    executor: impl PgExecutor<'_>,
    created_by: Uuid,
) -> Result<u64, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE invitations SET revoked_at = now()
         WHERE created_by = $1 AND accepted_at IS NULL AND revoked_at IS NULL",
        created_by,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected())
}
