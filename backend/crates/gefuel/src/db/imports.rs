//! `imports`, `import_vehicles` and the stops that came with an import.
//!
//! Who may see what: the user who imported sees the whole import, everyone else only the parts
//! on vehicles they own. What a vehicle holds now (its name, how many of the stops are left) is
//! told only to those who can see the vehicle at present. The functions about one vehicle take a
//! [`VehicleAccess`] like all vehicle data.

use rust_decimal::Decimal;
use sqlx::{PgConnection, PgExecutor};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::access::vehicle::{Requirement, VehicleAccess, Write};

/// Most imports in the list.
const LISTED: i64 = 100;

/// Notes the import. False when the ID is taken; a transaction that is just storing the same ID
/// is waited for.
pub async fn create(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    user_id: Uuid,
    file_kind: &str,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "INSERT INTO imports (id, user_id, file_kind) VALUES ($1, $2, $3)
         ON CONFLICT (id) DO NOTHING",
        id,
        user_id,
        file_kind,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Whether there is an import with this ID, and whether the user made it.
pub async fn is_own(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    user_id: Uuid,
) -> Result<Option<bool>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT (user_id IS NOT DISTINCT FROM $2) AS "own!" FROM imports WHERE id = $1"#,
        id,
        user_id,
    )
    .fetch_optional(executor)
    .await
}

/// Notes the import's part on a vehicle.
pub async fn add_vehicle(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Write>,
    import_id: Uuid,
    position: i16,
    fuel_stops: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO import_vehicles (import_id, vehicle_id, position, fuel_stops)
         VALUES ($1, $2, $3, $4)",
        import_id,
        access.vehicle_id(),
        position,
        fuel_stops,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// An import's part on one vehicle, as one user may see it.
#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)] // independent facts, as read
pub struct Part {
    pub import_id: Uuid,
    pub created_at: OffsetDateTime,
    /// `csv`, `xlsx` or `ods`.
    pub file_kind: String,
    /// The user imported it.
    pub own: bool,
    pub vehicle_id: Uuid,
    /// The import created the vehicle.
    pub is_new: bool,
    /// How many stops were stored.
    pub fuel_stops: i32,
    pub undone_at: Option<OffsetDateTime>,
    /// The user's role now; `None`: they cannot see the vehicle, or it is deleted.
    pub role: Option<String>,
    /// The user sees the vehicle, and it is archived.
    pub archived: bool,
    /// These three only with a role.
    pub vehicle_name: Option<String>,
    /// Stops that are not deleted ...
    pub remaining: Option<i64>,
    /// ... and among them those that were changed since.
    pub changed: Option<i64>,
    /// Something that did not come with the import is on the vehicle: another stop or a cost (also a
    /// deleted one that is not purged yet), a date or contract, a plate, or someone it is shared with.
    pub has_more: bool,
}

/// The parts the user may see, of one import or of the newest ones: newest import first, the
/// vehicles in the order of the request.
pub async fn parts(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    import_id: Option<Uuid>,
) -> Result<Vec<Part>, sqlx::Error> {
    sqlx::query_as!(
        Part,
        r#"WITH mine AS (
               SELECT i.id, i.created_at, i.file_kind, (i.user_id IS NOT DISTINCT FROM $1) AS own
               FROM imports i
               WHERE ($2::uuid IS NULL OR i.id = $2)
                 AND EXISTS (SELECT 1 FROM import_vehicles p JOIN vehicles v ON v.id = p.vehicle_id
                             WHERE p.import_id = i.id
                               AND (i.user_id = $1 OR (v.owner_id = $1 AND v.deleted_at IS NULL)))
               ORDER BY i.created_at DESC, i.id DESC
               LIMIT $3)
           SELECT i.id AS "import_id!", i.created_at AS "created_at!",
                  i.file_kind AS "file_kind!", i.own AS "own!",
                  p.vehicle_id AS "vehicle_id!",
                  (v.import_id IS NOT DISTINCT FROM i.id) AS "is_new!",
                  p.fuel_stops AS "fuel_stops!", p.undone_at AS "undone_at?", a.role AS "role?",
                  COALESCE(a.archived, false) AS "archived!",
                  CASE WHEN a.role IS NOT NULL THEN v.name END AS "vehicle_name?",
                  CASE WHEN a.role IS NOT NULL THEN s.remaining END AS "remaining?",
                  CASE WHEN a.role IS NOT NULL THEN s.changed END AS "changed?",
                  (EXISTS (SELECT 1 FROM fuel_stops o
                           WHERE o.vehicle_id = v.id AND o.import_id IS DISTINCT FROM i.id)
                   OR EXISTS (SELECT 1 FROM costs c WHERE c.vehicle_id = v.id)
                   OR EXISTS (SELECT 1 FROM plans d WHERE d.vehicle_id = v.id)
                   OR EXISTS (SELECT 1 FROM vehicle_plates l WHERE l.vehicle_id = v.id)
                   OR EXISTS (SELECT 1 FROM vehicle_members m WHERE m.vehicle_id = v.id))
                      AS "has_more!"
           FROM mine i
           JOIN import_vehicles p ON p.import_id = i.id
           JOIN vehicles v ON v.id = p.vehicle_id
           LEFT JOIN vehicle_access a ON a.vehicle_id = v.id AND a.user_id = $1
           CROSS JOIN LATERAL (
               SELECT count(*) AS remaining, count(*) FILTER (WHERE f.version > 1) AS changed
               FROM fuel_stops f
               WHERE f.import_id = i.id AND f.vehicle_id = v.id AND f.deleted_at IS NULL) s
           WHERE i.own OR a.role = 'owner'
           ORDER BY i.created_at DESC, i.id DESC, p.position"#,
        user_id,
        import_id,
        LISTED,
    )
    .fetch_all(executor)
    .await
}

/// What the checks need of a stop that is on the vehicle already.
#[derive(Debug, Clone)]
pub struct KnownStop {
    pub id: Uuid,
    pub occurred_at: OffsetDateTime,
    pub utc_offset_minutes: i16,
    pub local_date: Date,
    pub odometer_km: Option<Decimal>,
    pub volume_l: Decimal,
    pub currency: String,
    pub paid_total: Decimal,
}

/// The vehicle's stops (not deleted), oldest first.
pub async fn known_stops<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
) -> Result<Vec<KnownStop>, sqlx::Error> {
    sqlx::query_as!(
        KnownStop,
        r#"SELECT id, occurred_at, utc_offset_minutes, local_date, odometer_km, volume_l,
                  currency AS "currency!", paid_total
           FROM fuel_stops WHERE vehicle_id = $1 AND deleted_at IS NULL
           ORDER BY occurred_at, id"#,
        access.vehicle_id(),
    )
    .fetch_all(executor)
    .await
}

/// Those of the IDs that a stop has already, on whatever vehicle.
pub async fn taken_stop_ids(
    executor: impl PgExecutor<'_>,
    ids: &[Uuid],
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar!("SELECT id FROM fuel_stops WHERE id = ANY($1)", ids)
        .fetch_all(executor)
        .await
}

/// Those of the IDs that a vehicle has already, whoever owns it.
pub async fn taken_vehicle_ids(
    executor: impl PgExecutor<'_>,
    ids: &[Uuid],
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar!("SELECT id FROM vehicles WHERE id = ANY($1)", ids)
        .fetch_all(executor)
        .await
}

/// The import's stops on the vehicle that are not deleted.
pub async fn stop_ids(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Write>,
    import_id: Uuid,
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT id FROM fuel_stops
         WHERE vehicle_id = $1 AND import_id = $2 AND deleted_at IS NULL",
        access.vehicle_id(),
        import_id,
    )
    .fetch_all(executor)
    .await
}

/// Undoes the import's part on the vehicle, whose row must be locked: soft-deletes these stops,
/// sets the mark "a stop before this one is missing" on the `marked` ones and notes the undo.
pub async fn undo(
    conn: &mut PgConnection,
    access: &VehicleAccess<Write>,
    import_id: Uuid,
    stops: &[Uuid],
    marked: &[Uuid],
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE fuel_stops SET deleted_at = now(), updated_by = $3, version = version + 1
         WHERE id = ANY($1) AND vehicle_id = $2 AND deleted_at IS NULL",
        stops,
        access.vehicle_id(),
        access.user_id(),
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "UPDATE fuel_stops SET missed_previous = true, updated_by = $3, version = version + 1
         WHERE id = ANY($1) AND vehicle_id = $2 AND deleted_at IS NULL",
        marked,
        access.vehicle_id(),
        access.user_id(),
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "UPDATE import_vehicles SET undone_at = now() WHERE import_id = $1 AND vehicle_id = $2",
        import_id,
        access.vehicle_id(),
    )
    .execute(conn)
    .await?;
    Ok(())
}
