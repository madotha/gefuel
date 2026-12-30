//! The final deletion of vehicles, fuel stops, costs and plans that were deleted long ago, and of old
//! records: the audit log and invitations. These are the only statements that remove them for good.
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
/// for no other vehicle: its plates, memberships, invitations and all its stops, costs and plans,
/// whether deleted or not. Returns how many vehicles, stops, costs and plans.
pub async fn vehicles(
    conn: &mut PgConnection,
    cutoff: OffsetDateTime,
) -> Result<[u64; 4], sqlx::Error> {
    // Locked first: from here on nobody adds a stop or a cost, so the counts are right.
    let ids = sqlx::query_scalar!(
        "SELECT id FROM vehicles WHERE deleted_at < $1 ORDER BY id FOR UPDATE",
        cutoff,
    )
    .fetch_all(&mut *conn)
    .await?;
    if ids.is_empty() {
        return Ok([0; 4]);
    }
    let gone = sqlx::query!(
        r#"SELECT (SELECT count(*) FROM fuel_stops WHERE vehicle_id = ANY($1)) AS "stops!",
                  (SELECT count(*) FROM costs WHERE vehicle_id = ANY($1)) AS "costs!",
                  (SELECT count(*) FROM plans WHERE vehicle_id = ANY($1)) AS "plans!""#,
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
    Ok([
        done.rows_affected(),
        u64::try_from(gone.stops).unwrap_or_default(),
        u64::try_from(gone.costs).unwrap_or_default(),
        u64::try_from(gone.plans).unwrap_or_default(),
    ])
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

/// Deletes the costs deleted before `cutoff`, whatever their vehicle.
pub async fn costs(conn: &mut PgConnection, cutoff: OffsetDateTime) -> Result<u64, sqlx::Error> {
    let done = sqlx::query!("DELETE FROM costs WHERE deleted_at < $1", cutoff)
        .execute(conn)
        .await?;
    Ok(done.rows_affected())
}

/// Deletes the plans deleted before `cutoff`, whatever their vehicle. The costs that completed them stay.
pub async fn plans(conn: &mut PgConnection, cutoff: OffsetDateTime) -> Result<u64, sqlx::Error> {
    let done = sqlx::query!("DELETE FROM plans WHERE deleted_at < $1", cutoff)
        .execute(conn)
        .await?;
    Ok(done.rows_affected())
}

/// Deletes the entries of the audit log that are older than a year (365 days).
pub async fn audit_log(conn: &mut PgConnection) -> Result<u64, sqlx::Error> {
    let done =
        sqlx::query!("DELETE FROM audit_log WHERE at < now() - make_interval(hours => 365 * 24)")
            .execute(conn)
            .await?;
    Ok(done.rows_affected())
}

/// Deletes the invitations that were used or revoked, or ran out, more than 90 days ago. An open one stays.
pub async fn invitations(conn: &mut PgConnection) -> Result<u64, sqlx::Error> {
    let done = sqlx::query!(
        "DELETE FROM invitations
         WHERE COALESCE(accepted_at, revoked_at, expires_at) < now() - make_interval(hours => 90 * 24)"
    )
    .execute(conn)
    .await?;
    Ok(done.rows_affected())
}
