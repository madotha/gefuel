//! `plans`, what completed them (`plan_completions`) and "remind me later" (`plan_snoozes`).
//!
//! Who may know of a plan is decided in one place, the view `plan_access`: a plan that is for the owner
//! only does not exist for anybody else. Every function for a request takes a [`VehicleAccess`] and reads
//! through that view. The functions that take bare IDs are for the hourly job and for what a cost does to
//! its plan ([`crate::plans`]): they answer nothing to a person, and the caller holds the vehicle's lock.

use std::pin::Pin;

use gefuel_calc::plans::Due;
use rust_decimal::Decimal;
use sqlx::{PgConnection, PgExecutor};
use time::{Date, OffsetDateTime};
use tokio_stream::Stream;
use uuid::Uuid;

use crate::{
    access::vehicle::{Requirement, VehicleAccess, Write},
    db::fuel_stops::Existing,
};

/// A stored plan. Decimals have the scale of their column.
#[derive(Debug, Clone)]
pub struct Plan {
    pub id: Uuid,
    pub vehicle_id: Uuid,
    /// `task` or `contract`.
    pub kind: String,
    pub category: String,
    pub title: Option<String>,
    pub due_date: Option<Date>,
    /// The day of the month that was typed.
    pub due_day: Option<i16>,
    pub due_km: Option<Decimal>,
    pub repeat_months: Option<i32>,
    pub repeat_km: Option<Decimal>,
    /// `done` or `schedule`.
    pub repeat_from: String,
    pub lead_days: Option<i32>,
    pub lead_km: Option<Decimal>,
    pub amount: Option<Decimal>,
    pub currency: Option<String>,
    pub auto_log: bool,
    pub provider: Option<String>,
    pub contract_number: Option<String>,
    pub term_start: Option<Date>,
    pub term_end: Option<Date>,
    pub term_day: Option<i16>,
    pub notice_months: Option<i32>,
    pub renew_months: Option<i32>,
    pub owner_only: bool,
    pub last_done_date: Option<Date>,
    pub last_done_km: Option<Decimal>,
    pub ended_at: Option<OffsetDateTime>,
    /// When a person last set what is due.
    pub dates_set_at: OffsetDateTime,
    /// Between these days, both left out, the vehicle was in the archive: the app enters nothing for them.
    pub rest_from: Option<Date>,
    pub rest_until: Option<Date>,
    pub version: i32,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// Everything a create or an edit writes, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanFields {
    pub category: &'static str,
    pub title: Option<String>,
    pub due_date: Option<Date>,
    pub due_km: Option<Decimal>,
    pub repeat_months: Option<i32>,
    pub repeat_km: Option<Decimal>,
    pub repeat_from: &'static str,
    pub lead_days: Option<i32>,
    pub lead_km: Option<Decimal>,
    pub amount: Option<Decimal>,
    /// Only with an amount.
    pub currency: Option<String>,
    pub auto_log: bool,
    pub provider: Option<String>,
    pub contract_number: Option<String>,
    pub term_start: Option<Date>,
    pub term_end: Option<Date>,
    pub notice_months: Option<i32>,
    pub renew_months: Option<i32>,
    pub owner_only: bool,
}

fn day_of(date: Option<Date>) -> Option<i16> {
    date.map(|date| date.day().into())
}

/// The vehicle's plans that the user may know of and that are not deleted, in no particular order; with
/// `ids` only those.
pub async fn list<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
    ids: Option<&[Uuid]>,
) -> Result<Vec<Plan>, sqlx::Error> {
    sqlx::query_as!(
        Plan,
        r#"SELECT p.id, p.vehicle_id, p.kind, p.category, p.title, p.due_date, p.due_day, p.due_km,
                  p.repeat_months, p.repeat_km, p.repeat_from, p.lead_days, p.lead_km, p.amount,
                  p.currency, p.auto_log, p.provider, p.contract_number, p.term_start, p.term_end,
                  p.term_day, p.notice_months, p.renew_months, p.owner_only, p.last_done_date,
                  p.last_done_km, p.ended_at, p.dates_set_at, p.rest_from, p.rest_until, p.version, p.created_at, p.updated_at
           FROM plans p
           JOIN plan_access a ON a.plan_id = p.id AND a.user_id = $2
           WHERE p.vehicle_id = $1 AND p.deleted_at IS NULL AND ($3::uuid[] IS NULL OR p.id = ANY($3))"#,
        access.vehicle_id(),
        access.user_id(),
        ids,
    )
    .fetch_all(executor)
    .await
}

/// One plan; `None` when the vehicle has no such plan, it is deleted, or the user may not know of it.
pub async fn get<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
    plan_id: Uuid,
) -> Result<Option<Plan>, sqlx::Error> {
    Ok(list(executor, access, Some(&[plan_id])).await?.pop())
}

/// A stream of plans, read from the database as it is polled.
pub type PlanStream<'e> = Pin<Box<dyn Stream<Item = Result<Plan, sqlx::Error>> + Send + 'e>>;

/// For the backup: the vehicle's plans that the user may know of and that are not deleted, oldest first.
pub fn export(conn: &mut PgConnection, user_id: Uuid, vehicle_id: Uuid) -> PlanStream<'_> {
    sqlx::query_as!(
        Plan,
        r#"SELECT p.id, p.vehicle_id, p.kind, p.category, p.title, p.due_date, p.due_day, p.due_km,
                  p.repeat_months, p.repeat_km, p.repeat_from, p.lead_days, p.lead_km, p.amount,
                  p.currency, p.auto_log, p.provider, p.contract_number, p.term_start, p.term_end,
                  p.term_day, p.notice_months, p.renew_months, p.owner_only, p.last_done_date,
                  p.last_done_km, p.ended_at, p.dates_set_at, p.rest_from, p.rest_until, p.version, p.created_at, p.updated_at
           FROM plans p
           JOIN plan_access a ON a.plan_id = p.id AND a.user_id = $1
           WHERE p.vehicle_id = $2 AND p.deleted_at IS NULL
           ORDER BY p.created_at, p.id"#,
        user_id,
        vehicle_id,
    )
    .fetch(conn)
}

/// Whoever may know of them: with an ID that plan, deleted or not; without one every plan of the vehicle
/// that is neither deleted nor ended.
pub async fn stored(
    executor: impl PgExecutor<'_>,
    vehicle_id: Uuid,
    plan_id: Option<Uuid>,
) -> Result<Vec<Plan>, sqlx::Error> {
    sqlx::query_as!(
        Plan,
        r#"SELECT p.id, p.vehicle_id, p.kind, p.category, p.title, p.due_date, p.due_day, p.due_km,
                  p.repeat_months, p.repeat_km, p.repeat_from, p.lead_days, p.lead_km, p.amount,
                  p.currency, p.auto_log, p.provider, p.contract_number, p.term_start, p.term_end,
                  p.term_day, p.notice_months, p.renew_months, p.owner_only, p.last_done_date,
                  p.last_done_km, p.ended_at, p.dates_set_at, p.rest_from, p.rest_until, p.version, p.created_at, p.updated_at
           FROM plans p
           WHERE p.vehicle_id = $1
             AND CASE WHEN $2::uuid IS NULL THEN p.deleted_at IS NULL AND p.ended_at IS NULL
                      ELSE p.id = $2 END
           ORDER BY p.id"#,
        vehicle_id,
        plan_id,
    )
    .fetch_all(executor)
    .await
}

/// Looks for a plan ID in the whole table. It is the user's own only while they may know of it.
pub async fn existing(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Write>,
    plan_id: Uuid,
) -> Result<Option<Existing>, sqlx::Error> {
    sqlx::query_as!(
        Existing,
        r#"SELECT (p.vehicle_id = $2 AND p.created_by IS NOT DISTINCT FROM $3
                   AND EXISTS (SELECT 1 FROM plan_access a
                               WHERE a.plan_id = p.id AND a.user_id = $3)) AS "own!",
                  p.deleted_at IS NOT NULL AS "deleted!", p.create_hash
           FROM plans p WHERE p.id = $1"#,
        plan_id,
        access.vehicle_id(),
        access.user_id(),
    )
    .fetch_optional(executor)
    .await
}

/// How many plans the vehicle has, deleted ones included: they can come back.
pub async fn count<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM plans WHERE vehicle_id = $1"#,
        access.vehicle_id(),
    )
    .fetch_one(executor)
    .await
}

/// Inserts a plan. False when the ID is taken.
pub async fn create(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Write>,
    plan_id: Uuid,
    create_hash: &[u8],
    kind: &str,
    fields: &PlanFields,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "INSERT INTO plans (
             id, vehicle_id, create_hash, created_by, updated_by, kind, category, title, due_date,
             due_day, due_km, repeat_months, repeat_km, repeat_from, lead_days, lead_km, amount,
             currency, auto_log, provider, contract_number, term_start, term_end, term_day,
             notice_months, renew_months, owner_only)
         VALUES ($1, $2, $3, $4, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18,
                 $19, $20, $21, $22, $23, $24, $25, $26)
         ON CONFLICT (id) DO NOTHING",
        plan_id,
        access.vehicle_id(),
        create_hash,
        access.user_id(),
        kind,
        fields.category,
        fields.title,
        fields.due_date,
        day_of(fields.due_date),
        fields.due_km,
        fields.repeat_months,
        fields.repeat_km,
        fields.repeat_from,
        fields.lead_days,
        fields.lead_km,
        fields.amount,
        fields.currency,
        fields.auto_log,
        fields.provider,
        fields.contract_number,
        fields.term_start,
        fields.term_end,
        day_of(fields.term_end),
        fields.notice_months,
        fields.renew_months,
        fields.owner_only,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// What an edit does to the reminders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moved {
    /// What is due, or when to tell about it, is another now.
    pub dates: bool,
    /// An ended plan is open again.
    pub reopen: bool,
}

/// Writes the fields and moves to the next version. The day of the month that is meant stays while the
/// date does.
pub async fn update(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Write>,
    plan_id: Uuid,
    fields: &PlanFields,
    moved: Moved,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE plans SET
             updated_by = $3, category = $4, title = $5,
             due_day = CASE WHEN due_date IS NOT DISTINCT FROM $6 THEN due_day ELSE $7 END,
             rest_from = CASE WHEN due_date IS NOT DISTINCT FROM $6 THEN rest_from END,
             rest_until = CASE WHEN due_date IS NOT DISTINCT FROM $6 THEN rest_until END,
             due_date = $6, due_km = $8, repeat_months = $9, repeat_km = $10, repeat_from = $11,
             lead_days = $12, lead_km = $13, amount = $14, currency = $15, auto_log = $16,
             provider = $17, contract_number = $18, term_start = $19,
             term_day = CASE WHEN term_end IS NOT DISTINCT FROM $20 THEN term_day ELSE $21 END,
             term_end = $20, notice_months = $22, renew_months = $23, owner_only = $24,
             dates_set_at = CASE WHEN $25 THEN now() ELSE dates_set_at END,
             ended_at = CASE WHEN $26 THEN NULL ELSE ended_at END,
             version = version + 1
         WHERE id = $1 AND vehicle_id = $2 AND deleted_at IS NULL",
        plan_id,
        access.vehicle_id(),
        access.user_id(),
        fields.category,
        fields.title,
        fields.due_date,
        day_of(fields.due_date),
        fields.due_km,
        fields.repeat_months,
        fields.repeat_km,
        fields.repeat_from,
        fields.lead_days,
        fields.lead_km,
        fields.amount,
        fields.currency,
        fields.auto_log,
        fields.provider,
        fields.contract_number,
        fields.term_start,
        fields.term_end,
        day_of(fields.term_end),
        fields.notice_months,
        fields.renew_months,
        fields.owner_only,
        moved.dates,
        moved.reopen,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Deletes (soft) or brings back a plan the user may know of. False when there is nothing to do.
pub async fn set_deleted(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Write>,
    plan_id: Uuid,
    deleted: bool,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE plans p SET deleted_at = CASE WHEN $4 THEN now() END, updated_by = $3,
                            version = version + 1
         WHERE p.id = $1 AND p.vehicle_id = $2 AND (p.deleted_at IS NULL) = $4
           AND EXISTS (SELECT 1 FROM plan_access a WHERE a.plan_id = p.id AND a.user_id = $3)",
        plan_id,
        access.vehicle_id(),
        access.user_id(),
        deleted,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// What is due now, what was done last, and whether the plan is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub due: Due,
    pub last_done_date: Option<Date>,
    pub last_done_km: Option<Decimal>,
    pub ended: bool,
}

/// Moves a plan on or back. `by`: the person whose cost did it; without one the app did, and the
/// reminders go on as if the date had always been there.
pub async fn move_to(
    executor: impl PgExecutor<'_>,
    plan_id: Uuid,
    to: &Position,
    by: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE plans SET due_date = $2, due_day = $3, due_km = $4, last_done_date = $5,
             last_done_km = $6, ended_at = CASE WHEN $7 THEN COALESCE(ended_at, now()) END,
             updated_by = COALESCE($8, updated_by),
             dates_set_at = CASE WHEN $8::uuid IS NULL THEN dates_set_at ELSE now() END,
             version = version + 1
         WHERE id = $1",
        plan_id,
        to.due.date,
        to.due.day.map(i16::from),
        to.due.km,
        to.last_done_date,
        to.last_done_km,
        to.ended,
        by,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// The payment that the app should have entered passed while the vehicle was in the archive, and there is no
/// next one: it is a person's to tick off or delete.
pub async fn stop_auto_log(
    executor: impl PgExecutor<'_>,
    plan_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE plans SET auto_log = false, version = version + 1 WHERE id = $1",
        plan_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// The vehicle was in the archive after `from` and before `until`: what the app enters by itself leaves these days
/// out. Also for deleted plans, which can come back. One that still waits from a rest before keeps that, too.
pub async fn set_rest(
    executor: impl PgExecutor<'_>,
    vehicle_id: Uuid,
    from: Date,
    until: Date,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE plans SET rest_from = CASE WHEN due_date <= rest_from THEN rest_from ELSE $2 END,
                          rest_until = $3
         WHERE vehicle_id = $1 AND auto_log AND ended_at IS NULL",
        vehicle_id,
        from,
        until,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Renews a contract until `term_end`; `None`: its term is over, it ends.
pub async fn set_term(
    executor: impl PgExecutor<'_>,
    plan_id: Uuid,
    term_end: Option<Date>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE plans SET term_end = COALESCE($2, term_end),
             ended_at = CASE WHEN $2::date IS NULL THEN now() ELSE ended_at END, version = version + 1
         WHERE id = $1",
        plan_id,
        term_end,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// A cost that completed a plan.
#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)] // independent facts, as stored
pub struct Completion {
    pub cost_id: Uuid,
    pub plan_id: Uuid,
    pub automatic: bool,
    pub applied: bool,
    /// Before.
    pub due_date: Option<Date>,
    pub due_day: Option<i16>,
    pub due_km: Option<Decimal>,
    pub last_done_date: Option<Date>,
    pub last_done_km: Option<Decimal>,
    /// After.
    pub next_date: Option<Date>,
    pub next_km: Option<Decimal>,
    pub ended: bool,
    /// The cost as it is now.
    pub cost_deleted: bool,
    pub cost_date: Date,
    pub cost_km: Option<Decimal>,
}

/// The completions of the plan that this cost completed, the newest first; none when it completed none.
pub async fn completions_beside(
    executor: impl PgExecutor<'_>,
    vehicle_id: Uuid,
    cost_id: Uuid,
) -> Result<Vec<Completion>, sqlx::Error> {
    sqlx::query_as!(
        Completion,
        r#"SELECT o.cost_id, o.plan_id, o.automatic, o.applied, o.due_date, o.due_day, o.due_km,
                  o.last_done_date, o.last_done_km, o.next_date, o.next_km, o.ended,
                  c.deleted_at IS NOT NULL AS "cost_deleted!", c.local_date AS cost_date,
                  c.odometer_km AS cost_km
           FROM plan_completions this
           JOIN plan_completions o ON o.plan_id = this.plan_id
           JOIN costs c ON c.id = o.cost_id
           WHERE this.cost_id = $2 AND c.vehicle_id = $1
           ORDER BY o.created_at DESC, o.cost_id DESC"#,
        vehicle_id,
        cost_id,
    )
    .fetch_all(executor)
    .await
}

/// Notes what a cost did to its plan; done again after an undo it replaces the note.
pub async fn record_completion(
    executor: impl PgExecutor<'_>,
    plan: &Plan,
    cost_id: Uuid,
    automatic: bool,
    next: &Due,
    ended: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO plan_completions (cost_id, plan_id, automatic, due_date, due_day, due_km,
             last_done_date, last_done_km, next_date, next_km, ended)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
         ON CONFLICT (cost_id) DO UPDATE SET applied = true, due_date = EXCLUDED.due_date,
             due_day = EXCLUDED.due_day, due_km = EXCLUDED.due_km,
             last_done_date = EXCLUDED.last_done_date, last_done_km = EXCLUDED.last_done_km,
             next_date = EXCLUDED.next_date, next_km = EXCLUDED.next_km, ended = EXCLUDED.ended",
        cost_id,
        plan.id,
        automatic,
        plan.due_date,
        plan.due_day,
        plan.due_km,
        plan.last_done_date,
        plan.last_done_km,
        next.date,
        next.km,
        ended,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// The plan was moved back: the cost completes nothing for now.
pub async fn unapply(executor: impl PgExecutor<'_>, cost_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE plan_completions SET applied = false WHERE cost_id = $1",
        cost_id
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Whether the app wrote the payment of this day already.
pub async fn is_logged(
    executor: impl PgExecutor<'_>,
    plan_id: Uuid,
    due_date: Date,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM plan_completions
                          WHERE plan_id = $1 AND due_date = $2 AND automatic) AS "logged!""#,
        plan_id,
        due_date,
    )
    .fetch_one(executor)
    .await
}

/// The cost that completed each of these plans last, if it is still there: plan, cost.
pub async fn last_costs(
    executor: impl PgExecutor<'_>,
    plan_ids: &[Uuid],
) -> Result<Vec<(Uuid, Uuid)>, sqlx::Error> {
    let rows = sqlx::query!(
        "SELECT DISTINCT ON (o.plan_id) o.plan_id, o.cost_id
         FROM plan_completions o JOIN costs c ON c.id = o.cost_id
         WHERE o.plan_id = ANY($1) AND c.deleted_at IS NULL
         ORDER BY o.plan_id, c.occurred_at DESC, o.cost_id DESC",
        plan_ids,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.plan_id, row.cost_id))
        .collect())
}

/// Until when each person has put off the plans of the vehicle: plan, person, day.
pub async fn snoozes(
    executor: impl PgExecutor<'_>,
    vehicle_id: Uuid,
) -> Result<Vec<(Uuid, Uuid, Date)>, sqlx::Error> {
    let rows = sqlx::query!(
        "SELECT s.plan_id, s.user_id, s.until
         FROM plan_snoozes s JOIN plans p ON p.id = s.plan_id WHERE p.vehicle_id = $1",
        vehicle_id,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.plan_id, row.user_id, row.until))
        .collect())
}

/// Puts the reminders of a plan off for the user. What they were told is forgotten, so that the stage it
/// has by then is told once more; not a notice deadline before that day, which is not put off. The caller has found the plan with [`get`].
pub async fn snooze<R: Requirement>(
    conn: &mut PgConnection,
    access: &VehicleAccess<R>,
    plan_id: Uuid,
    until: Date,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO plan_snoozes (plan_id, user_id, until) VALUES ($1, $2, $3)
         ON CONFLICT (plan_id, user_id) DO UPDATE SET until = EXCLUDED.until",
        plan_id,
        access.user_id(),
        until,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM reminders_sent
         WHERE plan_id = $1 AND user_id = $2 AND NOT (subject = 'notice' AND due_date < $3)",
        plan_id,
        access.user_id(),
        until,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Nobody has the plan put off any more, or (`user_id`) not this person.
pub async fn clear_snoozes(
    executor: impl PgExecutor<'_>,
    plan_id: Uuid,
    user_id: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM plan_snoozes WHERE plan_id = $1 AND ($2::uuid IS NULL OR user_id = $2)",
        plan_id,
        user_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// A reading of the odometer, of a fuel stop or a cost that is not deleted.
#[derive(Debug, Clone)]
pub struct OdometerRow {
    pub occurred_at: OffsetDateTime,
    pub local_date: Date,
    pub odometer_km: Decimal,
    pub is_cost: bool,
}

/// Every reading of the vehicle, oldest first.
pub async fn readings(
    executor: impl PgExecutor<'_>,
    vehicle_id: Uuid,
) -> Result<Vec<OdometerRow>, sqlx::Error> {
    sqlx::query_as!(
        OdometerRow,
        r#"SELECT occurred_at AS "occurred_at!", local_date AS "local_date!",
                  odometer_km AS "odometer_km!", is_cost AS "is_cost!"
           FROM (SELECT occurred_at, local_date, odometer_km, false AS is_cost FROM fuel_stops
                 WHERE vehicle_id = $1 AND deleted_at IS NULL AND odometer_km IS NOT NULL
                 UNION ALL
                 SELECT occurred_at, local_date, odometer_km, true FROM costs
                 WHERE vehicle_id = $1 AND deleted_at IS NULL AND odometer_km IS NOT NULL) r
           ORDER BY occurred_at, odometer_km"#,
        vehicle_id,
    )
    .fetch_all(executor)
    .await
}
