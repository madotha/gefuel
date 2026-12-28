//! `vehicle_members`: the people a vehicle is shared with (never its owner).
//!
//! - A membership starts when the owner adds an account from the list or
//!   someone accepts an open invitation ([`add`]), and for the old owner at a
//!   transfer ([`transfer`]).
//! - Every change first locks the vehicle's row, like every write of a fuel
//!   stop, so changes of roles, stops and the owner happen one after the other.
//!   After that lock, roles are read by a new statement: one that waited for
//!   the lock would still see the memberships of before.
//! - Default vehicles follow by triggers (`settle_default_vehicle`).

use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use crate::access::vehicle::{MemberRole, Own, OwnerOnly, Requirement, VehicleAccess};

/// A member.
#[derive(Debug, Clone)]
pub struct Member {
    pub user_id: Uuid,
    pub display_name: String,
    pub role: String,
}

/// The vehicle's members, by display name.
pub async fn list<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
) -> Result<Vec<Member>, sqlx::Error> {
    sqlx::query_as!(
        Member,
        "SELECT m.user_id, u.display_name, m.role
         FROM vehicle_members m JOIN users u ON u.id = m.user_id
         WHERE m.vehicle_id = $1
         ORDER BY lower(u.display_name), m.user_id",
        access.vehicle_id(),
    )
    .fetch_all(executor)
    .await
}

/// One member; `None` when the vehicle is not shared with this user.
pub async fn get(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<impl OwnerOnly>,
    user_id: Uuid,
) -> Result<Option<Member>, sqlx::Error> {
    sqlx::query_as!(
        Member,
        "SELECT m.user_id, u.display_name, m.role
         FROM vehicle_members m JOIN users u ON u.id = m.user_id
         WHERE m.vehicle_id = $1 AND m.user_id = $2",
        access.vehicle_id(),
        user_id,
    )
    .fetch_optional(executor)
    .await
}

/// Locks the vehicle's row until the transaction ends. False when it is gone.
pub async fn lock_vehicle<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
) -> Result<bool, sqlx::Error> {
    let found = sqlx::query_scalar!(
        "SELECT id FROM vehicles WHERE id = $1 AND deleted_at IS NULL FOR UPDATE",
        access.vehicle_id(),
    )
    .fetch_optional(executor)
    .await?;
    Ok(found.is_some())
}

/// Locks everyone whose default vehicle a change of this vehicle may touch, in
/// the order of their IDs (after the vehicle): two such changes at once then
/// wait for each other instead of ending in a deadlock.
pub async fn lock_people(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<impl OwnerOnly>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "SELECT id FROM users
         WHERE default_vehicle_id = $1
            OR id IN (SELECT user_id FROM vehicle_access WHERE vehicle_id = $1)
         ORDER BY id FOR NO KEY UPDATE",
        access.vehicle_id(),
    )
    .fetch_all(executor)
    .await?;
    Ok(())
}

/// Gives a user a role. The caller holds the vehicle's lock, has checked under
/// it that the user has no role yet, and has the proof that they may get one:
/// the owner's access, or an invitation found open under its lock
/// (`db::invitations::lock_open_by_token`).
pub async fn add(
    executor: impl PgExecutor<'_>,
    vehicle_id: Uuid,
    user_id: Uuid,
    role: MemberRole,
    invited_by: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO vehicle_members (vehicle_id, user_id, role, invited_by)
         VALUES ($1, $2, $3, $4)",
        vehicle_id,
        user_id,
        role.as_str(),
        invited_by,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// An account the vehicle can be shared with.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub id: Uuid,
    pub display_name: String,
    /// Only when another enabled account has the same display name.
    pub username: Option<String>,
}

/// Enabled accounts without access to the vehicle whose display name contains
/// `search` (see `name_search_key`: accents and case do not matter; empty finds
/// everyone), by name.
pub async fn candidates(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Own>,
    search: &str,
    limit: i64,
) -> Result<Vec<Candidate>, sqlx::Error> {
    sqlx::query_as!(
        Candidate,
        r#"SELECT n.id, n.display_name,
                  CASE WHEN n.namesakes > 1 THEN n.username END AS username
           FROM (SELECT u.id, u.display_name, u.username, name_search_key(u.display_name) AS key,
                        count(*) OVER (PARTITION BY name_search_key(u.display_name)) AS namesakes
                 FROM users u WHERE u.disabled_at IS NULL) n
           WHERE NOT EXISTS (SELECT 1 FROM vehicle_access a
                             WHERE a.vehicle_id = $1 AND a.user_id = n.id)
             AND strpos(n.key, name_search_key($2)) > 0
           ORDER BY n.key, n.id
           LIMIT $3"#,
        access.vehicle_id(),
        search,
        limit,
    )
    .fetch_all(executor)
    .await
}

pub async fn set_role(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<impl OwnerOnly>,
    user_id: Uuid,
    role: MemberRole,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE vehicle_members SET role = $3 WHERE vehicle_id = $1 AND user_id = $2",
        access.vehicle_id(),
        user_id,
        role.as_str(),
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// Removes a member and returns the role they had; `None` when the vehicle is
/// not shared with this user.
pub async fn remove(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<impl OwnerOnly>,
    user_id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar!(
        "DELETE FROM vehicle_members WHERE vehicle_id = $1 AND user_id = $2 RETURNING role",
        access.vehicle_id(),
        user_id,
    )
    .fetch_optional(executor)
    .await
}

/// Ends the user's own membership and returns the role they had; `None` when
/// they are no member (any more, or because they own the vehicle).
pub async fn leave<R: Requirement>(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<R>,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar!(
        "DELETE FROM vehicle_members WHERE vehicle_id = $1 AND user_id = $2 RETURNING role",
        access.vehicle_id(),
        access.user_id(),
    )
    .fetch_optional(executor)
    .await
}

/// Whether this member's account is disabled; `None` when the vehicle is not
/// shared with this user.
pub async fn is_disabled(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Own>,
    user_id: Uuid,
) -> Result<Option<bool>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT u.disabled_at IS NOT NULL AS "disabled!"
           FROM vehicle_members m JOIN users u ON u.id = m.user_id
           WHERE m.vehicle_id = $1 AND m.user_id = $2"#,
        access.vehicle_id(),
        user_id,
    )
    .fetch_optional(executor)
    .await
}

/// Makes a member the owner; the old owner stays with `old_owner_role`. Call it
/// with the vehicle and its people locked.
///
/// The owner is never a member, so this takes three statements, and between
/// them each of the two cannot see the vehicle for a moment. The triggers would
/// take it away as their default vehicle then, although both see it before and
/// after; so it is put back at the end.
pub async fn transfer(
    conn: &mut PgConnection,
    access: &VehicleAccess<Own>,
    new_owner: Uuid,
    old_owner_role: MemberRole,
) -> Result<(), sqlx::Error> {
    let had_it_as_default = sqlx::query_scalar!(
        "SELECT id FROM users WHERE default_vehicle_id = $1 AND id = ANY($2)",
        access.vehicle_id(),
        &[access.user_id(), new_owner],
    )
    .fetch_all(&mut *conn)
    .await?;
    remove(&mut *conn, access, new_owner).await?;
    sqlx::query!(
        "UPDATE vehicles SET owner_id = $3 WHERE id = $1 AND owner_id = $2",
        access.vehicle_id(),
        access.user_id(),
        new_owner,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "INSERT INTO vehicle_members (vehicle_id, user_id, role) VALUES ($1, $2, $3)",
        access.vehicle_id(),
        access.user_id(),
        old_owner_role.as_str(),
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "UPDATE users SET default_vehicle_id = $1 WHERE id = ANY($2)",
        access.vehicle_id(),
        &had_it_as_default,
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}
