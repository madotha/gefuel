//! `cars`, `car_plates`, `car_members` and the view `car_access`.
//!
//! Everything about one car takes a [`CarAccess`] (only the extractor makes
//! one), and child rows are always found by their ID *and* the car's ID. The
//! functions that need no access proof work for the signed-in user only: the
//! user's own list, creating a car (the creator is its owner), and whether the
//! user can see a car.

use rust_decimal::Decimal;
use sqlx::{PgExecutor, PgPool};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::access::car::{CarAccess, CarRole, Own, Requirement};

/// The user's role for a car, from `car_access`; `None` when the user may not
/// see it (no role, or the car is deleted or does not exist).
pub async fn role(
    pool: &PgPool,
    car_id: Uuid,
    user_id: Uuid,
) -> Result<Option<CarRole>, sqlx::Error> {
    let stored = sqlx::query_scalar!(
        r#"SELECT role AS "role!" FROM car_access WHERE car_id = $1 AND user_id = $2"#,
        car_id,
        user_id,
    )
    .fetch_optional(pool)
    .await?;
    Ok(stored.as_deref().and_then(CarRole::parse))
}

/// A car as one user sees it.
#[derive(Debug, Clone)]
pub struct Car {
    pub id: Uuid,
    pub name: String,
    pub fuel_type: String,
    pub tank_capacity_l: Option<Decimal>,
    pub currency: String,
    pub purchase_date: Option<Date>,
    pub purchase_odometer_km: Option<Decimal>,
    pub version: i32,
    /// The user's role: `owner`, `member` or `read_only`.
    pub role: String,
    pub owner_display_name: String,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// The editable fields of a car, already checked.
#[derive(Debug, Clone)]
pub struct CarFields {
    pub name: String,
    pub fuel_type: &'static str,
    pub tank_capacity_l: Option<Decimal>,
    pub currency: String,
    pub purchase_date: Option<Date>,
    pub purchase_odometer_km: Option<Decimal>,
}

/// The cars the user owns or is a member of, by name.
pub async fn list_visible(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<Vec<Car>, sqlx::Error> {
    sqlx::query_as!(
        Car,
        r#"SELECT c.id, c.name, c.fuel_type, c.tank_capacity_l, c.currency AS "currency!",
                  c.purchase_date, c.purchase_odometer_km, c.version, a.role AS "role!",
                  o.display_name AS owner_display_name, c.created_at, c.updated_at
           FROM car_access a
           JOIN cars c ON c.id = a.car_id
           JOIN users o ON o.id = c.owner_id
           WHERE a.user_id = $1
           ORDER BY lower(c.name), c.id"#,
        user_id,
    )
    .fetch_all(executor)
    .await
}

/// The car, as the user of `access` sees it. `None` when it was deleted since
/// the access was checked.
pub async fn get<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &CarAccess<R>,
) -> Result<Option<Car>, sqlx::Error> {
    sqlx::query_as!(
        Car,
        r#"SELECT c.id, c.name, c.fuel_type, c.tank_capacity_l, c.currency AS "currency!",
                  c.purchase_date, c.purchase_odometer_km, c.version, a.role AS "role!",
                  o.display_name AS owner_display_name, c.created_at, c.updated_at
           FROM car_access a
           JOIN cars c ON c.id = a.car_id
           JOIN users o ON o.id = c.owner_id
           WHERE a.car_id = $1 AND a.user_id = $2"#,
        access.car_id(),
        access.user_id(),
    )
    .fetch_optional(executor)
    .await
}

/// The currency the user sees first for a new car: their own default, else the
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

/// A new car owned by `owner_id`, as its owner sees it.
pub async fn create(
    executor: impl PgExecutor<'_>,
    owner_id: Uuid,
    fields: &CarFields,
) -> Result<Car, sqlx::Error> {
    sqlx::query_as!(
        Car,
        r#"WITH c AS (
               INSERT INTO cars (owner_id, name, fuel_type, tank_capacity_l, currency, purchase_date,
                                 purchase_odometer_km)
               VALUES ($1, $2, $3, $4, $5, $6, $7)
               RETURNING *)
           SELECT c.id, c.name, c.fuel_type, c.tank_capacity_l, c.currency AS "currency!",
                  c.purchase_date, c.purchase_odometer_km, c.version, 'owner' AS "role!",
                  o.display_name AS owner_display_name, c.created_at, c.updated_at
           FROM c JOIN users o ON o.id = c.owner_id"#,
        owner_id,
        fields.name,
        fields.fuel_type,
        fields.tank_capacity_l,
        fields.currency,
        fields.purchase_date,
        fields.purchase_odometer_km,
    )
    .fetch_one(executor)
    .await
}

/// Locks the car's row until the transaction ends (an edit reads, checks and
/// writes it). False when the car is gone (deleted, or no longer owned by the
/// user).
pub async fn lock_for_edit(
    executor: impl PgExecutor<'_>,
    access: &CarAccess<Own>,
) -> Result<bool, sqlx::Error> {
    let found = sqlx::query_scalar!(
        "SELECT id FROM cars WHERE id = $1 AND owner_id = $2 AND deleted_at IS NULL FOR UPDATE",
        access.car_id(),
        access.user_id(),
    )
    .fetch_optional(executor)
    .await?;
    Ok(found.is_some())
}

/// How many fuel stops the car has (deleted ones included: they keep the
/// currency they were entered in until they are purged).
///
/// TODO(step 5): count the rows of `fuel_stops` once that table exists:
/// `SELECT count(*) FROM fuel_stops WHERE car_id = $1`. Until then a car has
/// no stops, so its currency can always change. The test
/// `cars::the_currency_changes_while_the_car_has_no_stops` then needs a case
/// with a stop (`409 currency_locked`).
#[allow(clippy::unused_async)] // becomes a query in step 5
pub async fn stop_count(
    _executor: impl PgExecutor<'_>,
    _access: &CarAccess<Own>,
) -> Result<i64, sqlx::Error> {
    Ok(0)
}

/// Writes the fields and moves to the next version.
pub async fn update(
    executor: impl PgExecutor<'_>,
    access: &CarAccess<Own>,
    fields: &CarFields,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE cars SET name = $3, fuel_type = $4, tank_capacity_l = $5, currency = $6,
                         purchase_date = $7, purchase_odometer_km = $8, version = version + 1
         WHERE id = $1 AND owner_id = $2 AND deleted_at IS NULL",
        access.car_id(),
        access.user_id(),
        fields.name,
        fields.fuel_type,
        fields.tank_capacity_l,
        fields.currency,
        fields.purchase_date,
        fields.purchase_odometer_km,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Soft delete. The default car of everyone who had this one is settled by a
/// trigger (see the migration). False when it was already gone.
pub async fn soft_delete(
    executor: impl PgExecutor<'_>,
    access: &CarAccess<Own>,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE cars SET deleted_at = now(), version = version + 1
         WHERE id = $1 AND owner_id = $2 AND deleted_at IS NULL",
        access.car_id(),
        access.user_id(),
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Ends the open invitations to a car (when it is deleted). Returns how many.
pub async fn revoke_open_invitations(
    executor: impl PgExecutor<'_>,
    access: &CarAccess<Own>,
) -> Result<u64, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE invitations SET revoked_at = now()
         WHERE car_id = $1 AND accepted_at IS NULL AND revoked_at IS NULL",
        access.car_id(),
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected())
}

/// Whether the user can see the car (owner or member, not deleted), with the
/// car's row shared until the transaction ends, so it cannot be deleted
/// before the transaction is done (choosing the default car).
pub async fn visible_for_share(
    executor: impl PgExecutor<'_>,
    car_id: Uuid,
    user_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let found = sqlx::query_scalar!(
        r#"SELECT c.id FROM cars c
           WHERE c.id = $1 AND c.deleted_at IS NULL
             AND (c.owner_id = $2
                  OR EXISTS (SELECT 1 FROM car_members m WHERE m.car_id = c.id AND m.user_id = $2))
           FOR SHARE"#,
        car_id,
        user_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(found.is_some())
}

/// Applies the default-car rule to one user (see `settle_default_car` in the
/// migration): a visible default stays, otherwise the only visible car, else
/// none. The triggers call it on every change of cars and memberships; code
/// that changes `users.default_car_id` itself calls it afterwards.
pub async fn settle_default_car(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!("SELECT settle_default_car($1)", user_id)
        .execute(executor)
        .await?;
    Ok(())
}

/// One plate of a car.
#[derive(Debug, Clone)]
pub struct Plate {
    pub id: Uuid,
    pub car_id: Uuid,
    pub plate: String,
    pub note: Option<String>,
    pub position: i16,
}

/// The plates of one car, in order.
pub async fn plates<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &CarAccess<R>,
) -> Result<Vec<Plate>, sqlx::Error> {
    sqlx::query_as!(
        Plate,
        "SELECT id, car_id, plate, note, position FROM car_plates
         WHERE car_id = $1 ORDER BY position, id",
        access.car_id(),
    )
    .fetch_all(executor)
    .await
}

/// The plates of every car the user can see (for the list of cars).
pub async fn plates_of_visible(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<Vec<Plate>, sqlx::Error> {
    sqlx::query_as!(
        Plate,
        "SELECT p.id, p.car_id, p.plate, p.note, p.position
         FROM car_plates p JOIN car_access a ON a.car_id = p.car_id
         WHERE a.user_id = $1
         ORDER BY p.car_id, p.position, p.id",
        user_id,
    )
    .fetch_all(executor)
    .await
}

/// Locks the car's plates (by locking the car) and counts them.
pub async fn lock_plates(
    executor: impl PgExecutor<'_>,
    access: &CarAccess<Own>,
) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT (SELECT count(*) FROM car_plates p WHERE p.car_id = c.id) AS "count!"
           FROM cars c WHERE c.id = $1 AND c.owner_id = $2 AND c.deleted_at IS NULL
           FOR UPDATE"#,
        access.car_id(),
        access.user_id(),
    )
    .fetch_optional(executor)
    .await
}

/// Adds a plate at the end. `None` when the car already has this plate.
pub async fn add_plate(
    executor: impl PgExecutor<'_>,
    access: &CarAccess<Own>,
    plate: &str,
    note: Option<&str>,
) -> Result<Option<Plate>, sqlx::Error> {
    let added = sqlx::query_as!(
        Plate,
        r#"INSERT INTO car_plates (car_id, plate, note, position)
           VALUES ($1, $2, $3,
                   (SELECT COALESCE(max(position) + 1, 0) FROM car_plates WHERE car_id = $1))
           ON CONFLICT (car_id, plate) DO NOTHING
           RETURNING id, car_id, plate, note, position"#,
        access.car_id(),
        plate,
        note,
    )
    .fetch_optional(executor)
    .await?;
    Ok(added)
}

/// Changes a plate's text and note. `Ok(None)`: no such plate on this car;
/// `Err` with a unique violation: the car has the new text already.
pub async fn update_plate(
    executor: impl PgExecutor<'_>,
    access: &CarAccess<Own>,
    plate_id: Uuid,
    plate: &str,
    note: Option<&str>,
) -> Result<Option<Plate>, sqlx::Error> {
    sqlx::query_as!(
        Plate,
        "UPDATE car_plates SET plate = $3, note = $4
         WHERE id = $1 AND car_id = $2
         RETURNING id, car_id, plate, note, position",
        plate_id,
        access.car_id(),
        plate,
        note,
    )
    .fetch_optional(executor)
    .await
}

/// Writes the order of the car's plates: `ids[i]` gets position `i`. IDs of
/// other cars are not touched.
pub async fn set_plate_order(
    executor: impl PgExecutor<'_>,
    access: &CarAccess<Own>,
    ids: &[Uuid],
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE car_plates p SET position = o.position - 1
         FROM unnest($2::uuid[]) WITH ORDINALITY AS o(id, position)
         WHERE p.id = o.id AND p.car_id = $1 AND p.position <> o.position - 1",
        access.car_id(),
        ids,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Removes a plate. False when the car has no such plate.
pub async fn delete_plate(
    executor: impl PgExecutor<'_>,
    access: &CarAccess<Own>,
    plate_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "DELETE FROM car_plates WHERE id = $1 AND car_id = $2",
        plate_id,
        access.car_id(),
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}
