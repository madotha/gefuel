//! `push_devices` and `push_outbox`: who gets push messages where, and what still has to be sent.

use rust_decimal::Decimal;
use sqlx::{PgConnection, PgExecutor};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// Devices of one person.
pub const DEVICES_MAX: i64 = 20;

/// A device as its owner sees it.
#[derive(Debug, Clone)]
pub struct Device {
    pub id: Uuid,
    pub user_agent: Option<String>,
    /// Confirmed by the session that asks.
    pub current: bool,
    pub created_at: OffsetDateTime,
    pub last_sent_at: Option<OffsetDateTime>,
    pub paused_at: Option<OffsetDateTime>,
}

pub async fn list(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    session_id: Option<Uuid>,
) -> Result<Vec<Device>, sqlx::Error> {
    sqlx::query_as!(
        Device,
        r#"SELECT id, user_agent, COALESCE(session_id = $2, false) AS "current!", created_at, last_sent_at,
                  paused_at
           FROM push_devices WHERE user_id = $1 ORDER BY created_at DESC, id DESC"#,
        user_id,
        session_id,
    )
    .fetch_all(executor)
    .await
}

/// A subscription to store.
pub struct NewDevice<'a> {
    pub user_id: Uuid,
    pub session_id: Option<Uuid>,
    pub endpoint_hash: &'a [u8],
    pub sealed: &'a [u8],
    pub user_agent: Option<&'a str>,
    pub language: &'a str,
}

/// Stores the browser's subscription, or renews it: then it is not paused any more. A browser that belonged
/// to someone else changes hands, and nothing of theirs is sent to it. `None`: the user has too many.
/// Otherwise the ID, and whether it is new.
pub async fn store(
    conn: &mut PgConnection,
    device: &NewDevice<'_>,
) -> Result<Option<(Uuid, bool)>, sqlx::Error> {
    // One after the other for a person: the limit holds.
    sqlx::query!(
        "SELECT id FROM users WHERE id = $1 FOR NO KEY UPDATE",
        device.user_id
    )
    .fetch_optional(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM push_devices WHERE endpoint_hash = $1 AND user_id <> $2",
        device.endpoint_hash,
        device.user_id,
    )
    .execute(&mut *conn)
    .await?;
    let others = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM push_devices WHERE user_id = $1 AND endpoint_hash <> $2"#,
        device.user_id,
        device.endpoint_hash,
    )
    .fetch_one(&mut *conn)
    .await?;
    if others >= DEVICES_MAX {
        return Ok(None);
    }
    let row = sqlx::query!(
        r#"INSERT INTO push_devices AS d (user_id, session_id, endpoint_hash, sealed, user_agent, language)
           VALUES ($1, $2, $3, $4, $5, $6)
           ON CONFLICT (endpoint_hash) DO UPDATE
               SET session_id = EXCLUDED.session_id, sealed = EXCLUDED.sealed,
                   user_agent = EXCLUDED.user_agent, language = EXCLUDED.language,
                   attempts = 0, refusals = 0, next_attempt_at = NULL, paused_at = NULL
               WHERE d.user_id = EXCLUDED.user_id
           RETURNING id, (xmax = 0) AS "new!""#,
        device.user_id,
        device.session_id,
        device.endpoint_hash,
        device.sealed,
        device.user_agent,
        device.language,
    )
    .fetch_one(conn)
    .await?;
    Ok(Some((row.id, row.new)))
}

/// Removes one of the user's own devices; false when there is no such one.
pub async fn remove(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    user_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "DELETE FROM push_devices WHERE id = $1 AND user_id = $2",
        id,
        user_id
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// The session of a browser is replaced by another one of the same person.
pub async fn follow_session(
    executor: impl PgExecutor<'_>,
    old: Uuid,
    new: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE push_devices SET session_id = $2 WHERE session_id = $1",
        old,
        new
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// What is needed to send to a device.
#[derive(Debug, Clone)]
pub struct Target {
    pub id: Uuid,
    pub user_id: Uuid,
    pub endpoint_hash: Vec<u8>,
    pub sealed: Vec<u8>,
    pub language: String,
    pub user_agent: Option<String>,
    /// `hint` or `detail`.
    pub notify_detail: String,
    pub attempts: i32,
}

/// One of the user's own devices, for a test message.
pub async fn target(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    user_id: Uuid,
) -> Result<Option<Target>, sqlx::Error> {
    sqlx::query_as!(
        Target,
        "SELECT d.id, d.user_id, d.endpoint_hash, d.sealed, d.language, d.user_agent, u.notify_detail,
                d.attempts
         FROM push_devices d JOIN users u ON u.id = d.user_id WHERE d.id = $1 AND d.user_id = $2",
        id,
        user_id,
    )
    .fetch_optional(executor)
    .await
}

/// All devices of a user that are not paused.
pub async fn targets(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<Vec<Target>, sqlx::Error> {
    sqlx::query_as!(
        Target,
        "SELECT d.id, d.user_id, d.endpoint_hash, d.sealed, d.language, d.user_agent, u.notify_detail,
                d.attempts
         FROM push_devices d JOIN users u ON u.id = d.user_id
         WHERE d.user_id = $1 AND d.paused_at IS NULL AND u.disabled_at IS NULL",
        user_id,
    )
    .fetch_all(executor)
    .await
}

/// Drops what nobody wants to hear of any more.
pub async fn drop_older(
    executor: impl PgExecutor<'_>,
    than: OffsetDateTime,
) -> Result<u64, sqlx::Error> {
    let done = sqlx::query!("DELETE FROM push_outbox WHERE created_at < $1", than)
        .execute(executor)
        .await?;
    Ok(done.rows_affected())
}

/// Takes up to `most` devices something waits for, and puts their next attempt to `again`: before anything is
/// sent, so a crash or another instance does not send it twice at once. Only during the person's day
/// (`hours`), and only what was queued before `settled`: a run of the reminders that is still at it adds
/// more to the same message. What an archived vehicle has to say stays where it is.
pub async fn claim(
    executor: impl PgExecutor<'_>,
    now: OffsetDateTime,
    settled: OffsetDateTime,
    again: OffsetDateTime,
    hours: &std::ops::Range<i32>,
    most: i64,
) -> Result<Vec<Target>, sqlx::Error> {
    sqlx::query_as!(
        Target,
        "WITH chosen AS (
             SELECT d.id FROM push_devices d JOIN users u ON u.id = d.user_id
             WHERE d.paused_at IS NULL AND (d.next_attempt_at IS NULL OR d.next_attempt_at <= $1)
               AND u.disabled_at IS NULL AND NOT u.costs_hidden
               AND extract(hour FROM local_time_in($1, u.time_zone)) >= $4::integer
               AND extract(hour FROM local_time_in($1, u.time_zone)) < $5::integer
               AND EXISTS (SELECT 1 FROM push_outbox o JOIN inbox_entries e ON e.id = o.entry_id
                            LEFT JOIN vehicles v ON v.id = e.vehicle_id
                           WHERE o.device_id = d.id AND v.archived_on IS NULL)
               AND NOT EXISTS (SELECT 1 FROM push_outbox o WHERE o.device_id = d.id AND o.created_at > $2)
             ORDER BY d.next_attempt_at NULLS FIRST, d.id
             LIMIT $6 FOR UPDATE OF d SKIP LOCKED)
         UPDATE push_devices d SET next_attempt_at = $3
         FROM chosen c, users u WHERE d.id = c.id AND u.id = d.user_id
         RETURNING d.id, d.user_id, d.endpoint_hash, d.sealed, d.language, d.user_agent, u.notify_detail,
                   d.attempts",
        now,
        settled,
        again,
        hours.start,
        hours.end,
        most,
    )
    .fetch_all(executor)
    .await
}

/// Something due that a device has to be told.
#[derive(Debug, Clone)]
pub struct Due {
    pub entry_id: Uuid,
    pub version: i32,
    /// `due` or `notice`.
    pub subject: String,
    pub stage: i16,
    pub due_date: Option<Date>,
    pub due_km: Option<Decimal>,
    pub vehicle_id: Uuid,
    pub vehicle: String,
    pub category: String,
    pub title: Option<String>,
}

/// A row of the outbox. An entry that says something new has a later `created_at`.
#[derive(Debug, Clone)]
pub struct Queued {
    pub entry_id: Uuid,
    pub created_at: OffsetDateTime,
}

/// What waits for the device, without that of archived vehicles: taken back in time, it is still sent.
pub async fn queued(
    executor: impl PgExecutor<'_>,
    device_id: Uuid,
) -> Result<Vec<Queued>, sqlx::Error> {
    sqlx::query_as!(
        Queued,
        "SELECT o.entry_id, o.created_at
         FROM push_outbox o JOIN inbox_entries e ON e.id = o.entry_id
         LEFT JOIN vehicles v ON v.id = e.vehicle_id
         WHERE o.device_id = $1 AND v.archived_on IS NULL",
        device_id,
    )
    .fetch_all(executor)
    .await
}

/// What of these entries still says something: its person may read it now, has not read it yet, still
/// wants reminders of the vehicle, and it is not done.
pub async fn waiting(
    executor: impl PgExecutor<'_>,
    entry_ids: &[Uuid],
) -> Result<Vec<Due>, sqlx::Error> {
    sqlx::query_as!(
        Due,
        r#"SELECT e.id AS "entry_id!", e.version AS "version!", e.subject AS "subject!",
                  e.stage AS "stage!", e.due_date, e.due_km, v.id AS vehicle_id, v.name AS vehicle,
                  p.category, p.title
           FROM inbox_readable e
           JOIN plans p ON p.id = e.plan_id
           JOIN vehicles v ON v.id = e.vehicle_id
           JOIN vehicle_reminders r ON r.vehicle_id = v.id AND r.user_id = e.user_id AND r.enabled
           WHERE e.id = ANY($1) AND e.kind = 'plan_due' AND e.read_at IS NULL AND e.resolved_at IS NULL
           ORDER BY e.due_date NULLS LAST, e.id"#,
        entry_ids,
    )
    .fetch_all(executor)
    .await
}

/// The device was told (`sent`), or there was nothing left to tell. Only `done` goes: what was queued
/// meanwhile stays.
pub async fn settle(
    conn: &mut PgConnection,
    device_id: Uuid,
    done: &[Queued],
    sent: Option<OffsetDateTime>,
) -> Result<(), sqlx::Error> {
    let entries: Vec<Uuid> = done.iter().map(|one| one.entry_id).collect();
    let times: Vec<OffsetDateTime> = done.iter().map(|one| one.created_at).collect();
    sqlx::query!(
        "DELETE FROM push_outbox o USING unnest($2::uuid[], $3::timestamptz[]) AS d(entry_id, created_at)
         WHERE o.device_id = $1 AND o.entry_id = d.entry_id AND o.created_at = d.created_at",
        device_id,
        &entries,
        &times,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "UPDATE push_devices
         SET next_attempt_at = NULL, last_sent_at = COALESCE($2, last_sent_at),
             attempts = CASE WHEN $2::timestamptz IS NULL THEN attempts ELSE 0 END,
             refusals = CASE WHEN $2::timestamptz IS NULL THEN refusals ELSE 0 END
         WHERE id = $1",
        device_id,
        sent,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// An attempt failed. After `most` refusals the device is paused and what waits for it dropped. Returns
/// whether that was now.
pub async fn failed(
    conn: &mut PgConnection,
    device_id: Uuid,
    refused: bool,
    most: i32,
    next: OffsetDateTime,
    now: OffsetDateTime,
) -> Result<bool, sqlx::Error> {
    let paused = sqlx::query_scalar!(
        r#"UPDATE push_devices
           SET attempts = attempts + 1, refusals = refusals + $2::integer, next_attempt_at = $4,
               paused_at = CASE WHEN refusals + $2::integer >= $3 THEN $5::timestamptz END
           WHERE id = $1 AND paused_at IS NULL
           RETURNING paused_at IS NOT NULL AS "paused!""#,
        device_id,
        i32::from(refused),
        most,
        next,
        now,
    )
    .fetch_optional(&mut *conn)
    .await?
    .unwrap_or(false);
    if paused {
        sqlx::query!("DELETE FROM push_outbox WHERE device_id = $1", device_id)
            .execute(conn)
            .await?;
    }
    Ok(paused)
}
