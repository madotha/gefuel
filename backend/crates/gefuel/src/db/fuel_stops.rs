//! `fuel_stops`: the fuel stops of one vehicle.
//!
//! Like all vehicle data: every function takes a [`VehicleAccess`], and a stop is
//! always found by its ID *and* the vehicle's ID. The one exception is
//! [`existing`], which looks for an ID in the whole table and tells only
//! whether it is the user's own stop of this vehicle.
//!
//! Every write first locks the vehicle's row ([`lock_vehicle`]): the odometer order
//! and the currency lock depend on more than one row.

use gefuel_calc::ConsumptionStop;
use rust_decimal::Decimal;
use sqlx::{PgConnection, PgExecutor};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::{
    access::vehicle::{Archived, Requirement, VehicleAccess, VehicleRole, Write},
    stations::StationStop,
};

/// What the calculations need of a stop.
pub type TimelineStop = ConsumptionStop<Uuid>;

/// A stored stop. Decimals have the scale of their column.
#[derive(Debug, Clone)]
pub struct FuelStop {
    pub id: Uuid,
    pub occurred_at: OffsetDateTime,
    pub local_date: Date,
    pub utc_offset_minutes: i16,
    pub odometer_km: Option<Decimal>,
    pub trip_a_km: Option<Decimal>,
    pub trip_b_km: Option<Decimal>,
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
    /// `same`, `ecb` or `manual`.
    pub fx_source: String,
    pub fx_rate_date: Option<Date>,
    pub paid_total_vehicle: Decimal,
    /// The vehicle's currency (the one of `paid_total_vehicle`).
    pub vehicle_currency: String,
    pub fuel_type: Option<String>,
    pub fuel_type_other: Option<String>,
    pub station_name: Option<String>,
    pub station_lat: Option<Decimal>,
    pub station_lon: Option<Decimal>,
    pub station_osm_id: Option<String>,
    pub tags: Vec<String>,
    pub note: Option<String>,
    pub version: i32,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// Everything a create or an edit writes, checked and calculated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopFields {
    pub occurred_at: OffsetDateTime,
    pub local_date: Date,
    pub utc_offset_minutes: i16,
    pub odometer_km: Option<Decimal>,
    pub trip_a_km: Option<Decimal>,
    pub trip_b_km: Option<Decimal>,
    pub is_full: bool,
    pub missed_previous: bool,
    pub volume_l: Decimal,
    pub price_entry: &'static str,
    pub pump_total: Decimal,
    pub pump_price_per_l: Decimal,
    pub coupon_per_l: Option<Decimal>,
    pub paid_entry: &'static str,
    pub paid_total: Decimal,
    pub currency: String,
    pub fx_rate: Decimal,
    pub fx_source: &'static str,
    pub fx_rate_date: Option<Date>,
    pub paid_total_vehicle: Decimal,
    pub fuel_type: Option<&'static str>,
    /// Only with the fuel type `other`.
    pub fuel_type_other: Option<String>,
    pub station_name: Option<String>,
    pub station_lat: Option<Decimal>,
    pub station_lon: Option<Decimal>,
    pub station_osm_id: Option<String>,
    pub tags: Vec<String>,
    pub note: Option<String>,
}

fn archived(on: Option<Date>, at: Option<OffsetDateTime>) -> Option<Archived> {
    on.zip(at).map(|(on, at)| Archived { on, at })
}

/// Since when the vehicle is archived, without a lock: for what is only a first look.
pub async fn archive_state<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
) -> Result<Option<Archived>, sqlx::Error> {
    let vehicle = sqlx::query!(
        "SELECT archived_on, archived_at FROM vehicles WHERE id = $1",
        access.vehicle_id(),
    )
    .fetch_optional(executor)
    .await?;
    Ok(vehicle.and_then(|vehicle| archived(vehicle.archived_on, vehicle.archived_at)))
}

/// A vehicle whose row is locked, as it is now.
#[derive(Debug, Clone)]
pub struct Locked {
    pub currency: String,
    pub role: VehicleRole,
    /// `None`: in use.
    pub archived: Option<Archived>,
}

/// Locks the vehicle's row until the transaction ends. `None` when the vehicle is gone or the user may
/// no longer see it.
///
/// The role is read by a second statement, after the lock was granted: a
/// statement that waited for the lock still sees the memberships of before
/// the wait, and a removal or a role change that held it would be missed.
pub async fn lock_vehicle<R: Requirement>(
    conn: &mut PgConnection,
    access: &VehicleAccess<R>,
) -> Result<Option<Locked>, sqlx::Error> {
    let vehicle = sqlx::query!(
        r#"SELECT currency AS "currency!", archived_on, archived_at FROM vehicles
           WHERE id = $1 AND deleted_at IS NULL FOR UPDATE"#,
        access.vehicle_id(),
    )
    .fetch_optional(&mut *conn)
    .await?;
    let Some(vehicle) = vehicle else {
        return Ok(None);
    };
    let role = super::vehicles::role(conn, access.vehicle_id(), access.user_id()).await?;
    Ok(role.map(|role| Locked {
        currency: vehicle.currency,
        role,
        archived: archived(vehicle.archived_on, vehicle.archived_at),
    }))
}

/// The vehicle's stops (not deleted) as the calculations need them, in no
/// particular order.
pub async fn timeline<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
) -> Result<Vec<TimelineStop>, sqlx::Error> {
    sqlx::query_as!(
        TimelineStop,
        "SELECT id, occurred_at, local_date, odometer_km, is_full, missed_previous, volume_l,
                paid_total_vehicle
         FROM fuel_stops WHERE vehicle_id = $1 AND deleted_at IS NULL",
        access.vehicle_id(),
    )
    .fetch_all(executor)
    .await
}

/// The vehicle's currency; `None` when the vehicle is gone.
pub async fn vehicle_currency<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT currency AS "currency!" FROM vehicles WHERE id = $1 AND deleted_at IS NULL"#,
        access.vehicle_id(),
    )
    .fetch_optional(executor)
    .await
}

/// What the summary shows of a stop besides its [`TimelineStop`].
#[derive(Debug, Clone)]
pub struct StopFacts {
    pub id: Uuid,
    pub utc_offset_minutes: i16,
    pub currency: String,
    pub pump_price_per_l: Decimal,
    pub coupon_per_l: Option<Decimal>,
}

/// The facts of the vehicle's stops (not deleted), in no particular order.
pub async fn facts<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
) -> Result<Vec<StopFacts>, sqlx::Error> {
    sqlx::query_as!(
        StopFacts,
        r#"SELECT id, utc_offset_minutes, currency AS "currency!", pump_price_per_l, coupon_per_l
           FROM fuel_stops WHERE vehicle_id = $1 AND deleted_at IS NULL"#,
        access.vehicle_id(),
    )
    .fetch_all(executor)
    .await
}

/// What the statistic of the prices needs of a stop.
#[derive(Debug, Clone)]
pub struct PricedStop {
    pub id: Uuid,
    pub occurred_at: OffsetDateTime,
    pub local_date: Date,
    pub odometer_km: Option<Decimal>,
    pub volume_l: Decimal,
    pub pump_price_per_l: Decimal,
    pub paid_total: Decimal,
    /// Of the stop: the two amounts above are in it.
    pub currency: String,
    pub fuel_type: Option<String>,
    pub fuel_type_other: Option<String>,
    pub station_name: Option<String>,
}

/// The prices of the vehicle's stops (not deleted), in no particular order.
pub async fn priced<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
) -> Result<Vec<PricedStop>, sqlx::Error> {
    sqlx::query_as!(
        PricedStop,
        r#"SELECT id, occurred_at, local_date, odometer_km, volume_l, pump_price_per_l, paid_total,
                  currency AS "currency!", fuel_type, fuel_type_other, station_name
           FROM fuel_stops WHERE vehicle_id = $1 AND deleted_at IS NULL"#,
        access.vehicle_id(),
    )
    .fetch_all(executor)
    .await
}

/// What the statistic of the savings needs of a stop.
#[derive(Debug, Clone)]
pub struct PaidStop {
    pub id: Uuid,
    pub occurred_at: OffsetDateTime,
    pub local_date: Date,
    pub odometer_km: Option<Decimal>,
    pub volume_l: Decimal,
    pub pump_total: Decimal,
    pub coupon_per_l: Option<Decimal>,
    pub paid_total: Decimal,
    /// Of the stop: the three amounts above are in it.
    pub currency: String,
    /// The vehicle's currency per 1 unit of `currency`.
    pub fx_rate: Decimal,
    pub paid_total_vehicle: Decimal,
}

/// What was asked and what was paid at the vehicle's stops (not deleted), in no particular order.
pub async fn paid<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
) -> Result<Vec<PaidStop>, sqlx::Error> {
    sqlx::query_as!(
        PaidStop,
        r#"SELECT id, occurred_at, local_date, odometer_km, volume_l, pump_total, coupon_per_l,
                  paid_total, currency AS "currency!", fx_rate, paid_total_vehicle
           FROM fuel_stops WHERE vehicle_id = $1 AND deleted_at IS NULL"#,
        access.vehicle_id(),
    )
    .fetch_all(executor)
    .await
}

/// The stops of the vehicle (not deleted) that name a station, for the list of stations.
pub async fn station_stops<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
    deleted_too: Option<Uuid>,
) -> Result<Vec<StationStop>, sqlx::Error> {
    sqlx::query_as!(
        StationStop,
        r#"SELECT id, station_name AS "name!", occurred_at, local_date, station_lat AS lat,
                  station_lon AS lon, station_osm_id AS osm_id, pump_price_per_l, currency,
                  fuel_type, fuel_type_other, volume_l, paid_total_vehicle
           FROM fuel_stops
           WHERE vehicle_id = $1 AND (deleted_at IS NULL OR id = $2) AND station_name IS NOT NULL"#,
        access.vehicle_id(),
        deleted_too,
    )
    .fetch_all(executor)
    .await
}

/// The IDs of the vehicle's stops (not deleted) with `text` in the station name, the note or
/// a tag, in no particular order. Compared like names (see `name_search_key`): accents,
/// case and the number of spaces do not matter, every other character stands for itself.
/// A text of nothing but accents is found nowhere.
pub async fn matching_ids<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
    text: &str,
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT s.id FROM fuel_stops s, name_search_key($2) AS k(key)
         WHERE s.vehicle_id = $1 AND s.deleted_at IS NULL AND k.key <> ''
           AND (strpos(name_search_key(s.station_name), k.key) > 0
                OR strpos(name_search_key(s.note), k.key) > 0
                OR EXISTS (SELECT 1 FROM unnest(s.tags) AS t(tag)
                           WHERE strpos(name_search_key(t.tag), k.key) > 0))",
        access.vehicle_id(),
        text,
    )
    .fetch_all(executor)
    .await
}

/// One stop of the vehicle for the position in the list, also when it was deleted
/// since (a page's cursor must keep working).
pub async fn cursor<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
    stop_id: Uuid,
) -> Result<Option<TimelineStop>, sqlx::Error> {
    sqlx::query_as!(
        TimelineStop,
        "SELECT id, occurred_at, local_date, odometer_km, is_full, missed_previous, volume_l,
                paid_total_vehicle
         FROM fuel_stops WHERE id = $1 AND vehicle_id = $2",
        stop_id,
        access.vehicle_id(),
    )
    .fetch_optional(executor)
    .await
}

/// The stops of the vehicle with these IDs, in no particular order. IDs of other
/// vehicles and of deleted stops are left out.
pub async fn by_ids<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
    ids: &[Uuid],
) -> Result<Vec<FuelStop>, sqlx::Error> {
    sqlx::query_as!(
        FuelStop,
        r#"SELECT s.id, s.occurred_at, s.local_date, s.utc_offset_minutes, s.odometer_km, s.is_full,
                  s.missed_previous, s.volume_l, s.price_entry, s.pump_total, s.pump_price_per_l,
                  s.coupon_per_l, s.paid_entry, s.paid_total, s.currency AS "currency!", s.fx_rate,
                  s.fx_source, s.fx_rate_date, s.paid_total_vehicle, c.currency AS "vehicle_currency!",
                  s.fuel_type, s.fuel_type_other, s.station_name, s.station_lat, s.station_lon,
                  s.station_osm_id,
                  s.tags, s.note, s.trip_a_km, s.trip_b_km, s.version, s.created_at,
                  s.updated_at
           FROM fuel_stops s JOIN vehicles c ON c.id = s.vehicle_id
           WHERE s.id = ANY($1) AND s.vehicle_id = $2 AND s.deleted_at IS NULL"#,
        ids,
        access.vehicle_id(),
    )
    .fetch_all(executor)
    .await
}

/// One stop of the vehicle; `None` when the vehicle has no such stop or it is deleted.
pub async fn get<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
    stop_id: Uuid,
) -> Result<Option<FuelStop>, sqlx::Error> {
    Ok(by_ids(executor, access, &[stop_id]).await?.pop())
}

/// What a create finds under its ID.
#[derive(Debug, Clone)]
pub struct Existing {
    /// Created by this user on this vehicle. Otherwise nothing else about the
    /// stop may be told.
    pub own: bool,
    pub deleted: bool,
    pub create_hash: Option<Vec<u8>>,
}

/// Looks for a stop ID in the whole table (IDs are unique across vehicles).
pub async fn existing<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
    stop_id: Uuid,
) -> Result<Option<Existing>, sqlx::Error> {
    sqlx::query_as!(
        Existing,
        r#"SELECT (vehicle_id = $2 AND created_by IS NOT DISTINCT FROM $3) AS "own!",
                  deleted_at IS NOT NULL AS "deleted!", create_hash
           FROM fuel_stops WHERE id = $1"#,
        stop_id,
        access.vehicle_id(),
        access.user_id(),
    )
    .fetch_optional(executor)
    .await
}

/// How a stop comes to the server.
#[derive(Debug, Clone, Copy)]
pub enum Origin<'a> {
    /// Sent alone, with the hash that recognises a repeat.
    Typed(&'a [u8]),
    /// One of an import, whose ID recognises the repeat.
    Import(Uuid),
}

/// Inserts a stop. False when the ID is taken; a concurrent create with the
/// same ID (on another vehicle) is waited for.
pub async fn create(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Write>,
    stop_id: Uuid,
    origin: Origin<'_>,
    fields: &StopFields,
) -> Result<bool, sqlx::Error> {
    let (create_hash, import_id) = match origin {
        Origin::Typed(hash) => (Some(hash), None),
        Origin::Import(id) => (None, Some(id)),
    };
    let done = sqlx::query!(
        "INSERT INTO fuel_stops (
             id, vehicle_id, create_hash, created_by, updated_by, occurred_at, local_date,
             utc_offset_minutes, odometer_km, is_full, missed_previous, volume_l, price_entry,
             pump_total, pump_price_per_l, coupon_per_l, paid_entry, paid_total, currency, fx_rate,
             fx_source, fx_rate_date, paid_total_vehicle, fuel_type, fuel_type_other, station_name,
             station_lat, station_lon, tags, note, trip_a_km, trip_b_km, station_osm_id,
             import_id)
         VALUES ($1, $2, $3, $4, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17,
                 $18, $19, $20, $21, $22, $23, $24, $25, $26, $27, $28, $29, $30, $31, $32, $33)
         ON CONFLICT (id) DO NOTHING",
        stop_id,
        access.vehicle_id(),
        create_hash,
        access.user_id(),
        fields.occurred_at,
        fields.local_date,
        fields.utc_offset_minutes,
        fields.odometer_km,
        fields.is_full,
        fields.missed_previous,
        fields.volume_l,
        fields.price_entry,
        fields.pump_total,
        fields.pump_price_per_l,
        fields.coupon_per_l,
        fields.paid_entry,
        fields.paid_total,
        fields.currency,
        fields.fx_rate,
        fields.fx_source,
        fields.fx_rate_date,
        fields.paid_total_vehicle,
        fields.fuel_type,
        fields.fuel_type_other,
        fields.station_name,
        fields.station_lat,
        fields.station_lon,
        &fields.tags,
        fields.note,
        fields.trip_a_km,
        fields.trip_b_km,
        fields.station_osm_id,
        import_id,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Writes the fields and moves to the next version.
pub async fn update(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Write>,
    stop_id: Uuid,
    fields: &StopFields,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE fuel_stops SET
             updated_by = $3, occurred_at = $4, local_date = $5, utc_offset_minutes = $6,
             odometer_km = $7, is_full = $8, missed_previous = $9, volume_l = $10,
             price_entry = $11, pump_total = $12, pump_price_per_l = $13, coupon_per_l = $14,
             paid_entry = $15, paid_total = $16, currency = $17, fx_rate = $18, fx_source = $19,
             fx_rate_date = $20, paid_total_vehicle = $21, fuel_type = $22, fuel_type_other = $23,
             station_name = $24, station_lat = $25, station_lon = $26, tags = $27, note = $28,
             trip_a_km = $29, trip_b_km = $30, station_osm_id = $31,
             version = version + 1
         WHERE id = $1 AND vehicle_id = $2 AND deleted_at IS NULL",
        stop_id,
        access.vehicle_id(),
        access.user_id(),
        fields.occurred_at,
        fields.local_date,
        fields.utc_offset_minutes,
        fields.odometer_km,
        fields.is_full,
        fields.missed_previous,
        fields.volume_l,
        fields.price_entry,
        fields.pump_total,
        fields.pump_price_per_l,
        fields.coupon_per_l,
        fields.paid_entry,
        fields.paid_total,
        fields.currency,
        fields.fx_rate,
        fields.fx_source,
        fields.fx_rate_date,
        fields.paid_total_vehicle,
        fields.fuel_type,
        fields.fuel_type_other,
        fields.station_name,
        fields.station_lat,
        fields.station_lon,
        &fields.tags,
        fields.note,
        fields.trip_a_km,
        fields.trip_b_km,
        fields.station_osm_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Soft delete. False when the vehicle has no such stop or it is deleted already.
pub async fn soft_delete(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Write>,
    stop_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE fuel_stops SET deleted_at = now(), updated_by = $3, version = version + 1
         WHERE id = $1 AND vehicle_id = $2 AND deleted_at IS NULL",
        stop_id,
        access.vehicle_id(),
        access.user_id(),
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Sets or takes back the mark "a stop before this one is missing" along with a deletion or a
/// restore. The vehicle's row must be locked and the version checked.
pub async fn set_missed_previous(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Write>,
    stop_id: Uuid,
    missed: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE fuel_stops SET missed_previous = $4, updated_by = $3, version = version + 1
         WHERE id = $1 AND vehicle_id = $2 AND deleted_at IS NULL",
        stop_id,
        access.vehicle_id(),
        access.user_id(),
        missed,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// The marked stops that were last changed at this time or later, with the time.
///
/// All rows of a deletion were written in one transaction, so the `updated_at` (set by the
/// trigger) of a stop that it marked is exactly the others' `deleted_at`. Any change since then
/// moves it, and the mark stays: it is the user's now.
pub async fn marked_since(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Write>,
    time: OffsetDateTime,
) -> Result<Vec<(Uuid, OffsetDateTime)>, sqlx::Error> {
    let rows = sqlx::query!(
        "SELECT id, updated_at FROM fuel_stops
         WHERE vehicle_id = $1 AND deleted_at IS NULL AND missed_previous AND updated_at >= $2",
        access.vehicle_id(),
        time,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.id, row.updated_at))
        .collect())
}

/// A stop that is deleted but not purged yet.
#[derive(Debug, Clone)]
pub struct DeletedStop {
    pub stop: TimelineStop,
    pub version: i32,
    /// The time of the transaction that deleted it, the same for all stops deleted together.
    pub deleted_at: OffsetDateTime,
}

/// The vehicle's deleted stops with one of these IDs, in no particular order.
pub async fn deleted(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Write>,
    ids: &[Uuid],
) -> Result<Vec<DeletedStop>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"SELECT id, occurred_at, local_date, odometer_km, is_full, missed_previous, volume_l,
                  paid_total_vehicle, version, deleted_at AS "deleted_at!"
           FROM fuel_stops
           WHERE vehicle_id = $1 AND deleted_at IS NOT NULL AND id = ANY($2)"#,
        access.vehicle_id(),
        ids,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| DeletedStop {
            stop: TimelineStop {
                id: row.id,
                occurred_at: row.occurred_at,
                local_date: row.local_date,
                odometer_km: row.odometer_km,
                is_full: row.is_full,
                missed_previous: row.missed_previous,
                volume_l: row.volume_l,
                paid_total_vehicle: row.paid_total_vehicle,
            },
            version: row.version,
            deleted_at: row.deleted_at,
        })
        .collect())
}

/// The vehicle's stops that were deleted at this time or later, in no particular order.
pub async fn deleted_since(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Write>,
    time: OffsetDateTime,
) -> Result<Vec<DeletedStop>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"SELECT id, occurred_at, local_date, odometer_km, is_full, missed_previous, volume_l,
                  paid_total_vehicle, version, deleted_at AS "deleted_at!"
           FROM fuel_stops
           WHERE vehicle_id = $1 AND deleted_at >= $2"#,
        access.vehicle_id(),
        time,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| DeletedStop {
            stop: TimelineStop {
                id: row.id,
                occurred_at: row.occurred_at,
                local_date: row.local_date,
                odometer_km: row.odometer_km,
                is_full: row.is_full,
                missed_previous: row.missed_previous,
                volume_l: row.volume_l,
                paid_total_vehicle: row.paid_total_vehicle,
            },
            version: row.version,
            deleted_at: row.deleted_at,
        })
        .collect())
}

/// Makes these deleted stops part of the deletion at `deleted_at`, so that its marks stand for
/// them too. Not a new version: the undo of their own deletion still finds them.
pub async fn join_deletion(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Write>,
    ids: &[Uuid],
    deleted_at: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE fuel_stops SET deleted_at = $3
         WHERE vehicle_id = $1 AND id = ANY($2) AND deleted_at IS NOT NULL",
        access.vehicle_id(),
        ids,
        deleted_at,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// The versions of the vehicle's stops with these IDs, deleted ones included.
pub async fn versions(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Write>,
    ids: &[Uuid],
) -> Result<Vec<(Uuid, i32)>, sqlx::Error> {
    let rows = sqlx::query!(
        "SELECT id, version FROM fuel_stops WHERE vehicle_id = $1 AND id = ANY($2)",
        access.vehicle_id(),
        ids,
    )
    .fetch_all(executor)
    .await?;
    Ok(rows.into_iter().map(|row| (row.id, row.version)).collect())
}

/// Brings a deleted stop back. False when it is not deleted (any more).
pub async fn restore(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Write>,
    stop_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE fuel_stops SET deleted_at = NULL, updated_by = $3, version = version + 1
         WHERE id = $1 AND vehicle_id = $2 AND deleted_at IS NOT NULL",
        stop_id,
        access.vehicle_id(),
        access.user_id(),
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}
