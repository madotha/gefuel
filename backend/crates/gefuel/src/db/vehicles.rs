//! `vehicles`, `vehicle_plates`, `vehicle_members` and the view `vehicle_access`.
//!
//! Everything about one vehicle takes a [`VehicleAccess`] (only the extractor makes
//! one), and child rows are always found by their ID *and* the vehicle's ID. The
//! functions that need no access proof work for the signed-in user only: the
//! user's own list, creating a vehicle (the creator is its owner), and whether the
//! user can see a vehicle.

use gefuel_calc::FullAtPurchase;
use rust_decimal::Decimal;
use sqlx::{PgConnection, PgExecutor};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::access::vehicle::{Own, OwnerOnly, Read, Requirement, VehicleAccess, VehicleRole};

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

/// The user's role as [`role`] gives it, and whether the vehicle is archived.
pub async fn standing(
    executor: impl PgExecutor<'_>,
    vehicle_id: Uuid,
    user_id: Uuid,
) -> Result<Option<(VehicleRole, bool)>, sqlx::Error> {
    let stored = sqlx::query!(
        r#"SELECT role AS "role!", archived AS "archived!"
           FROM vehicle_access WHERE vehicle_id = $1 AND user_id = $2"#,
        vehicle_id,
        user_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(stored.and_then(|row| Some((VehicleRole::parse(&row.role)?, row.archived))))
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
    /// The user's own tiles for this vehicle, as stored (JSON, see `crate::board`). `None`: the common choice counts.
    pub board: Option<String>,
    /// Of the photo; `None`: there is none, or photos are off.
    pub photo_version: Option<Uuid>,
    /// `None`: in use, and so are the three below.
    pub archived_on: Option<Date>,
    /// `sold`, `scrapped` or `other`.
    pub archive_reason: Option<String>,
    pub archive_odometer_km: Option<Decimal>,
    /// In the vehicle's currency; only with `sold`.
    pub sale_price: Option<Decimal>,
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
                  a.enabled AS "reminders!",
                  (SELECT b.board::text FROM vehicle_boards b
                   WHERE b.vehicle_id = a.vehicle_id AND b.user_id = a.user_id) AS board,
                  (SELECT p.version FROM vehicle_photos p, instance_settings s
                   WHERE p.vehicle_id = c.id AND s.photos_enabled) AS photo_version,
                  c.archived_on, c.archive_reason, c.archive_odometer_km,
                  c.sale_price, c.created_at, c.updated_at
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
                  a.enabled AS "reminders!",
                  (SELECT b.board::text FROM vehicle_boards b
                   WHERE b.vehicle_id = a.vehicle_id AND b.user_id = a.user_id) AS board,
                  (SELECT p.version FROM vehicle_photos p, instance_settings s
                   WHERE p.vehicle_id = c.id AND s.photos_enabled) AS photo_version,
                  c.archived_on, c.archive_reason, c.archive_odometer_km,
                  c.sale_price, c.created_at, c.updated_at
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

/// The user's own tiles for this vehicle, always as a whole. `None`: the common choice counts again. The vehicle is
/// locked and the user still sees it.
pub async fn set_board(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Read>,
    board: Option<&str>,
) -> Result<(), sqlx::Error> {
    let (vehicle_id, user_id) = (access.vehicle_id(), access.user_id());
    if let Some(board) = board {
        sqlx::query!(
            "INSERT INTO vehicle_boards (vehicle_id, user_id, board) VALUES ($1, $2, $3::text::jsonb)
             ON CONFLICT (vehicle_id, user_id) DO UPDATE SET board = EXCLUDED.board",
            vehicle_id,
            user_id,
            board,
        )
        .execute(executor)
        .await?;
    } else {
        sqlx::query!(
            "DELETE FROM vehicle_boards WHERE vehicle_id = $1 AND user_id = $2",
            vehicle_id,
            user_id,
        )
        .execute(executor)
        .await?;
    }
    Ok(())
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
                  o.display_name AS owner_display_name, false AS "has_costs!", true AS "reminders!",
                  NULL::text AS board, NULL::uuid AS photo_version, c.archived_on, c.archive_reason, c.archive_odometer_km, c.sale_price, c.created_at,
                  c.updated_at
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
/// writes it) and tells whether it is archived. `None` when the vehicle is gone (deleted,
/// or no longer owned by the user). Call [`VehicleAccess::lock`], which also decides.
pub async fn lock_for_edit(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<impl OwnerOnly>,
) -> Result<Option<bool>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT archived_on IS NOT NULL AS "archived!" FROM vehicles
           WHERE id = $1 AND owner_id = $2 AND deleted_at IS NULL FOR UPDATE"#,
        access.vehicle_id(),
        access.user_id(),
    )
    .fetch_optional(executor)
    .await
}

/// How many fuel stops and costs the vehicle has, deleted ones included: until they are
/// purged they can be restored, and their stored exchange rates point to the
/// vehicle's currency. Call it after [`VehicleAccess::lock`]: every write of one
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

/// What is kept of a vehicle that is archived, checked.
#[derive(Debug, Clone)]
pub struct Archive {
    pub on: Date,
    pub reason: &'static str,
    pub odometer_km: Option<Decimal>,
    pub sale_price: Option<Decimal>,
}

/// Puts the vehicle into the archive. Default vehicles are settled by a trigger; who had this one is noted
/// ([`give_back_defaults`]). The people are locked.
pub async fn archive(
    conn: &mut PgConnection,
    access: &VehicleAccess<impl OwnerOnly>,
    archive: &Archive,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "DELETE FROM archived_defaults WHERE vehicle_id = $1",
        access.vehicle_id()
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "INSERT INTO archived_defaults (vehicle_id, user_id)
         SELECT $1, id FROM users WHERE default_vehicle_id = $1",
        access.vehicle_id(),
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "UPDATE vehicles SET archived_on = $3, archived_at = now(), archive_reason = $4,
                             archive_odometer_km = $5, sale_price = $6, version = version + 1
         WHERE id = $1 AND owner_id = $2 AND deleted_at IS NULL",
        access.vehicle_id(),
        access.user_id(),
        archive.on,
        archive.reason,
        archive.odometer_km,
        archive.sale_price,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "UPDATE archived_defaults d SET instead = u.default_vehicle_id
         FROM users u WHERE u.id = d.user_id AND d.vehicle_id = $1",
        access.vehicle_id(),
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The vehicle is out of the archive again. `soon`: whoever had it as default vehicle has it again, unless they
/// chose another one meanwhile or do not see it any more. The people are locked.
pub async fn give_back_defaults(
    conn: &mut PgConnection,
    access: &VehicleAccess<impl OwnerOnly>,
    soon: bool,
) -> Result<(), sqlx::Error> {
    if soon {
        sqlx::query!(
            "UPDATE users u SET default_vehicle_id = d.vehicle_id
             FROM archived_defaults d
             JOIN vehicle_access a ON a.vehicle_id = d.vehicle_id AND a.user_id = d.user_id
             WHERE d.vehicle_id = $1 AND u.id = d.user_id
               AND u.default_vehicle_id IS NOT DISTINCT FROM d.instead",
            access.vehicle_id(),
        )
        .execute(&mut *conn)
        .await?;
    }
    sqlx::query!(
        "DELETE FROM archived_defaults WHERE vehicle_id = $1",
        access.vehicle_id()
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// Takes the vehicle out of the archive; what was typed then goes. Call `reminders::reactivate`, which
/// also takes care of the plans.
pub async fn unarchive(executor: impl PgExecutor<'_>, vehicle_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE vehicles SET archived_on = NULL, archived_at = NULL, archive_reason = NULL,
                             archive_odometer_km = NULL, sale_price = NULL, version = version + 1
         WHERE id = $1",
        vehicle_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// How far the fuel stops go that are not deleted.
#[derive(Debug, Clone)]
pub struct StopsUntil {
    /// The day of the newest, as entered.
    pub date: Option<Date>,
    /// The highest reading.
    pub odometer_km: Option<Decimal>,
}

pub async fn stops_until(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<impl OwnerOnly>,
) -> Result<StopsUntil, sqlx::Error> {
    sqlx::query_as!(
        StopsUntil,
        "SELECT max(local_date) AS date, max(odometer_km) AS odometer_km
         FROM fuel_stops WHERE vehicle_id = $1 AND deleted_at IS NULL",
        access.vehicle_id(),
    )
    .fetch_one(executor)
    .await
}

/// Soft delete. The default vehicle of everyone who had this one is settled by a
/// trigger (see the migration). False when it was already gone.
pub async fn soft_delete(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<impl OwnerOnly>,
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
    access: &VehicleAccess<impl OwnerOnly>,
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

/// Whether the vehicle can be the user's default: they see it (owner or member, not deleted) and it is
/// not archived. The vehicle's row is shared until the transaction ends, so that stays so until then.
pub async fn can_be_default(
    executor: impl PgExecutor<'_>,
    vehicle_id: Uuid,
    user_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let found = sqlx::query_scalar!(
        r#"SELECT c.id FROM vehicles c
           WHERE c.id = $1 AND c.deleted_at IS NULL AND c.archived_on IS NULL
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
/// none; archived ones do not count. The triggers call it on every change of vehicles and memberships; code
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

/// How many plates the vehicle has. Every change of them locks the vehicle first.
pub async fn count_plates(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Own>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM vehicle_plates WHERE vehicle_id = $1"#,
        access.vehicle_id(),
    )
    .fetch_one(executor)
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

/// The photo: its version and the JPEG. `None` as well while photos are off.
pub async fn photo(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Read>,
) -> Result<Option<(Uuid, Vec<u8>)>, sqlx::Error> {
    let row = sqlx::query!(
        "SELECT p.version, p.picture FROM vehicle_photos p, instance_settings s
         WHERE p.vehicle_id = $1 AND s.photos_enabled",
        access.vehicle_id(),
    )
    .fetch_optional(executor)
    .await?;
    Ok(row.map(|row| (row.version, row.picture)))
}

/// Only its version, without reading the picture.
pub async fn photo_version(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Read>,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT p.version FROM vehicle_photos p, instance_settings s
         WHERE p.vehicle_id = $1 AND s.photos_enabled",
        access.vehicle_id(),
    )
    .fetch_optional(executor)
    .await
}

/// Stores the photo in the place of the one before. The vehicle is locked.
pub async fn set_photo(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Own>,
    picture: &[u8],
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO vehicle_photos (vehicle_id, picture) VALUES ($1, $2)
         ON CONFLICT (vehicle_id) DO UPDATE
         SET picture = EXCLUDED.picture, version = EXCLUDED.version, created_at = now()",
        access.vehicle_id(),
        picture,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Returns whether there was one. The vehicle is locked.
pub async fn delete_photo(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Own>,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "DELETE FROM vehicle_photos WHERE vehicle_id = $1",
        access.vehicle_id(),
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}
