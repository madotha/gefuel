//! `vehicles`, `vehicle_plates`, `vehicle_members` and the view `vehicle_access`.
//!
//! Everything about one vehicle takes a [`VehicleAccess`] (only the extractor makes
//! one), and child rows are always found by their ID *and* the vehicle's ID. The
//! functions that need no access proof work for the signed-in user only: the
//! user's own list, creating a vehicle (the creator is its owner), and whether the
//! user can see a vehicle.

use gefuel_calc::FullAtPurchase;
use rust_decimal::Decimal;
use sqlx::PgExecutor;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::access::vehicle::{Own, Requirement, VehicleAccess, VehicleRole};

/// The user's role for a vehicle, from `vehicle_access`; `None` when the user may not
/// see it (no role, or the vehicle is deleted or does not exist).
pub async fn role(
    executor: impl PgExecutor<'_>,
    vehicle_id: Uuid,
    user_id: Uuid,
) -> Result<Option<VehicleRole>, sqlx::Error> {
    let stored = sqlx::query_scalar!(
        r#"SELECT role AS "role!" FROM vehicle_access WHERE vehicle_id = $1 AND user_id = $2"#,
        vehicle_id,
        user_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(stored.as_deref().and_then(VehicleRole::parse))
}

/// A vehicle as one user sees it.
#[derive(Debug, Clone)]
pub struct Vehicle {
    pub id: Uuid,
    pub name: String,
    /// The column `vehicle_kind`, else `vehicle_type` (see the migration).
    pub vehicle_kind: String,
    pub fuel_type: String,
    pub fuel_type_other: Option<String>,
    pub tank_capacity_l: Option<Decimal>,
    pub currency: String,
    pub purchase_date: Option<Date>,
    pub purchase_odometer_km: Option<Decimal>,
    pub purchase_full_tank: bool,
    pub version: i32,
    /// The user's role: `owner`, `member` or `read_only`.
    pub role: String,
    pub owner_display_name: String,
    /// It has costs besides fuel that are not deleted, also while the instance or the user has them off.
    pub has_costs: bool,
    /// The user gets the reminders of the vehicle.
    pub reminders: bool,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// The editable fields of a vehicle, already checked.
#[derive(Debug, Clone)]
pub struct VehicleFields {
    pub name: String,
    /// The coarse type release 0.2.0 knows.
    pub vehicle_type: &'static str,
    /// The finer kind below it, if there is one.
    pub vehicle_kind: Option<&'static str>,
    pub fuel_type: &'static str,
    /// Only with the fuel type `other`.
    pub fuel_type_other: Option<String>,
    pub tank_capacity_l: Option<Decimal>,
    pub currency: String,
    pub purchase_date: Option<Date>,
    pub purchase_odometer_km: Option<Decimal>,
    /// The tank was full at purchase: with the reading a measuring point before the first stop.
    pub purchase_full_tank: bool,
}

/// The vehicles the user owns or is a member of, by name.
pub async fn list_visible(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<Vec<Vehicle>, sqlx::Error> {
    sqlx::query_as!(
        Vehicle,
        r#"SELECT c.id, c.name, COALESCE(c.vehicle_kind, c.vehicle_type) AS "vehicle_kind!",
                  c.fuel_type, c.fuel_type_other, c.tank_capacity_l, c.currency AS "currency!",
                  c.purchase_date, c.purchase_odometer_km, c.purchase_full_tank, c.version, a.role AS "role!",
                  o.display_name AS owner_display_name,
                  EXISTS (SELECT 1 FROM costs k WHERE k.vehicle_id = c.id AND k.deleted_at IS NULL) AS "has_costs!",
                  a.enabled AS "reminders!", c.created_at, c.updated_at
           FROM vehicle_reminders a
           JOIN vehicles c ON c.id = a.vehicle_id
           JOIN users o ON o.id = c.owner_id
           WHERE a.user_id = $1
           ORDER BY lower(c.name), c.id"#,
        user_id,
    )
    .fetch_all(executor)
    .await
}

/// The vehicle, as the user of `access` sees it. `None` when it was deleted since
/// the access was checked.
pub async fn get<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
) -> Result<Option<Vehicle>, sqlx::Error> {
    sqlx::query_as!(
        Vehicle,
        r#"SELECT c.id, c.name, COALESCE(c.vehicle_kind, c.vehicle_type) AS "vehicle_kind!",
                  c.fuel_type, c.fuel_type_other, c.tank_capacity_l, c.currency AS "currency!",
                  c.purchase_date, c.purchase_odometer_km, c.purchase_full_tank, c.version, a.role AS "role!",
                  o.display_name AS owner_display_name,
                  EXISTS (SELECT 1 FROM costs k WHERE k.vehicle_id = c.id AND k.deleted_at IS NULL) AS "has_costs!",
                  a.enabled AS "reminders!", c.created_at, c.updated_at
           FROM vehicle_reminders a
           JOIN vehicles c ON c.id = a.vehicle_id
           JOIN users o ON o.id = c.owner_id
           WHERE a.vehicle_id = $1 AND a.user_id = $2"#,
        access.vehicle_id(),
        access.user_id(),
    )
    .fetch_optional(executor)
    .await
}

/// The measuring point before the first stop: the vehicle was bought with a full tank and a known
/// reading. Everything that measures stretches needs it.
pub async fn full_at_purchase<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
) -> Result<Option<FullAtPurchase>, sqlx::Error> {
    sqlx::query_as!(
        FullAtPurchase,
        r#"SELECT purchase_date AS date, purchase_odometer_km AS "odometer_km!"
           FROM vehicles
           WHERE id = $1 AND purchase_full_tank AND purchase_odometer_km IS NOT NULL"#,
        access.vehicle_id(),
    )
    .fetch_optional(executor)
    .await
}

/// The currency the user sees first for a new vehicle: their own default, else the
/// instance's.
pub async fn default_currency(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<String, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT COALESCE(u.default_currency, s.default_currency) AS "currency!"
           FROM instance_settings s LEFT JOIN users u ON u.id = $1"#,
        user_id,
    )
    .fetch_one(executor)
    .await
}

/// The import that creates a vehicle, and the ID its request gives the vehicle.
#[derive(Debug, Clone, Copy)]
pub struct Imported {
    pub id: Uuid,
    pub import_id: Uuid,
}

/// A new vehicle owned by `owner_id`, as its owner sees it. `None`: the ID of `imported` is taken.
pub async fn create(
    executor: impl PgExecutor<'_>,
    owner_id: Uuid,
    fields: &VehicleFields,
    imported: Option<Imported>,
) -> Result<Option<Vehicle>, sqlx::Error> {
    sqlx::query_as!(
        Vehicle,
        r#"WITH c AS (
               INSERT INTO vehicles (owner_id, name, vehicle_type, vehicle_kind, fuel_type,
                                     fuel_type_other, tank_capacity_l, currency, purchase_date,
                                     purchase_odometer_km, purchase_full_tank, id, import_id)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, COALESCE($12, uuidv7()), $13)
               ON CONFLICT (id) DO NOTHING
               RETURNING *)
           SELECT c.id, c.name, COALESCE(c.vehicle_kind, c.vehicle_type) AS "vehicle_kind!",
                  c.fuel_type, c.fuel_type_other, c.tank_capacity_l, c.currency AS "currency!",
                  c.purchase_date, c.purchase_odometer_km, c.purchase_full_tank, c.version, 'owner' AS "role!",
                  o.display_name AS owner_display_name, false AS "has_costs!", true AS "reminders!", c.created_at, c.updated_at
           FROM c JOIN users o ON o.id = c.owner_id"#,
        owner_id,
        fields.name,
        fields.vehicle_type,
        fields.vehicle_kind,
        fields.fuel_type,
        fields.fuel_type_other,
        fields.tank_capacity_l,
        fields.currency,
        fields.purchase_date,
        fields.purchase_odometer_km,
        fields.purchase_full_tank,
        imported.map(|imported| imported.id),
        imported.map(|imported| imported.import_id),
    )
    .fetch_optional(executor)
    .await
}

/// Locks the vehicle's row until the transaction ends (an edit reads, checks and
/// writes it). False when the vehicle is gone (deleted, or no longer owned by the
/// user).
pub async fn lock_for_edit(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Own>,
) -> Result<bool, sqlx::Error> {
    let found = sqlx::query_scalar!(
        "SELECT id FROM vehicles WHERE id = $1 AND owner_id = $2 AND deleted_at IS NULL FOR UPDATE",
        access.vehicle_id(),
        access.user_id(),
    )
    .fetch_optional(executor)
    .await?;
    Ok(found.is_some())
}

/// How many fuel stops and costs the vehicle has, deleted ones included: until they are
/// purged they can be restored, and their stored exchange rates point to the
/// vehicle's currency. Call it after [`lock_for_edit`]: every write of one
/// locks the vehicle's row too, so the count holds until the transaction ends.
pub async fn entry_count(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Own>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT (SELECT count(*) FROM fuel_stops WHERE vehicle_id = $1)
                  + (SELECT count(*) FROM costs WHERE vehicle_id = $1) AS "count!""#,
        access.vehicle_id(),
    )
    .fetch_one(executor)
    .await
}

/// Writes the fields and moves to the next version.
pub async fn update(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Own>,
    fields: &VehicleFields,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE vehicles SET name = $3, vehicle_type = $4, vehicle_kind = $5, fuel_type = $6,
                             fuel_type_other = $7, tank_capacity_l = $8, currency = $9,
                             purchase_date = $10, purchase_odometer_km = $11,
                             purchase_full_tank = $12, version = version + 1
         WHERE id = $1 AND owner_id = $2 AND deleted_at IS NULL",
        access.vehicle_id(),
        access.user_id(),
        fields.name,
        fields.vehicle_type,
        fields.vehicle_kind,
        fields.fuel_type,
        fields.fuel_type_other,
        fields.tank_capacity_l,
        fields.currency,
        fields.purchase_date,
        fields.purchase_odometer_km,
        fields.purchase_full_tank,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Soft delete. The default vehicle of everyone who had this one is settled by a
/// trigger (see the migration). False when it was already gone.
pub async fn soft_delete(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Own>,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE vehicles SET deleted_at = now(), version = version + 1
         WHERE id = $1 AND owner_id = $2 AND deleted_at IS NULL",
        access.vehicle_id(),
        access.user_id(),
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Whose vehicle it is.
pub async fn owner<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT owner_id FROM vehicles WHERE id = $1 AND deleted_at IS NULL",
        access.vehicle_id(),
    )
    .fetch_optional(executor)
    .await
}

/// Ends the open invitations to a vehicle for good (when it is deleted or changes
/// owner). Returns how many.
pub async fn revoke_open_invitations(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Own>,
) -> Result<u64, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE invitations SET revoked_at = now()
         WHERE id IN (SELECT id FROM invitations
                      WHERE vehicle_id = $1 AND accepted_at IS NULL AND revoked_at IS NULL
                      ORDER BY id FOR UPDATE)",
        access.vehicle_id(),
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected())
}

/// Whether the user can see the vehicle (owner or member, not deleted), with the
/// vehicle's row shared until the transaction ends, so it cannot be deleted
/// before the transaction is done (choosing the default vehicle).
pub async fn visible_for_share(
    executor: impl PgExecutor<'_>,
    vehicle_id: Uuid,
    user_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let found = sqlx::query_scalar!(
        r#"SELECT c.id FROM vehicles c
           WHERE c.id = $1 AND c.deleted_at IS NULL
             AND (c.owner_id = $2
                  OR EXISTS (SELECT 1 FROM vehicle_members m WHERE m.vehicle_id = c.id AND m.user_id = $2))
           FOR SHARE"#,
        vehicle_id,
        user_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(found.is_some())
}

/// Applies the default-vehicle rule to one user (see `settle_default_vehicle` in the
/// migration): a visible default stays, otherwise the only visible vehicle, else
/// none. The triggers call it on every change of vehicles and memberships; code
/// that changes `users.default_vehicle_id` itself calls it afterwards.
pub async fn settle_default_vehicle(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!("SELECT settle_default_vehicle($1)", user_id)
        .execute(executor)
        .await?;
    Ok(())
}

/// One plate of a vehicle.
#[derive(Debug, Clone)]
pub struct Plate {
    pub id: Uuid,
    pub vehicle_id: Uuid,
    pub plate: String,
    pub note: Option<String>,
    pub position: i16,
}

/// The plates of one vehicle, in order.
pub async fn plates<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
) -> Result<Vec<Plate>, sqlx::Error> {
    sqlx::query_as!(
        Plate,
        "SELECT id, vehicle_id, plate, note, position FROM vehicle_plates
         WHERE vehicle_id = $1 ORDER BY position, id",
        access.vehicle_id(),
    )
    .fetch_all(executor)
    .await
}

/// The plates of every vehicle the user can see (for the list of vehicles).
pub async fn plates_of_visible(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<Vec<Plate>, sqlx::Error> {
    sqlx::query_as!(
        Plate,
        "SELECT p.id, p.vehicle_id, p.plate, p.note, p.position
         FROM vehicle_plates p JOIN vehicle_access a ON a.vehicle_id = p.vehicle_id
         WHERE a.user_id = $1
         ORDER BY p.vehicle_id, p.position, p.id",
        user_id,
    )
    .fetch_all(executor)
    .await
}

/// Locks the vehicle's plates (by locking the vehicle) and counts them.
pub async fn lock_plates(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Own>,
) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT (SELECT count(*) FROM vehicle_plates p WHERE p.vehicle_id = c.id) AS "count!"
           FROM vehicles c WHERE c.id = $1 AND c.owner_id = $2 AND c.deleted_at IS NULL
           FOR UPDATE"#,
        access.vehicle_id(),
        access.user_id(),
    )
    .fetch_optional(executor)
    .await
}

/// Adds a plate at the end. `None` when the vehicle already has this plate.
pub async fn add_plate(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Own>,
    plate: &str,
    note: Option<&str>,
) -> Result<Option<Plate>, sqlx::Error> {
    let added = sqlx::query_as!(
        Plate,
        r#"INSERT INTO vehicle_plates (vehicle_id, plate, note, position)
           VALUES ($1, $2, $3,
                   (SELECT COALESCE(max(position) + 1, 0) FROM vehicle_plates WHERE vehicle_id = $1))
           ON CONFLICT (vehicle_id, plate) DO NOTHING
           RETURNING id, vehicle_id, plate, note, position"#,
        access.vehicle_id(),
        plate,
        note,
    )
    .fetch_optional(executor)
    .await?;
    Ok(added)
}

/// Changes a plate's text and note. `Ok(None)`: no such plate on this vehicle;
/// `Err` with a unique violation: the vehicle has the new text already.
pub async fn update_plate(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Own>,
    plate_id: Uuid,
    plate: &str,
    note: Option<&str>,
) -> Result<Option<Plate>, sqlx::Error> {
    sqlx::query_as!(
        Plate,
        "UPDATE vehicle_plates SET plate = $3, note = $4
         WHERE id = $1 AND vehicle_id = $2
         RETURNING id, vehicle_id, plate, note, position",
        plate_id,
        access.vehicle_id(),
        plate,
        note,
    )
    .fetch_optional(executor)
    .await
}

/// Writes the order of the vehicle's plates: `ids[i]` gets position `i`. IDs of
/// other vehicles are not touched.
pub async fn set_plate_order(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Own>,
    ids: &[Uuid],
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE vehicle_plates p SET position = o.position - 1
         FROM unnest($2::uuid[]) WITH ORDINALITY AS o(id, position)
         WHERE p.id = o.id AND p.vehicle_id = $1 AND p.position <> o.position - 1",
        access.vehicle_id(),
        ids,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Removes a plate. False when the vehicle has no such plate.
pub async fn delete_plate(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Own>,
    plate_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "DELETE FROM vehicle_plates WHERE id = $1 AND vehicle_id = $2",
        plate_id,
        access.vehicle_id(),
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}
