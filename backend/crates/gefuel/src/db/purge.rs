//! The final deletion of vehicles and fuel stops that were deleted long ago. These are
//! the only statements that remove vehicles or stops for good.
//!
//! Unlike the rest of the vehicle data no [`crate::access::vehicle::VehicleAccess`] is
//! needed: nobody asks for it, and nothing is read but how many rows there were. Every
//! `DELETE` checks `deleted_at` itself, on the row as it is once it is locked: a restore
//! that came first keeps its row, one that comes later finds none.

use sqlx::PgConnection;
use time::OffsetDateTime;

/// What is deleted for good now: everything deleted before this instant, 30 days
/// (of 24 hours) before the start of the transaction, by the clock of the
/// database, which also wrote `deleted_at`.
pub async fn cutoff(conn: &mut PgConnection) -> Result<OffsetDateTime, sqlx::Error> {
    // Hours, not days: a day of the session's time zone can have 23 or 25.
    sqlx::query_scalar!(r#"SELECT now() - make_interval(hours => 30 * 24) AS "cutoff!""#)
        .fetch_one(conn)
        .await
}

/// Gives up when a row stays locked for 10 seconds, instead of making requests
/// wait behind this transaction; the job tries again later.
pub async fn limit_waiting(conn: &mut PgConnection) -> Result<(), sqlx::Error> {
    sqlx::query!("SELECT set_config('lock_timeout', '10s', true) AS done")
        .fetch_one(conn)
        .await?;
    Ok(())
}

/// Deletes the vehicles deleted before `cutoff`. With each go, by foreign key and
/// for no other vehicle: its plates, memberships, invitations and all its stops,
/// whether deleted or not. Returns how many vehicles and how many stops.
pub async fn vehicles(
    conn: &mut PgConnection,
    cutoff: OffsetDateTime,
) -> Result<(u64, u64), sqlx::Error> {
    // Locked first: from here on nobody adds a stop, so the count is right.
    let ids = sqlx::query_scalar!(
        "SELECT id FROM vehicles WHERE deleted_at < $1 ORDER BY id FOR UPDATE",
        cutoff,
    )
    .fetch_all(&mut *conn)
    .await?;
    if ids.is_empty() {
        return Ok((0, 0));
    }
    let stops = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM fuel_stops WHERE vehicle_id = ANY($1)"#,
        &ids,
    )
    .fetch_one(&mut *conn)
    .await?;
    let done = sqlx::query!(
        "DELETE FROM vehicles WHERE id = ANY($1) AND deleted_at < $2",
        &ids,
        cutoff,
    )
    .execute(&mut *conn)
    .await?;
    Ok((
        done.rows_affected(),
        u64::try_from(stops).unwrap_or_default(),
    ))
}

/// Deletes the imports of which no part is left, because their vehicles are gone for good.
pub async fn imports(conn: &mut PgConnection) -> Result<u64, sqlx::Error> {
    // An import and its parts are stored in one transaction: one at work is not seen here.
    let done = sqlx::query!(
        "DELETE FROM imports i
         WHERE NOT EXISTS (SELECT 1 FROM import_vehicles p WHERE p.import_id = i.id)"
    )
    .execute(conn)
    .await?;
    Ok(done.rows_affected())
}

/// Deletes the stops deleted before `cutoff`, whatever their vehicle.
pub async fn stops(conn: &mut PgConnection, cutoff: OffsetDateTime) -> Result<u64, sqlx::Error> {
    let done = sqlx::query!("DELETE FROM fuel_stops WHERE deleted_at < $1", cutoff)
        .execute(conn)
        .await?;
    Ok(done.rows_affected())
}
