//! `access_keys`: what other programs read with, looked up by the SHA-256 of the key.

use sqlx::{PgConnection, PgExecutor, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::access::vehicle::{Read, VehicleAccess};

/// Days before its end that the inbox says so.
pub const WARN_DAYS: i32 = 14;
/// Days a key that is over stays in the list, where it can be renewed.
const KEEP_DAYS: i32 = 90;

/// A live key and whose it is.
#[derive(Debug, Clone)]
pub struct Found {
    pub id: Uuid,
    pub user_id: Uuid,
    pub kind: String,
    pub vehicle_id: Option<Uuid>,
    pub show_due: bool,
}

/// The key for a hash, if it is not over, its person is enabled and need not change the password, and keys are on.
pub async fn find(pool: &PgPool, token_hash: &[u8]) -> Result<Option<Found>, sqlx::Error> {
    sqlx::query_as!(
        Found,
        "SELECT k.id, k.user_id, k.kind, k.vehicle_id, k.show_due
         FROM access_keys k JOIN users u ON u.id = k.user_id CROSS JOIN instance_settings s
         WHERE k.token_hash = $1 AND k.expires_at > now()
           AND u.disabled_at IS NULL AND NOT u.must_change_password AND s.access_keys_enabled",
        token_hash,
    )
    .fetch_optional(pool)
    .await
}

/// Records use, at most once in 5 minutes.
pub async fn touch(pool: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE access_keys SET last_used_at = now()
         WHERE id = $1 AND (last_used_at IS NULL OR last_used_at < now() - interval '5 minutes')",
        id
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// A key as its person sees it.
#[derive(Debug, Clone)]
pub struct Listed {
    pub id: Uuid,
    pub name: String,
    pub kind: String,
    pub vehicle_id: Option<Uuid>,
    /// `None` also when the person does not see the vehicle any more.
    pub vehicle_name: Option<String>,
    pub show_due: bool,
    pub prefix: String,
    pub valid_days: i32,
    pub created_at: OffsetDateTime,
    pub expires_at: OffsetDateTime,
    pub last_used_at: Option<OffsetDateTime>,
    pub expired: bool,
}

/// The user's keys, or the one with this ID, the newest first.
pub async fn list(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    id: Option<Uuid>,
) -> Result<Vec<Listed>, sqlx::Error> {
    sqlx::query_as!(
        Listed,
        r#"SELECT k.id, k.name, k.kind, k.vehicle_id, v.name AS "vehicle_name?", k.show_due, k.prefix, k.valid_days,
                  k.created_at, k.expires_at, k.last_used_at, k.expires_at <= now() AS "expired!"
           FROM access_keys k
           LEFT JOIN vehicle_access a ON a.vehicle_id = k.vehicle_id AND a.user_id = k.user_id
           LEFT JOIN vehicles v ON v.id = a.vehicle_id
           WHERE k.user_id = $1 AND ($2::uuid IS NULL OR k.id = $2)
           ORDER BY k.created_at DESC, k.id DESC"#,
        user_id,
        id,
    )
    .fetch_all(executor)
    .await
}

/// Locks the user's row until the transaction ends, so that two new keys are not counted at once; how many keys
/// they have.
pub async fn count_locked(conn: &mut PgConnection, user_id: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query!(
        "SELECT id FROM users WHERE id = $1 FOR NO KEY UPDATE",
        user_id
    )
    .fetch_optional(&mut *conn)
    .await?;
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM access_keys WHERE user_id = $1"#,
        user_id
    )
    .fetch_one(conn)
    .await
}

/// What a new key is.
#[derive(Debug, Clone, Copy)]
pub struct NewKey<'a> {
    pub name: &'a str,
    pub kind: &'static str,
    pub vehicle_id: Option<Uuid>,
    pub show_due: bool,
    pub prefix: &'a str,
    pub token_hash: &'a [u8],
    pub valid_days: i32,
}

pub async fn create(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    key: NewKey<'_>,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO access_keys (user_id, name, kind, vehicle_id, show_due, prefix, token_hash, valid_days,
                                  expires_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, now() + make_interval(days => $8))
         RETURNING id",
        user_id,
        key.name,
        key.kind,
        key.vehicle_id,
        key.show_due,
        key.prefix,
        key.token_hash,
        key.valid_days,
    )
    .fetch_one(executor)
    .await
}

/// Valid for the same time again from now on, also when it was over, and nothing is left in the inbox about its end.
/// False: no such key of theirs.
pub async fn renew(conn: &mut PgConnection, id: Uuid, user_id: Uuid) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE access_keys SET expires_at = now() + make_interval(days => valid_days), told = 0
         WHERE id = $1 AND user_id = $2",
        id,
        user_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM inbox_entries WHERE key_id = $1 AND user_id = $2",
        id,
        user_id
    )
    .execute(conn)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Ends a key for good; false: no such key of theirs.
pub async fn delete_own(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    user_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "DELETE FROM access_keys WHERE id = $1 AND user_id = $2",
        id,
        user_id
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Ends every key of a user (password changed or reset). Returns how many there were.
pub async fn delete_all_of_user(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<u64, sqlx::Error> {
    let done = sqlx::query!("DELETE FROM access_keys WHERE user_id = $1", user_id)
        .execute(executor)
        .await?;
    Ok(done.rows_affected())
}

/// Tells people in their inbox that a key ends soon, or has ended; each once, the later one in the place of the
/// earlier. Nothing while keys are switched off. Returns how many were told.
pub async fn tell(executor: impl PgExecutor<'_>, now: OffsetDateTime) -> Result<u64, sqlx::Error> {
    let done = sqlx::query!(
        "WITH due AS (
             UPDATE access_keys SET told = CASE WHEN expires_at <= $1 THEN 2 ELSE 1 END
             WHERE (expires_at <= $1 AND told < 2
                    OR expires_at <= $1::timestamptz + make_interval(days => $2) AND told < 1)
               AND (SELECT access_keys_enabled FROM instance_settings)
             RETURNING id, user_id, told),
         before AS (DELETE FROM inbox_entries e USING due WHERE e.key_id = due.id)
         INSERT INTO inbox_entries (user_id, kind, key_id, created_at, updated_at)
         SELECT user_id, CASE told WHEN 2 THEN 'key_expired' ELSE 'key_expiring' END, id, $1, $1 FROM due",
        now,
        WARN_DAYS,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected())
}

/// Removes keys that were over long ago.
pub async fn purge(executor: impl PgExecutor<'_>) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM access_keys WHERE expires_at < now() - make_interval(days => $1)",
        KEEP_DAYS
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// What the widget needs to know of its person.
#[derive(Debug, Clone)]
pub struct Reader {
    /// The day where they are; as long as they have not told their time zone, where the last fuel stop was.
    pub today: time::Date,
    /// Their own, else the instance's.
    pub language: String,
}

pub async fn reader(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Read>,
) -> Result<Reader, sqlx::Error> {
    sqlx::query_as!(
        Reader,
        r#"SELECT CASE WHEN u.time_zone IS NOT NULL THEN local_time_in(now(), u.time_zone)
                  ELSE now() AT TIME ZONE 'UTC' + make_interval(mins => COALESCE((
                      SELECT f.utc_offset_minutes::integer FROM fuel_stops f
                      WHERE f.vehicle_id = $2 AND f.deleted_at IS NULL
                      ORDER BY f.occurred_at DESC, f.id DESC LIMIT 1), 0)) END::date AS "today!",
                  COALESCE(u.language, s.default_language) AS "language!"
           FROM users u CROSS JOIN instance_settings s WHERE u.id = $1"#,
        access.user_id(),
        access.vehicle_id(),
    )
    .fetch_one(executor)
    .await
}
