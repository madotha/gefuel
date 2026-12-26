//! Reading for the exports: the stops and the costs of one vehicle as streams, row by row,
//! so an export holds a few rows in memory however many there are.
//!
//! Like [`super::vehicles::list_visible`] these functions take the signed-in
//! user's ID and join `vehicle_access` themselves: a vehicle the user cannot see
//! gives no rows. The caller runs them all in one `REPEATABLE READ` transaction,
//! so a whole export is one consistent snapshot.

use std::pin::Pin;

use rust_decimal::Decimal;
use sqlx::PgConnection;
use time::{Date, OffsetDateTime};
use tokio_stream::Stream;
use uuid::Uuid;

use crate::db::costs::Cost;

/// Every stored column of a stop that an export writes.
#[derive(Debug, Clone)]
pub struct ExportStop {
    pub id: Uuid,
    pub occurred_at: OffsetDateTime,
    pub local_date: Date,
    pub utc_offset_minutes: i16,
    pub odometer_km: Option<Decimal>,
    pub is_full: bool,
    pub missed_previous: bool,
    pub volume_l: Decimal,
    /// `total` or `unit`.
    pub price_entry: String,
    pub pump_total: Decimal,
    pub pump_price_per_l: Decimal,
    pub coupon_per_l: Option<Decimal>,
    /// `calculated` or `typed`.
    pub paid_entry: String,
    pub paid_total: Decimal,
    pub currency: String,
    pub fx_rate: Decimal,
    /// `same`, `ecb` or `manual`, as stored.
    pub fx_source: String,
    pub fx_rate_date: Option<Date>,
    pub paid_total_vehicle: Decimal,
    pub vehicle_currency: String,
    pub fuel_type: Option<String>,
    pub fuel_type_other: Option<String>,
    pub station_name: Option<String>,
    pub station_lat: Option<Decimal>,
    pub station_lon: Option<Decimal>,
    pub station_osm_id: Option<String>,
    pub tags: Vec<String>,
    pub note: Option<String>,
    pub trip_a_km: Option<Decimal>,
    pub trip_b_km: Option<Decimal>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// A stream of stops, read from the database as it is polled.
pub type StopStream<'e> = Pin<Box<dyn Stream<Item = Result<ExportStop, sqlx::Error>> + Send + 'e>>;

/// The stops of one vehicle that are not deleted, oldest first, for a user who
/// has a role for it; with `ids` only those.
pub fn stops<'e>(
    conn: &'e mut PgConnection,
    user_id: Uuid,
    vehicle_id: Uuid,
    ids: Option<&[Uuid]>,
) -> StopStream<'e> {
    sqlx::query_as!(
        ExportStop,
        r#"SELECT s.id, s.occurred_at, s.local_date, s.utc_offset_minutes, s.odometer_km,
                  s.is_full, s.missed_previous, s.volume_l, s.price_entry, s.pump_total,
                  s.pump_price_per_l, s.coupon_per_l, s.paid_entry, s.paid_total,
                  s.currency AS "currency!", s.fx_rate, s.fx_source, s.fx_rate_date,
                  s.paid_total_vehicle, c.currency AS "vehicle_currency!", s.fuel_type,
                  s.fuel_type_other, s.station_name, s.station_lat, s.station_lon,
                  s.station_osm_id, s.tags, s.note, s.trip_a_km, s.trip_b_km, s.created_at,
                  s.updated_at
           FROM fuel_stops s
           JOIN vehicles c ON c.id = s.vehicle_id
           JOIN vehicle_access a ON a.vehicle_id = s.vehicle_id AND a.user_id = $1
           WHERE s.vehicle_id = $2 AND s.deleted_at IS NULL
             AND ($3::uuid[] IS NULL OR s.id = ANY($3))
           ORDER BY s.occurred_at, s.id"#,
        user_id,
        vehicle_id,
        ids,
    )
    .fetch(conn)
}

/// How many stops [`stops`] gives for these IDs, in the same transaction.
pub async fn count(
    conn: &mut PgConnection,
    user_id: Uuid,
    vehicle_id: Uuid,
    ids: &[Uuid],
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!"
           FROM fuel_stops s
           JOIN vehicle_access a ON a.vehicle_id = s.vehicle_id AND a.user_id = $1
           WHERE s.vehicle_id = $2 AND s.deleted_at IS NULL AND s.id = ANY($3)"#,
        user_id,
        vehicle_id,
        ids,
    )
    .fetch_one(conn)
    .await
}

/// A stream of costs, read from the database as it is polled.
pub type CostStream<'e> = Pin<Box<dyn Stream<Item = Result<Cost, sqlx::Error>> + Send + 'e>>;

/// The costs of one vehicle that are not deleted, oldest first, for a user who has a role for it;
/// with `ids` only those.
pub fn costs<'e>(
    conn: &'e mut PgConnection,
    user_id: Uuid,
    vehicle_id: Uuid,
    ids: Option<&[Uuid]>,
) -> CostStream<'e> {
    sqlx::query_as!(
        Cost,
        r#"SELECT c.id, c.occurred_at, c.local_date, c.utc_offset_minutes, c.category, c.title,
                  c.vendor, c.amount, c.currency, c.fx_rate, c.fx_source, c.fx_rate_date,
                  c.amount_vehicle, v.currency AS "vehicle_currency!", c.odometer_km, c.period_from,
                  c.period_until, c.warranty_until, c.warranty_km, c.tags, c.note,
                  COALESCE(o.automatic AND pa.plan_id IS NOT NULL, false) AS "automatic!",
                  p.id AS "plan_id?", p.category AS "plan_category?", p.title AS plan_title, c.version,
                  c.created_at, c.updated_at
           FROM costs c
           JOIN vehicles v ON v.id = c.vehicle_id
           JOIN vehicle_access a ON a.vehicle_id = c.vehicle_id AND a.user_id = $1
           LEFT JOIN plan_completions o ON o.cost_id = c.id
           LEFT JOIN plan_access pa ON pa.plan_id = o.plan_id AND pa.user_id = $1
           LEFT JOIN plans p ON p.id = pa.plan_id AND p.deleted_at IS NULL
           WHERE c.vehicle_id = $2 AND c.deleted_at IS NULL
             AND ($3::uuid[] IS NULL OR c.id = ANY($3))
           ORDER BY c.occurred_at, c.id"#,
        user_id,
        vehicle_id,
        ids,
    )
    .fetch(conn)
}

/// How many costs [`costs`] gives for these IDs, in the same transaction.
pub async fn count_costs(
    conn: &mut PgConnection,
    user_id: Uuid,
    vehicle_id: Uuid,
    ids: &[Uuid],
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!"
           FROM costs c
           JOIN vehicle_access a ON a.vehicle_id = c.vehicle_id AND a.user_id = $1
           WHERE c.vehicle_id = $2 AND c.deleted_at IS NULL AND c.id = ANY($3)"#,
        user_id,
        vehicle_id,
        ids,
    )
    .fetch_one(conn)
    .await
}

/// The signed-in user's name and display name.
#[derive(Debug, Clone)]
pub struct BackupUser {
    pub username: String,
    pub display_name: String,
}

pub async fn user(
    conn: &mut PgConnection,
    user_id: Uuid,
) -> Result<Option<BackupUser>, sqlx::Error> {
    sqlx::query_as!(
        BackupUser,
        "SELECT username, display_name FROM users WHERE id = $1",
        user_id,
    )
    .fetch_optional(conn)
    .await
}
