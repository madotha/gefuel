//! `users`.

use rust_decimal::Decimal;
use sqlx::{PgConnection, PgExecutor, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::version;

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
#[allow(clippy::struct_excessive_bools)] // independent facts of one account, as the API sends them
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
    /// May create invitations: an admin, or anyone while `invite_new_users`
    /// is `everyone`.
    pub can_invite: bool,
    /// The ways of sharing a vehicle this instance allows.
    pub share_from_list: bool,
    pub share_by_link: bool,
    /// The page with links to fuel price services is on.
    pub fuel_price_links: bool,
    /// Costs other than fuel can be logged on this instance ...
    pub costs_enabled: bool,
    /// The page for finding fuel stations is on.
    pub station_finder: bool,
    /// Push messages can be switched on.
    pub push_enabled: bool,
    /// Mail, Telegram or Discord is switched on, or this person has one of them.
    pub reminder_channels: bool,
    /// Vehicles can have a photo.
    pub photos_enabled: bool,
    /// Keys for other programs can be made, and work.
    pub access_keys_enabled: bool,
    /// ... but the user does not want to see costs offered.
    pub costs_hidden: bool,
    /// IANA name; `None`: not told yet (UTC).
    pub time_zone: Option<String>,
    /// How early to remind of plans without their own lead; `None`: the app's default.
    pub lead_days: Option<i32>,
    pub lead_km: Option<Decimal>,
    /// What a push message says: `hint` or `detail`.
    pub notify_detail: String,
    /// The default vehicle, only while the user can see it.
    pub default_vehicle_id: Option<Uuid>,
    /// The user's own default currency; `None`: the instance's.
    pub default_currency: Option<String>,
    /// The instance's default currency.
    pub instance_currency: String,
    /// The newest release whose list of changes the user has closed.
    pub news_seen: Option<String>,
    /// When the user closed the hint to install the app.
    pub install_hint_closed_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
    /// Where the fields of the forms stand, as stored (JSON, see `crate::form_fields`).
    pub form_fields: String,
    /// The tiles chosen for the overview, as stored (JSON, see `crate::board`).
    pub board: String,
    /// The columns chosen for the history, as stored (JSON, see `crate::history_columns`); `None`: the standard.
    pub history_columns: Option<String>,
}

pub async fn profile(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> Result<Option<Profile>, sqlx::Error> {
    sqlx::query_as!(
        Profile,
        r#"SELECT u.id, u.username, u.display_name, u.is_admin, u.must_change_password, u.language,
                  u.color_mode, u.password_changed_at,
                  (u.is_admin AND s.setup_completed_at IS NULL) AS "setup_pending!",
                  (u.is_admin OR s.invite_new_users = 'everyone') AS "can_invite!",
                  s.share_from_list, s.share_by_link, s.fuel_price_links, s.costs_enabled,
                  s.station_finder, s.push_enabled, s.photos_enabled, s.access_keys_enabled,
                  (s.mail_reminders OR s.telegram_reminders OR s.discord_reminders
                   OR EXISTS (SELECT 1 FROM notify_channels c WHERE c.user_id = u.id)) AS "reminder_channels!",
                  u.costs_hidden, u.time_zone, u.lead_days, u.lead_km,
                  u.notify_detail,
                  (SELECT a.vehicle_id FROM vehicle_access a
                   WHERE a.user_id = u.id AND a.vehicle_id = u.default_vehicle_id AND NOT a.archived) AS default_vehicle_id,
                  u.default_currency, s.default_currency AS instance_currency, u.news_seen,
                  u.install_hint_closed_at, u.created_at,
                  u.form_fields::text AS "form_fields!", u.board::text AS "board!",
                  u.history_columns::text AS history_columns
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
                            initial_password_generated_at, news_seen)
         VALUES ($1, $2, $3, true, true, CASE WHEN $4 THEN now() END, $5)
         RETURNING id",
        username,
        display_name,
        hash,
        generated,
        version::running(),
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

/// Sets the display name (already checked).
pub async fn set_display_name(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    display_name: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE users SET display_name = $2 WHERE id = $1",
        id,
        display_name,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Sets the default vehicle (already checked: one the user can see). Follow it
/// with `db::vehicles::settle_default_vehicle`, which also fills in `None` when the
/// user sees exactly one vehicle.
pub async fn set_default_vehicle(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    vehicle_id: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE users SET default_vehicle_id = $2 WHERE id = $1",
        id,
        vehicle_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Sets the user's default currency (already checked); `None`: the instance's.
pub async fn set_default_currency(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    currency: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE users SET default_currency = $2 WHERE id = $1",
        id,
        currency,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Sets the user's theme (already checked: `system`, `light` or `dark`).
pub async fn set_color_mode(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    color_mode: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE users SET color_mode = $2 WHERE id = $1",
        id,
        color_mode,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// The user closed the list of changes of `release` (already checked). An older one than
/// the stored one changes nothing: another device was further.
pub async fn set_news_seen(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    release: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE users SET news_seen = $2
         WHERE id = $1 AND (news_seen IS NULL
             OR string_to_array(news_seen, '.')::int[] < string_to_array($2, '.')::int[])",
        id,
        release,
    )
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn set_costs_hidden(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    hidden: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE users SET costs_hidden = $2 WHERE id = $1",
        id,
        hidden
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Whether the database knows a time zone.
pub async fn is_time_zone(executor: impl PgExecutor<'_>, name: &str) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM pg_timezone_names WHERE name = $1) AS "known!""#,
        name,
    )
    .fetch_one(executor)
    .await
}

pub async fn set_time_zone(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    name: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!("UPDATE users SET time_zone = $2 WHERE id = $1", id, name)
        .execute(executor)
        .await?;
    Ok(())
}

pub async fn set_lead_days(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    days: Option<i32>,
) -> Result<(), sqlx::Error> {
    sqlx::query!("UPDATE users SET lead_days = $2 WHERE id = $1", id, days)
        .execute(executor)
        .await?;
    Ok(())
}

pub async fn set_lead_km(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    km: Option<Decimal>,
) -> Result<(), sqlx::Error> {
    sqlx::query!("UPDATE users SET lead_km = $2 WHERE id = $1", id, km)
        .execute(executor)
        .await?;
    Ok(())
}

/// `hint` or `detail` (the database checks it).
pub async fn set_notify_detail(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    detail: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE users SET notify_detail = $2 WHERE id = $1",
        id,
        detail
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// The user wants no hint to install the app any more. The first time counts.
pub async fn close_install_hint(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE users SET install_hint_closed_at = now()
         WHERE id = $1 AND install_hint_closed_at IS NULL",
        id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Where the fields of the forms stand, for a change: locked until the transaction ends, so two
/// devices at once lose nothing.
pub async fn lock_form_fields(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT form_fields::text AS "form_fields!" FROM users WHERE id = $1 FOR UPDATE"#,
        id,
    )
    .fetch_optional(executor)
    .await
}

pub async fn set_form_fields(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    fields: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE users SET form_fields = $2::text::jsonb WHERE id = $1",
        id,
        fields,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// The tiles of the overview, always as a whole: of two devices at once the later one counts.
pub async fn set_board(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    board: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE users SET board = $2::text::jsonb WHERE id = $1",
        id,
        board,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// The columns of the history, always as a whole; `None`: the standard.
pub async fn set_history_columns(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    columns: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE users SET history_columns = $2::text::jsonb WHERE id = $1",
        id,
        columns,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Creates an account for someone who accepted an invitation (or signed up
/// through the identity provider): no admin, no forced password change.
/// `password_hash` `None`: single sign-on only. `None` when the username is
/// taken.
pub async fn create(
    executor: impl PgExecutor<'_>,
    username: &str,
    display_name: &str,
    password_hash: Option<&str>,
) -> Result<Option<Uuid>, sqlx::Error> {
    let created = sqlx::query_scalar!(
        "INSERT INTO users (username, display_name, password_hash, password_changed_at, news_seen)
         VALUES ($1, $2, $3, CASE WHEN $3::text IS NOT NULL THEN now() END, $4)
         ON CONFLICT (username) DO NOTHING
         RETURNING id",
        username,
        display_name,
        password_hash,
        version::running(),
    )
    .fetch_optional(executor)
    .await?;
    Ok(created)
}

/// A user as the admin list shows them.
#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)] // independent facts of one account, as the API sends them
pub struct AdminListed {
    pub id: Uuid,
    pub username: String,
    pub display_name: String,
    pub is_admin: bool,
    pub disabled_at: Option<OffsetDateTime>,
    pub must_change_password: bool,
    pub has_password: bool,
    pub totp_enabled: bool,
    /// Linked identities of the identity provider.
    pub single_sign_on: i64,
    pub last_active_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
}

/// Users in username order, after `after` (a username; the cursor).
pub async fn list_for_admin(
    executor: impl PgExecutor<'_>,
    after: Option<&str>,
    limit: i64,
) -> Result<Vec<AdminListed>, sqlx::Error> {
    sqlx::query_as!(
        AdminListed,
        r#"SELECT u.id, u.username, u.display_name, u.is_admin, u.disabled_at,
                  u.must_change_password, u.password_hash IS NOT NULL AS "has_password!",
                  EXISTS (SELECT 1 FROM totp_credentials t
                          WHERE t.user_id = u.id AND t.confirmed_at IS NOT NULL) AS "totp_enabled!",
                  (SELECT count(*) FROM auth_identities i WHERE i.user_id = u.id) AS "single_sign_on!",
                  u.last_active_at, u.created_at
           FROM users u
           WHERE $1::text IS NULL OR u.username > $1
           ORDER BY u.username
           LIMIT $2"#,
        after,
        limit,
    )
    .fetch_all(executor)
    .await
}

/// What the admin actions on a user need to know, with the row locked.
#[derive(Debug, Clone)]
pub struct Target {
    pub id: Uuid,
    pub username: String,
    pub is_admin: bool,
    pub disabled: bool,
    pub has_password: bool,
}

pub async fn target_for_update(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> Result<Option<Target>, sqlx::Error> {
    sqlx::query_as!(
        Target,
        r#"SELECT id, username, is_admin, disabled_at IS NOT NULL AS "disabled!",
                  password_hash IS NOT NULL AS "has_password!"
           FROM users WHERE id = $1 FOR UPDATE"#,
        id,
    )
    .fetch_optional(executor)
    .await
}

/// Whether this user is still an enabled admin, with the row shared until
/// the transaction ends (an admin change checks the acting admin again under
/// the lock).
pub async fn is_enabled_admin_for_share(
    executor: impl PgExecutor<'_>,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    let found = sqlx::query_scalar!(
        r#"SELECT (is_admin AND disabled_at IS NULL) AS "ok!" FROM users WHERE id = $1 FOR SHARE"#,
        id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(found.unwrap_or(false))
}

/// Locks these users until the transaction ends, always in the order of their
/// IDs, and returns the enabled ones.
pub async fn lock_enabled(conn: &mut PgConnection, ids: &[Uuid]) -> Result<Vec<Uuid>, sqlx::Error> {
    let locked = sqlx::query!(
        r#"SELECT id, disabled_at IS NULL AS "enabled!" FROM users
           WHERE id = ANY($1) ORDER BY id FOR NO KEY UPDATE"#,
        ids,
    )
    .fetch_all(conn)
    .await?;
    Ok(locked
        .into_iter()
        .filter(|user| user.enabled)
        .map(|user| user.id)
        .collect())
}

/// Disables or enables an account.
pub async fn set_disabled(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    disabled: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE users SET disabled_at = CASE WHEN $2 THEN now() END WHERE id = $1",
        id,
        disabled,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Makes a user an instance admin, or not.
pub async fn set_admin(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    is_admin: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query!("UPDATE users SET is_admin = $2 WHERE id = $1", id, is_admin)
        .execute(executor)
        .await?;
    Ok(())
}

/// Enabled instance admins.
pub async fn enabled_admins(executor: impl PgExecutor<'_>) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM users WHERE is_admin AND disabled_at IS NULL"#
    )
    .fetch_one(executor)
    .await
}
