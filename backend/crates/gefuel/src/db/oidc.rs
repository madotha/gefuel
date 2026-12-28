//! `auth_identities` (single sign-on links) and `login_flows` (logins on their
//! way through the identity provider).

use sqlx::{PgExecutor, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

/// A login flow lives this long (kept in step with the cookie's `Max-Age`).
pub const FLOW_LIFETIME_MINUTES: i32 = 10;

/// What a new flow stores.
pub struct NewFlow<'a> {
    pub state_hash: &'a [u8],
    pub browser_hash: &'a [u8],
    pub nonce: &'a str,
    pub pkce_verifier: &'a str,
    pub return_to: &'a str,
    /// `login`, `link` or `reauth`.
    pub purpose: &'a str,
    /// The signed-in user (link, reauth).
    pub user_id: Option<Uuid>,
    /// Sign-up with an invitation: the invitation, and the username and
    /// display name chosen on the invitation page.
    pub signup: Option<Signup<'a>>,
}

/// What a sign-up flow keeps until the callback.
pub struct Signup<'a> {
    pub invitation_id: Uuid,
    pub username: &'a str,
    /// `None`: the person left it empty.
    pub display_name: Option<&'a str>,
}

/// Stores a new flow; removes flows whose 10 minutes are over on the way.
pub async fn create_flow(pool: &PgPool, flow: &NewFlow<'_>) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query!("DELETE FROM login_flows WHERE expires_at <= now()")
        .execute(&mut *tx)
        .await?;
    sqlx::query!(
        "INSERT INTO login_flows (state_hash, browser_hash, nonce, pkce_verifier, return_to,
                                  purpose, user_id, expires_at, invitation_id, signup_username,
                                  signup_display_name)
         VALUES ($1, $2, $3, $4, $5, $6, $7, now() + make_interval(mins => $8), $9, $10, $11)",
        flow.state_hash,
        flow.browser_hash,
        flow.nonce,
        flow.pkce_verifier,
        flow.return_to,
        flow.purpose,
        flow.user_id,
        FLOW_LIFETIME_MINUTES,
        flow.signup.as_ref().map(|signup| signup.invitation_id),
        flow.signup.as_ref().map(|signup| signup.username),
        flow.signup.as_ref().and_then(|signup| signup.display_name),
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

/// A flow taken at the callback.
#[derive(Debug, Clone)]
pub struct Flow {
    pub nonce: String,
    pub pkce_verifier: String,
    pub return_to: String,
    pub purpose: String,
    pub user_id: Option<Uuid>,
    pub invitation_id: Option<Uuid>,
    pub signup_username: Option<String>,
    pub signup_display_name: Option<String>,
}

/// Takes (deletes and returns) the live flow with this state that the same
/// browser started. A flow can be taken once: a replayed callback finds
/// nothing.
pub async fn take_flow(
    executor: impl PgExecutor<'_>,
    state_hash: &[u8],
    browser_hash: &[u8],
) -> Result<Option<Flow>, sqlx::Error> {
    sqlx::query_as!(
        Flow,
        "DELETE FROM login_flows
         WHERE state_hash = $1 AND browser_hash = $2 AND expires_at > now()
         RETURNING nonce, pkce_verifier, return_to, purpose, user_id, invitation_id,
                   signup_username, signup_display_name",
        state_hash,
        browser_hash,
    )
    .fetch_optional(executor)
    .await
}

/// The user an identity is linked to, and whether that user may sign in.
#[derive(Debug, Clone)]
pub struct Linked {
    pub identity_id: Uuid,
    pub user_id: Uuid,
    pub disabled: bool,
}

pub async fn find_identity(
    executor: impl PgExecutor<'_>,
    issuer: &str,
    subject: &str,
) -> Result<Option<Linked>, sqlx::Error> {
    sqlx::query_as!(
        Linked,
        r#"SELECT i.id AS identity_id, i.user_id, u.disabled_at IS NOT NULL AS "disabled!"
           FROM auth_identities i JOIN users u ON u.id = i.user_id
           WHERE i.issuer = $1 AND i.subject = $2"#,
        issuer,
        subject,
    )
    .fetch_optional(executor)
    .await
}

/// Records a sign-in with the identity, and the label from its ID token.
pub async fn touch_identity(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    label: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE auth_identities SET last_login_at = now(),
                display_label = coalesce($2, display_label)
         WHERE id = $1",
        id,
        label,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Updates the display label from a new ID token (if it has one).
pub async fn touch_label(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    label: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE auth_identities SET display_label = coalesce($2, display_label) WHERE id = $1",
        id,
        label,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Links an identity to a user. `None` when it is linked already (to anyone;
/// the caller has looked first, so this is a concurrent link).
pub async fn link(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    issuer: &str,
    subject: &str,
    label: Option<&str>,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO auth_identities (user_id, issuer, subject, display_label)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (issuer, subject) DO NOTHING
         RETURNING id",
        user_id,
        issuer,
        subject,
        label,
    )
    .fetch_optional(executor)
    .await
}

/// One of the user's linked identities.
#[derive(Debug, Clone)]
pub struct Listed {
    pub id: Uuid,
    pub issuer: String,
    pub display_label: Option<String>,
    pub created_at: OffsetDateTime,
    pub last_login_at: Option<OffsetDateTime>,
}

pub async fn list_of_user(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<Vec<Listed>, sqlx::Error> {
    sqlx::query_as!(
        Listed,
        "SELECT id, issuer, display_label, created_at, last_login_at FROM auth_identities
         WHERE user_id = $1 ORDER BY created_at, id",
        user_id,
    )
    .fetch_all(executor)
    .await
}

/// Locks the user's row and counts their identities (under that lock, two
/// unlinks at once cannot both remove "the other one").
pub async fn count_of_user_for_update(
    executor: &mut sqlx::PgConnection,
    user_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query!("SELECT id FROM users WHERE id = $1 FOR UPDATE", user_id)
        .fetch_optional(&mut *executor)
        .await?;
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM auth_identities WHERE user_id = $1"#,
        user_id
    )
    .fetch_one(&mut *executor)
    .await
}

/// Removes one of the user's identities; false when there is no such one of theirs.
pub async fn unlink(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    user_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "DELETE FROM auth_identities WHERE id = $1 AND user_id = $2",
        id,
        user_id
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Removes every identity of a user and ends their open flows, when the password is reset (whoever
/// knew the old one may have linked their own). Where password login is limited to admins the
/// identities of everyone else stay: the new password would let nobody in. Returns how many went.
pub async fn unlink_all_of(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<u64, sqlx::Error> {
    let done = sqlx::query!(
        "WITH flows AS (DELETE FROM login_flows WHERE user_id = $1)
         DELETE FROM auth_identities i USING users u
         WHERE i.user_id = $1 AND u.id = i.user_id
           AND (u.is_admin OR (SELECT password_login FROM instance_settings) = 'all')",
        user_id
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected())
}

/// Enabled users who are no instance admin and have no linked identity: with
/// password login limited to admins (break-glass) they could not sign in any
/// more.
pub async fn users_without_identity(executor: impl PgExecutor<'_>) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM users u
           WHERE u.disabled_at IS NULL AND NOT u.is_admin
             AND NOT EXISTS (SELECT 1 FROM auth_identities i WHERE i.user_id = u.id)"#
    )
    .fetch_one(executor)
    .await
}

/// Records a sign-in with every identity of a new user (they have the one
/// just linked).
pub async fn touch_identity_of(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE auth_identities SET last_login_at = now() WHERE user_id = $1",
        user_id
    )
    .execute(executor)
    .await?;
    Ok(())
}
