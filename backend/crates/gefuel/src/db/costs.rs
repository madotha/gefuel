//! `costs`: what a vehicle cost besides fuel.
//!
//! Built like [`super::fuel_stops`]: every function takes a [`VehicleAccess`], and a cost is always
//! found by its ID *and* the vehicle's ID. The one exception is [`existing`], which looks for an ID in
//! the whole table and tells only whether it is the user's own cost of this vehicle.
//!
//! Every write first locks the vehicle's row ([`super::fuel_stops::lock_vehicle`]): the currency lock
//! and the limit depend on more than one row.

use gefuel_calc::Fx;
use rust_decimal::Decimal;
use sqlx::PgExecutor;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::{
    access::vehicle::{Requirement, VehicleAccess, Write},
    db::fuel_stops::Existing,
};

/// Most costs of one vehicle, deleted ones that can still come back included.
pub const COSTS_MAX: i64 = 20_000;

/// A stored cost, as one user may see it. Decimals have the scale of their column.
#[derive(Debug, Clone)]
pub struct Cost {
    pub id: Uuid,
    pub occurred_at: OffsetDateTime,
    pub local_date: Date,
    pub utc_offset_minutes: i16,
    pub category: String,
    pub title: Option<String>,
    pub vendor: Option<String>,
    /// `None`: no amount recorded; then everything down to `amount_vehicle` is `None` too.
    pub amount: Option<Decimal>,
    pub currency: Option<String>,
    pub fx_rate: Option<Decimal>,
    /// `same`, `ecb` or `manual`.
    pub fx_source: Option<String>,
    pub fx_rate_date: Option<Date>,
    pub amount_vehicle: Option<Decimal>,
    /// The vehicle's currency (the one of `amount_vehicle`).
    pub vehicle_currency: String,
    pub odometer_km: Option<Decimal>,
    pub period_from: Option<Date>,
    pub period_until: Option<Date>,
    pub warranty_until: Option<Date>,
    pub warranty_km: Option<Decimal>,
    pub tags: Vec<String>,
    pub note: Option<String>,
    /// The app wrote it for a plan. Not said of a plan the user may not know of.
    pub automatic: bool,
    /// The plan it completed, if the user may know of it and it is not deleted.
    pub plan_id: Option<Uuid>,
    pub plan_category: Option<String>,
    pub plan_title: Option<String>,
    pub version: i32,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// The amount of a cost, which has all of this or nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paid {
    pub amount: Decimal,
    pub currency: String,
    pub fx: Fx,
    pub amount_vehicle: Decimal,
}

/// Everything a create or an edit writes, checked and calculated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostFields {
    pub occurred_at: OffsetDateTime,
    pub local_date: Date,
    pub utc_offset_minutes: i16,
    pub category: String,
    pub title: Option<String>,
    pub vendor: Option<String>,
    pub paid: Option<Paid>,
    pub odometer_km: Option<Decimal>,
    pub period_from: Option<Date>,
    pub period_until: Option<Date>,
    pub warranty_until: Option<Date>,
    pub warranty_km: Option<Decimal>,
    pub tags: Vec<String>,
    pub note: Option<String>,
}

/// What lists and sums need of a cost.
#[derive(Debug, Clone)]
pub struct CostEntry {
    pub id: Uuid,
    pub occurred_at: OffsetDateTime,
    pub local_date: Date,
    pub category: String,
    pub amount_vehicle: Option<Decimal>,
    /// Something fitted to the vehicle: a part, tyres, or anything with a warranty.
    pub is_part: bool,
}

/// The vehicle's costs (not deleted), in no particular order.
pub async fn entries<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
) -> Result<Vec<CostEntry>, sqlx::Error> {
    sqlx::query_as!(
        CostEntry,
        r#"SELECT id, occurred_at, local_date, category, amount_vehicle,
                (category IN ('part', 'tyres') OR warranty_until IS NOT NULL
                 OR warranty_km IS NOT NULL) AS "is_part!"
         FROM costs WHERE vehicle_id = $1 AND deleted_at IS NULL"#,
        access.vehicle_id(),
    )
    .fetch_all(executor)
    .await
}

/// One cost of the vehicle for the position in the list, also when it was deleted since (a page's
/// cursor must keep working).
pub async fn cursor<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
    cost_id: Uuid,
) -> Result<Option<CostEntry>, sqlx::Error> {
    sqlx::query_as!(
        CostEntry,
        r#"SELECT id, occurred_at, local_date, category, amount_vehicle,
                (category IN ('part', 'tyres') OR warranty_until IS NOT NULL
                 OR warranty_km IS NOT NULL) AS "is_part!"
         FROM costs WHERE id = $1 AND vehicle_id = $2"#,
        cost_id,
        access.vehicle_id(),
    )
    .fetch_optional(executor)
    .await
}

/// The IDs of the vehicle's costs (not deleted) with `text` in the title, the vendor, the note or a
/// tag. Compared as [`super::fuel_stops::matching_ids`] does.
pub async fn matching_ids<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
    text: &str,
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT c.id FROM costs c, name_search_key($2) AS k(key)
         WHERE c.vehicle_id = $1 AND c.deleted_at IS NULL AND k.key <> ''
           AND (strpos(name_search_key(c.title), k.key) > 0
                OR strpos(name_search_key(c.vendor), k.key) > 0
                OR strpos(name_search_key(c.note), k.key) > 0
                OR EXISTS (SELECT 1 FROM unnest(c.tags) AS t(tag)
                           WHERE strpos(name_search_key(t.tag), k.key) > 0))",
        access.vehicle_id(),
        text,
    )
    .fetch_all(executor)
    .await
}

/// The costs of the vehicle with these IDs, in no particular order. IDs of other vehicles and of
/// deleted costs are left out.
pub async fn by_ids<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
    ids: &[Uuid],
) -> Result<Vec<Cost>, sqlx::Error> {
    sqlx::query_as!(
        Cost,
        r#"SELECT c.id, c.occurred_at, c.local_date, c.utc_offset_minutes, c.category, c.title,
                  c.vendor, c.amount, c.currency, c.fx_rate, c.fx_source, c.fx_rate_date,
                  c.amount_vehicle, v.currency AS "vehicle_currency!", c.odometer_km, c.period_from,
                  c.period_until, c.warranty_until, c.warranty_km, c.tags, c.note,
                  COALESCE(o.automatic AND a.plan_id IS NOT NULL, false) AS "automatic!",
                  p.id AS "plan_id?", p.category AS "plan_category?", p.title AS plan_title, c.version,
                  c.created_at, c.updated_at
           FROM costs c JOIN vehicles v ON v.id = c.vehicle_id
           LEFT JOIN plan_completions o ON o.cost_id = c.id
           LEFT JOIN plan_access a ON a.plan_id = o.plan_id AND a.user_id = $3
           LEFT JOIN plans p ON p.id = a.plan_id AND p.deleted_at IS NULL
           WHERE c.id = ANY($1) AND c.vehicle_id = $2 AND c.deleted_at IS NULL"#,
        ids,
        access.vehicle_id(),
        access.user_id(),
    )
    .fetch_all(executor)
    .await
}

/// One cost of the vehicle; `None` when the vehicle has no such cost or it is deleted.
pub async fn get<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
    cost_id: Uuid,
) -> Result<Option<Cost>, sqlx::Error> {
    Ok(by_ids(executor, access, &[cost_id]).await?.pop())
}

/// Looks for a cost ID in the whole table (IDs are unique across vehicles).
pub async fn existing(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Write>,
    cost_id: Uuid,
) -> Result<Option<Existing>, sqlx::Error> {
    sqlx::query_as!(
        Existing,
        r#"SELECT (vehicle_id = $2 AND created_by IS NOT DISTINCT FROM $3) AS "own!",
                  deleted_at IS NOT NULL AS "deleted!", create_hash
           FROM costs WHERE id = $1"#,
        cost_id,
        access.vehicle_id(),
        access.user_id(),
    )
    .fetch_optional(executor)
    .await
}

/// How many costs the vehicle has, deleted ones included: they can come back.
pub async fn count<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
) -> Result<i64, sqlx::Error> {
    count_of(executor, access.vehicle_id()).await
}

/// The same for the job that writes payments.
pub async fn count_of(executor: impl PgExecutor<'_>, vehicle_id: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM costs WHERE vehicle_id = $1"#,
        vehicle_id,
    )
    .fetch_one(executor)
    .await
}

/// Inserts a cost. False when the ID is taken; a concurrent create with the same ID (on another
/// vehicle) is waited for.
pub async fn create(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Write>,
    cost_id: Uuid,
    create_hash: &[u8],
    fields: &CostFields,
) -> Result<bool, sqlx::Error> {
    let by = Some((access.user_id(), create_hash));
    insert(executor, access.vehicle_id(), by, cost_id, fields).await
}

/// Inserts a payment the app writes for a plan: nobody's cost. The caller holds the vehicle's lock.
pub async fn create_automatic(
    executor: impl PgExecutor<'_>,
    vehicle_id: Uuid,
    cost_id: Uuid,
    fields: &CostFields,
) -> Result<bool, sqlx::Error> {
    insert(executor, vehicle_id, None, cost_id, fields).await
}

/// `by`: the person and the hash of their request.
async fn insert(
    executor: impl PgExecutor<'_>,
    vehicle_id: Uuid,
    by: Option<(Uuid, &[u8])>,
    cost_id: Uuid,
    fields: &CostFields,
) -> Result<bool, sqlx::Error> {
    let paid = fields.paid.as_ref();
    let done = sqlx::query!(
        "INSERT INTO costs (
             id, vehicle_id, create_hash, created_by, updated_by, occurred_at, local_date,
             utc_offset_minutes, category, title, vendor, amount, currency, fx_rate, fx_source,
             fx_rate_date, amount_vehicle, odometer_km, period_from, period_until, warranty_until,
             warranty_km, tags, note)
         VALUES ($1, $2, $3, $4, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17,
                 $18, $19, $20, $21, $22, $23)
         ON CONFLICT (id) DO NOTHING",
        cost_id,
        vehicle_id,
        by.map(|(_, hash)| hash),
        by.map(|(user_id, _)| user_id),
        fields.occurred_at,
        fields.local_date,
        fields.utc_offset_minutes,
        fields.category,
        fields.title,
        fields.vendor,
        paid.map(|paid| paid.amount),
        paid.map(|paid| paid.currency.as_str()),
        paid.map(|paid| paid.fx.rate),
        paid.map(|paid| paid.fx.source.as_str()),
        paid.and_then(|paid| paid.fx.rate_date),
        paid.map(|paid| paid.amount_vehicle),
        fields.odometer_km,
        fields.period_from,
        fields.period_until,
        fields.warranty_until,
        fields.warranty_km,
        &fields.tags,
        fields.note,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Writes the fields and moves to the next version.
pub async fn update(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Write>,
    cost_id: Uuid,
    fields: &CostFields,
) -> Result<(), sqlx::Error> {
    let paid = fields.paid.as_ref();
    sqlx::query!(
        "UPDATE costs SET
             updated_by = $3, occurred_at = $4, local_date = $5, utc_offset_minutes = $6,
             category = $7, title = $8, vendor = $9, amount = $10, currency = $11, fx_rate = $12,
             fx_source = $13, fx_rate_date = $14, amount_vehicle = $15, odometer_km = $16,
             period_from = $17, period_until = $18, warranty_until = $19, warranty_km = $20,
             tags = $21, note = $22, version = version + 1
         WHERE id = $1 AND vehicle_id = $2 AND deleted_at IS NULL",
        cost_id,
        access.vehicle_id(),
        access.user_id(),
        fields.occurred_at,
        fields.local_date,
        fields.utc_offset_minutes,
        fields.category,
        fields.title,
        fields.vendor,
        paid.map(|paid| paid.amount),
        paid.map(|paid| paid.currency.as_str()),
        paid.map(|paid| paid.fx.rate),
        paid.map(|paid| paid.fx.source.as_str()),
        paid.and_then(|paid| paid.fx.rate_date),
        paid.map(|paid| paid.amount_vehicle),
        fields.odometer_km,
        fields.period_from,
        fields.period_until,
        fields.warranty_until,
        fields.warranty_km,
        &fields.tags,
        fields.note,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Soft delete. False when the vehicle has no such cost or it is deleted already.
pub async fn soft_delete(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Write>,
    cost_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE costs SET deleted_at = now(), updated_by = $3, version = version + 1
         WHERE id = $1 AND vehicle_id = $2 AND deleted_at IS NULL",
        cost_id,
        access.vehicle_id(),
        access.user_id(),
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Brings a deleted cost back. False when it is not deleted (any more).
pub async fn restore(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Write>,
    cost_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE costs SET deleted_at = NULL, updated_by = $3, version = version + 1
         WHERE id = $1 AND vehicle_id = $2 AND deleted_at IS NOT NULL",
        cost_id,
        access.vehicle_id(),
        access.user_id(),
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Where a cost of a batch stands.
#[derive(Debug, Clone, Copy)]
pub struct CostState {
    pub id: Uuid,
    pub version: i32,
    pub deleted: bool,
}

/// The vehicle's costs with these IDs, deleted ones included.
pub async fn states(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Write>,
    ids: &[Uuid],
) -> Result<Vec<CostState>, sqlx::Error> {
    sqlx::query_as!(
        CostState,
        r#"SELECT id, version, deleted_at IS NOT NULL AS "deleted!"
           FROM costs WHERE vehicle_id = $1 AND id = ANY($2)"#,
        access.vehicle_id(),
        ids,
    )
    .fetch_all(executor)
    .await
}
