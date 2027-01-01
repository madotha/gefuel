//! `inbox_entries` and `reminders_sent`: what the app said to a person.
//!
//! An entry holds IDs, not texts. It is read only through the view `inbox_shown`, which asks for the
//! rights of that moment: what its person may not see any more is neither listed nor counted. The functions
//! that write take bare IDs: the hourly job and the changes of sharing decide who is told what, and hold
//! the vehicle's lock.

use rust_decimal::Decimal;
use sqlx::{PgConnection, PgExecutor};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// Entries the inbox shows and one person keeps.
pub const ENTRIES_MAX: i64 = 200;

/// A plan that reached a stage for a person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reminder {
    pub user_id: Uuid,
    pub plan_id: Uuid,
    /// `due` or `notice`.
    pub subject: &'static str,
    pub due_date: Option<Date>,
    pub due_km: Option<Decimal>,
    /// 1 early, 2 due, 3 overdue.
    pub stage: i16,
}

/// Marks what was told and writes the inbox, in one statement: whoever was told this stage or a later one
/// of the same occurrence gets nothing. For each device of theirs with push messages, and each other channel
/// of theirs that is confirmed and switched on, the entry waits in an outbox ([`crate::push`],
/// [`crate::channels`]). Returns how many were told something.
pub async fn tell(
    executor: impl PgExecutor<'_>,
    vehicle_id: Uuid,
    reminders: &[Reminder],
    now: OffsetDateTime,
) -> Result<u64, sqlx::Error> {
    let users: Vec<Uuid> = reminders.iter().map(|one| one.user_id).collect();
    let plans: Vec<Uuid> = reminders.iter().map(|one| one.plan_id).collect();
    let subjects: Vec<String> = reminders.iter().map(|one| one.subject.to_owned()).collect();
    let dates: Vec<Option<Date>> = reminders.iter().map(|one| one.due_date).collect();
    let kms: Vec<Option<Decimal>> = reminders.iter().map(|one| one.due_km).collect();
    let stages: Vec<i16> = reminders.iter().map(|one| one.stage).collect();
    let told = sqlx::query_scalar!(
        r#"WITH marked AS (
             INSERT INTO reminders_sent AS r (user_id, plan_id, subject, due_date, due_km, stage, sent_at)
             SELECT f.user_id, f.plan_id, f.subject, f.due_date, f.due_km, f.stage, $8
             FROM unnest($1::uuid[], $2::uuid[], $3::text[], $4::date[], $5::numeric[], $6::smallint[])
                  AS f(user_id, plan_id, subject, due_date, due_km, stage)
             ON CONFLICT ON CONSTRAINT reminders_sent_key DO UPDATE
                 SET stage = EXCLUDED.stage, sent_at = EXCLUDED.sent_at
                 WHERE r.stage < EXCLUDED.stage
             RETURNING r.user_id, r.plan_id, r.subject, r.due_date, r.due_km, r.stage),
         told AS (INSERT INTO inbox_entries AS e (user_id, kind, vehicle_id, plan_id, subject, due_date, due_km,
                                         stage, created_at, updated_at)
         SELECT m.user_id, 'plan_due', $7, m.plan_id, m.subject, m.due_date, m.due_km, m.stage, $8, $8
         FROM marked m
         ON CONFLICT (user_id, plan_id, subject, due_date, due_km) WHERE plan_id IS NOT NULL DO UPDATE
             SET stage = EXCLUDED.stage, updated_at = EXCLUDED.updated_at, read_at = NULL,
                 resolved_at = NULL, version = e.version + 1
         RETURNING e.id, e.user_id),
         queued AS (
             INSERT INTO push_outbox (device_id, entry_id, created_at)
             SELECT d.id, t.id, $8 FROM told t JOIN push_devices d ON d.user_id = t.user_id
             WHERE d.paused_at IS NULL AND (SELECT push_enabled FROM instance_settings)
             -- One that is just being removed is left out, instead of failing the whole run.
             FOR KEY SHARE OF d
             ON CONFLICT (device_id, entry_id) DO UPDATE SET created_at = EXCLUDED.created_at),
         elsewhere AS (
             INSERT INTO channel_outbox (channel_id, entry_id, created_at)
             SELECT c.id, t.id, $8
             FROM told t JOIN notify_channels c ON c.user_id = t.user_id CROSS JOIN instance_settings s
             WHERE c.confirmed_at IS NOT NULL AND c.paused_at IS NULL
               AND CASE c.kind WHEN 'mail' THEN s.mail_reminders WHEN 'telegram' THEN s.telegram_reminders
                               WHEN 'discord' THEN s.discord_reminders ELSE false END
             FOR KEY SHARE OF c
             ON CONFLICT (channel_id, entry_id) DO UPDATE SET created_at = EXCLUDED.created_at)
         SELECT count(*) AS "count!" FROM told"#,
        &users,
        &plans,
        &subjects,
        &dates as &[Option<Date>],
        &kms as &[Option<Decimal>],
        &stages,
        vehicle_id,
        now,
    )
    .fetch_one(executor)
    .await?;
    Ok(u64::try_from(told).unwrap_or_default())
}

/// The app wrote a payment: tells these people.
pub async fn tell_logged(
    executor: impl PgExecutor<'_>,
    user_ids: &[Uuid],
    vehicle_id: Uuid,
    plan_id: Uuid,
    cost_id: Uuid,
    due_date: Date,
    now: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO inbox_entries (user_id, kind, vehicle_id, plan_id, cost_id, subject, due_date,
                                    created_at, updated_at)
         SELECT u.id, 'cost_logged', $2, $3, $4, 'payment', $5, $6, $6
         FROM unnest($1::uuid[]) AS u(id)
         ON CONFLICT (user_id, plan_id, subject, due_date, due_km) WHERE plan_id IS NOT NULL DO NOTHING",
        user_ids,
        vehicle_id,
        plan_id,
        cost_id,
        due_date,
        now,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// This occurrence is done: its entries are resolved and read, for everyone. Undone (`done` false) they
/// are open again, but not unread.
pub async fn resolve(
    executor: impl PgExecutor<'_>,
    plan_id: Uuid,
    due_date: Option<Date>,
    due_km: Option<Decimal>,
    done: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE inbox_entries
         SET resolved_at = CASE WHEN $4 THEN now() END, read_at = COALESCE(read_at, now())
         WHERE plan_id = $1 AND kind = 'plan_due' AND subject = 'due'
           AND due_date IS NOT DISTINCT FROM $2 AND due_km IS NOT DISTINCT FROM $3",
        plan_id,
        due_date,
        due_km,
        done,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// The term of a contract is over: nothing is open about its notice deadline any more.
pub async fn resolve_notice(
    executor: impl PgExecutor<'_>,
    plan_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE inbox_entries SET resolved_at = now(), read_at = COALESCE(read_at, now())
         WHERE plan_id = $1 AND kind = 'plan_due' AND subject = 'notice' AND resolved_at IS NULL",
        plan_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// A channel has ended by itself: push messages to a device (its user agent), or `channel` (`mail`,
/// `telegram`, `discord`).
pub async fn tell_stopped(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    device: Option<&str>,
    channel: Option<&str>,
    now: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO inbox_entries (user_id, kind, device_name, channel, created_at, updated_at)
         VALUES ($1, 'channel_stopped', $2, $3, $4, $4)",
        user_id,
        device,
        channel,
        now,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Reminders go to a new channel of this person from now on.
pub async fn tell_added(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    channel: &str,
    now: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO inbox_entries (user_id, kind, channel, created_at, updated_at)
         VALUES ($1, 'channel_added', $2, $3, $3)",
        user_id,
        channel,
        now,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Someone moved the plan: open entries about a day or reading that does not count any more go, and so
/// does the mark that they were told, or nobody would hear of it when the plan is moved back.
pub async fn forget_moved(
    conn: &mut PgConnection,
    plan_id: Uuid,
    subject: &str,
    due_date: Option<Date>,
    due_km: Option<Decimal>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM inbox_entries
         WHERE plan_id = $1 AND kind = 'plan_due' AND subject = $2 AND resolved_at IS NULL
           AND (due_date IS DISTINCT FROM $3 OR due_km IS DISTINCT FROM $4)",
        plan_id,
        subject,
        due_date,
        due_km,
    )
    .execute(&mut *conn)
    .await?;
    // What was done stays told.
    sqlx::query!(
        "DELETE FROM reminders_sent r
         WHERE r.plan_id = $1 AND r.subject = $2
           AND (r.due_date IS DISTINCT FROM $3 OR r.due_km IS DISTINCT FROM $4)
           AND NOT EXISTS (
               SELECT 1 FROM inbox_entries e
               WHERE e.plan_id = r.plan_id AND e.user_id = r.user_id AND e.subject = r.subject
                 AND e.due_date IS NOT DISTINCT FROM r.due_date AND e.due_km IS NOT DISTINCT FROM r.due_km)",
        plan_id,
        subject,
        due_date,
        due_km,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The plan was deleted: nobody has something unread about it, also when it comes back.
pub async fn read_plan(executor: impl PgExecutor<'_>, plan_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE inbox_entries SET read_at = now()
         WHERE plan_id = $1 AND kind = 'plan_due' AND read_at IS NULL",
        plan_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Removes everything people have of plans they may not know of (any more): of one plan, or of all of the
/// vehicle.
pub async fn forget_hidden_plans(
    conn: &mut PgConnection,
    vehicle_id: Uuid,
    plan_id: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM inbox_entries e USING plans p
         WHERE p.id = e.plan_id AND p.vehicle_id = $1 AND ($2::uuid IS NULL OR p.id = $2)
           AND NOT EXISTS (SELECT 1 FROM plan_access a WHERE a.plan_id = p.id AND a.user_id = e.user_id)",
        vehicle_id,
        plan_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM reminders_sent r USING plans p
         WHERE p.id = r.plan_id AND p.vehicle_id = $1 AND ($2::uuid IS NULL OR p.id = $2)
           AND NOT EXISTS (SELECT 1 FROM plan_access a WHERE a.plan_id = p.id AND a.user_id = r.user_id)",
        vehicle_id,
        plan_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM plan_snoozes s USING plans p
         WHERE p.id = s.plan_id AND p.vehicle_id = $1 AND ($2::uuid IS NULL OR p.id = $2)
           AND NOT EXISTS (SELECT 1 FROM plan_access a WHERE a.plan_id = p.id AND a.user_id = s.user_id)",
        vehicle_id,
        plan_id,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Something about the sharing of a vehicle.
#[derive(Debug, Clone, Copy)]
pub struct SharingNews {
    pub user_id: Uuid,
    /// `access_granted`, `access_changed`, `ownership_received`, `member_joined` or `member_left`.
    pub kind: &'static str,
    pub vehicle_id: Uuid,
    /// Who did it.
    pub actor_id: Uuid,
    /// The role given.
    pub role: Option<&'static str>,
}

/// Tells one person. An older entry of the same kind about the same people goes: switching a role back and
/// forth must not push everything else out of someone's inbox.
pub async fn tell_sharing(conn: &mut PgConnection, news: SharingNews) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM inbox_entries
         WHERE user_id = $1 AND kind = $2 AND vehicle_id = $3 AND actor_id IS NOT DISTINCT FROM $4",
        news.user_id,
        news.kind,
        news.vehicle_id,
        news.actor_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "INSERT INTO inbox_entries (user_id, kind, vehicle_id, actor_id, role, created_at, updated_at)
         VALUES ($1, $2, $3, $4, $5, now(), now())",
        news.user_id,
        news.kind,
        news.vehicle_id,
        news.actor_id,
        news.role,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Tells the members that the owner has archived the vehicle.
pub async fn tell_archived(
    conn: &mut PgConnection,
    vehicle_id: Uuid,
    actor_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM inbox_entries WHERE vehicle_id = $1 AND kind = 'vehicle_archived'",
        vehicle_id,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "INSERT INTO inbox_entries (user_id, kind, vehicle_id, actor_id, created_at, updated_at)
         SELECT m.user_id, 'vehicle_archived', m.vehicle_id, $2, now(), now()
         FROM vehicle_members m WHERE m.vehicle_id = $1",
        vehicle_id,
        actor_id,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Tells the members that the owner took the vehicle back into use; the entry that it was archived goes. `soon`:
/// only those who have read that one. *Why: a mistake that was put right at once is no news.*
pub async fn tell_reactivated(
    conn: &mut PgConnection,
    vehicle_id: Uuid,
    actor_id: Uuid,
    soon: bool,
) -> Result<(), sqlx::Error> {
    let told = sqlx::query_scalar!(
        "SELECT m.user_id FROM vehicle_members m
         WHERE m.vehicle_id = $1 AND (NOT $2 OR EXISTS (
             SELECT 1 FROM inbox_entries e
             WHERE e.vehicle_id = $1 AND e.user_id = m.user_id AND e.kind = 'vehicle_archived'
               AND e.read_at IS NOT NULL))",
        vehicle_id,
        soon,
    )
    .fetch_all(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM inbox_entries
         WHERE vehicle_id = $1 AND (kind = 'vehicle_archived'
                                    OR (kind = 'vehicle_reactivated' AND user_id = ANY($2)))",
        vehicle_id,
        &told,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "INSERT INTO inbox_entries (user_id, kind, vehicle_id, actor_id, created_at, updated_at)
         SELECT u.id, 'vehicle_reactivated', $1, $3, now(), now() FROM unnest($2::uuid[]) AS u(id)",
        vehicle_id,
        &told,
        actor_id,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// From when to when the plans of a vehicle rested, as days where the owner is.
#[derive(Debug, Clone)]
pub struct Rest {
    /// The day it was put into the archive.
    pub from: Date,
    pub today: Date,
    pub archived_at: OffsetDateTime,
}

/// `None`: the vehicle is not archived. It is locked by the caller.
pub async fn rest(
    executor: impl PgExecutor<'_>,
    vehicle_id: Uuid,
    now: OffsetDateTime,
) -> Result<Option<Rest>, sqlx::Error> {
    sqlx::query_as!(
        Rest,
        r#"SELECT local_time_in(v.archived_at, o.time_zone)::date AS "from!",
                  local_time_in($2, o.time_zone)::date AS "today!", v.archived_at AS "archived_at!"
           FROM vehicles v JOIN users o ON o.id = v.owner_id
           WHERE v.id = $1 AND v.archived_at IS NOT NULL"#,
        vehicle_id,
        now,
    )
    .fetch_optional(executor)
    .await
}

/// These people do not see the vehicle any more: everything they had about it goes, also their choice of
/// reminders and their tiles for it. `tell`: they get one entry that says so, which keeps only the vehicle's name.
pub async fn access_ended(
    conn: &mut PgConnection,
    vehicle_id: Uuid,
    user_ids: &[Uuid],
    tell: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM inbox_entries WHERE vehicle_id = $1 AND user_id = ANY($2)",
        vehicle_id,
        user_ids,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM vehicle_notifications WHERE vehicle_id = $1 AND user_id = ANY($2)",
        vehicle_id,
        user_ids,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM vehicle_boards WHERE vehicle_id = $1 AND user_id = ANY($2)",
        vehicle_id,
        user_ids,
    )
    .execute(&mut *conn)
    .await?;
    // With access again they are told again.
    sqlx::query!(
        "DELETE FROM reminders_sent r USING plans p
         WHERE p.id = r.plan_id AND p.vehicle_id = $1 AND r.user_id = ANY($2)",
        vehicle_id,
        user_ids,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM plan_snoozes s USING plans p
         WHERE p.id = s.plan_id AND p.vehicle_id = $1 AND s.user_id = ANY($2)",
        vehicle_id,
        user_ids,
    )
    .execute(&mut *conn)
    .await?;
    if tell {
        sqlx::query!(
            "INSERT INTO inbox_entries (user_id, kind, vehicle_id, vehicle_name, created_at, updated_at)
             SELECT u.id, 'access_removed', v.id, v.name, now(), now()
             FROM vehicles v CROSS JOIN unnest($2::uuid[]) AS u(id) WHERE v.id = $1",
            vehicle_id,
            user_ids,
        )
        .execute(conn)
        .await?;
    }
    Ok(())
}

/// Entries about members are for the owner: at a transfer the old one's go.
pub async fn forget_members(
    executor: impl PgExecutor<'_>,
    vehicle_id: Uuid,
    user_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM inbox_entries
         WHERE vehicle_id = $1 AND user_id = $2 AND kind IN ('member_joined', 'member_left')",
        vehicle_id,
        user_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// An entry with what is looked up now.
#[derive(Debug, Clone)]
pub struct Entry {
    pub id: Uuid,
    pub kind: String,
    pub version: i32,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub read_at: Option<OffsetDateTime>,
    pub resolved_at: Option<OffsetDateTime>,
    pub subject: Option<String>,
    pub stage: Option<i16>,
    pub due_date: Option<Date>,
    pub due_km: Option<Decimal>,
    pub role: Option<String>,
    /// Not for `access_removed`.
    pub vehicle_id: Option<Uuid>,
    pub vehicle_name: Option<String>,
    pub actor_name: Option<String>,
    /// Not when it is deleted.
    pub plan_id: Option<Uuid>,
    pub plan_kind: Option<String>,
    pub plan_category: Option<String>,
    pub plan_title: Option<String>,
    pub cost_id: Option<Uuid>,
    pub cost_amount: Option<Decimal>,
    pub cost_currency: Option<String>,
    /// Of `channel_stopped`: the device's user agent ...
    pub device_name: Option<String>,
    /// ... or, as of `channel_added`, the channel that is none of push messages.
    pub channel: Option<String>,
    /// Of `key_expiring` and `key_expired`.
    pub key_name: Option<String>,
    pub key_expires_at: Option<OffsetDateTime>,
}

/// What the user may read now, the newest first.
pub async fn list(executor: impl PgExecutor<'_>, user_id: Uuid) -> Result<Vec<Entry>, sqlx::Error> {
    sqlx::query_as!(
        Entry,
        r#"SELECT e.id AS "id!", e.kind AS "kind!", e.version AS "version!",
                  e.created_at AS "created_at!", e.updated_at AS "updated_at!", e.read_at, e.resolved_at,
                  e.subject, e.stage, e.due_date, e.due_km, e.role,
                  CASE WHEN e.kind <> 'access_removed' THEN e.vehicle_id END AS vehicle_id,
                  COALESCE(e.vehicle_name, v.name) AS vehicle_name,
                  u.display_name AS "actor_name?",
                  CASE WHEN p.deleted_at IS NULL THEN p.id END AS plan_id,
                  p.kind AS "plan_kind?", p.category AS "plan_category?", p.title AS plan_title,
                  c.id AS "cost_id?", c.amount AS cost_amount, c.currency AS cost_currency,
                  e.device_name, e.channel, k.name AS "key_name?", k.expires_at AS "key_expires_at?"
           FROM inbox_shown e
           LEFT JOIN access_keys k ON k.id = e.key_id
           LEFT JOIN vehicles v ON v.id = e.vehicle_id
           LEFT JOIN users u ON u.id = e.actor_id
           LEFT JOIN plans p ON p.id = e.plan_id
           LEFT JOIN costs c ON c.id = e.cost_id
           WHERE e.user_id = $1
           ORDER BY e.updated_at DESC, e.id DESC
           LIMIT $2"#,
        user_id,
        ENTRIES_MAX,
    )
    .fetch_all(executor)
    .await
}

/// How many unread entries the user may read now.
pub async fn unread(executor: impl PgExecutor<'_>, user_id: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM inbox_shown WHERE user_id = $1 AND read_at IS NULL"#,
        user_id,
    )
    .fetch_one(executor)
    .await
}

/// Marks the user's own entries as read, each only if it still says what they saw. One that the job is just
/// changing is left out: it says something new, and waiting for it could end in a deadlock.
pub async fn seen(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    ids: &[Uuid],
    versions: &[i32],
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE inbox_entries SET read_at = now()
         WHERE id IN (
             SELECT e.id FROM inbox_entries e
             JOIN unnest($2::uuid[], $3::integer[]) AS s(id, version) ON e.id = s.id AND e.version = s.version
             WHERE e.user_id = $1 AND e.read_at IS NULL
             FOR UPDATE OF e SKIP LOCKED)",
        user_id,
        ids,
        versions,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Removes what is older than 90 days, what is past the newest 200 of a person, and what lost its vehicle.
pub async fn clean(conn: &mut PgConnection) -> Result<u64, sqlx::Error> {
    let done = sqlx::query!(
        "DELETE FROM inbox_entries WHERE id IN (
             SELECT id FROM (
                 SELECT id, updated_at, kind, vehicle_id,
                        row_number() OVER (PARTITION BY user_id ORDER BY updated_at DESC, id DESC) AS place
                 FROM inbox_entries) e
             WHERE e.updated_at < now() - make_interval(hours => 90 * 24) OR e.place > $1
                OR (e.vehicle_id IS NULL AND e.kind NOT IN ('access_removed', 'channel_stopped', 'channel_added',
                                                                    'key_expiring', 'key_expired')))",
        ENTRIES_MAX,
    )
    .execute(conn)
    .await?;
    Ok(done.rows_affected())
}

/// Someone who gets the reminders of a vehicle.
#[derive(Debug, Clone)]
pub struct Person {
    pub user_id: Uuid,
    pub role: String,
    /// Their day and hour now.
    pub today: Date,
    pub hour: i32,
    pub lead_days: Option<i32>,
    pub lead_km: Option<Decimal>,
}

/// Everyone with reminders on for the vehicle whose account works and who has not hidden costs.
pub async fn people(
    executor: impl PgExecutor<'_>,
    vehicle_id: Uuid,
    now: OffsetDateTime,
) -> Result<Vec<Person>, sqlx::Error> {
    sqlx::query_as!(
        Person,
        r#"SELECT u.id AS user_id, r.role AS "role!", local_time_in($2, u.time_zone)::date AS "today!",
                  extract(hour FROM local_time_in($2, u.time_zone))::integer AS "hour!",
                  u.lead_days, u.lead_km
           FROM vehicle_reminders r JOIN users u ON u.id = r.user_id
           WHERE r.vehicle_id = $1 AND r.enabled AND u.disabled_at IS NULL AND NOT u.costs_hidden
           ORDER BY u.id"#,
        vehicle_id,
        now,
    )
    .fetch_all(executor)
    .await
}

/// The user's own choice of reminders for a vehicle they see.
pub async fn set_reminders(
    executor: impl PgExecutor<'_>,
    vehicle_id: Uuid,
    user_id: Uuid,
    enabled: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO vehicle_notifications (vehicle_id, user_id, enabled) VALUES ($1, $2, $3)
         ON CONFLICT (vehicle_id, user_id) DO UPDATE SET enabled = EXCLUDED.enabled",
        vehicle_id,
        user_id,
        enabled,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// The vehicles with something the job has to look at. The plans of an archived one rest.
pub async fn vehicles_with_plans(executor: impl PgExecutor<'_>) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT DISTINCT p.vehicle_id FROM plans p JOIN vehicles v ON v.id = p.vehicle_id
         WHERE p.deleted_at IS NULL AND p.ended_at IS NULL AND v.deleted_at IS NULL
           AND v.archived_on IS NULL
         ORDER BY p.vehicle_id"
    )
    .fetch_all(executor)
    .await
}

/// A vehicle as the job needs it.
#[derive(Debug, Clone)]
pub struct JobVehicle {
    pub currency: String,
    /// The day where the owner is: payments and terms go by it.
    pub today: Date,
    /// The owner's clock, for the offset from UTC.
    pub local: time::PrimitiveDateTime,
}

/// Locks the vehicle for the job. `None`: it is gone, or archived by now.
pub async fn lock_vehicle(
    executor: impl PgExecutor<'_>,
    vehicle_id: Uuid,
    now: OffsetDateTime,
) -> Result<Option<JobVehicle>, sqlx::Error> {
    sqlx::query_as!(
        JobVehicle,
        r#"SELECT v.currency AS "currency!", local_time_in($2, o.time_zone)::date AS "today!",
                  local_time_in($2, o.time_zone) AS "local!"
           FROM vehicles v JOIN users o ON o.id = v.owner_id
           WHERE v.id = $1 AND v.deleted_at IS NULL AND v.archived_on IS NULL
           FOR UPDATE OF v"#,
        vehicle_id,
        now,
    )
    .fetch_optional(executor)
    .await
}

/// Days on which a payment in a currency other than the vehicle's is due by now.
pub async fn foreign_payment_days(
    executor: impl PgExecutor<'_>,
    until: Date,
) -> Result<Vec<Date>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT DISTINCT p.due_date AS "due_date!"
           FROM plans p JOIN vehicles v ON v.id = p.vehicle_id
           WHERE p.auto_log AND p.deleted_at IS NULL AND p.ended_at IS NULL AND v.deleted_at IS NULL
             AND v.archived_on IS NULL AND p.currency <> v.currency AND p.due_date <= $1
           ORDER BY 1 LIMIT 10"#,
        until,
    )
    .fetch_all(executor)
    .await
}

/// What the state of a plan depends on for one person.
#[derive(Debug, Clone)]
pub struct Viewer {
    /// The day where they are.
    pub today: Date,
    pub lead_days: Option<i32>,
    pub lead_km: Option<Decimal>,
}

pub async fn viewer(executor: impl PgExecutor<'_>, user_id: Uuid) -> Result<Viewer, sqlx::Error> {
    sqlx::query_as!(
        Viewer,
        r#"SELECT local_time_in(now(), time_zone)::date AS "today!", lead_days, lead_km
           FROM users WHERE id = $1"#,
        user_id,
    )
    .fetch_one(executor)
    .await
}
