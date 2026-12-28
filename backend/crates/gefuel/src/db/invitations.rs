//! `invitations`: links that let a new person create an account, or give
//! someone access to a vehicle. Looked up by the SHA-256 of the token; the
//! token itself is never stored.
//!
//! An invitation is *open* while it is not accepted, not revoked, not expired,
//! its creator is enabled, and
//! - to the instance: the creator may still invite (an admin, or anyone while
//!   `invite_new_users` is `everyone`);
//! - to a vehicle: the vehicle is not deleted and still belongs to the creator,
//!   and the instance allows sharing by link.
//!
//! So disabling the inviter, or taking the right to invite away, ends their
//! open invitations too; disabling and an admin's password or TOTP reset also
//! revoke them for good (`revoke_all_of`), losing the admin role (while only
//! admins may invite) those to the instance (`revoke_instance_of`). Deleting or
//! transferring a vehicle revokes the invitations to it
//! (`db::vehicles::revoke_open_invitations`), switching links off all to
//! vehicles (`revoke_all_to_vehicles`).
//!
//! Lock order of everything that touches these rows: settings, vehicle, users
//! (by ID), invitations. Keep it, or two requests can block each other.

use sqlx::{PgConnection, PgExecutor};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::access::vehicle::{MemberRole, Own, OwnerOnly, VehicleAccess, VehicleRole};

/// An invitation is valid this long.
pub const LIFETIME_DAYS: i32 = 7;

/// A new invitation, as stored.
#[derive(Debug, Clone)]
pub struct Created {
    pub id: Uuid,
    pub created_at: OffsetDateTime,
    pub expires_at: OffsetDateTime,
}

pub async fn create(
    executor: impl PgExecutor<'_>,
    token_hash: &[u8],
    note: Option<&str>,
    created_by: Uuid,
) -> Result<Created, sqlx::Error> {
    sqlx::query_as!(
        Created,
        "INSERT INTO invitations (token_hash, kind, note, created_by, expires_at)
         VALUES ($1, 'instance', $2, $3, now() + make_interval(days => $4))
         RETURNING id, created_at, expires_at",
        token_hash,
        note,
        created_by,
        LIFETIME_DAYS,
    )
    .fetch_one(executor)
    .await
}

/// A new invitation to the vehicle, by its owner.
pub async fn create_for_vehicle(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<Own>,
    token_hash: &[u8],
    role: MemberRole,
    note: Option<&str>,
) -> Result<Created, sqlx::Error> {
    sqlx::query_as!(
        Created,
        "INSERT INTO invitations (token_hash, kind, vehicle_id, role, note, created_by, expires_at)
         VALUES ($1, 'vehicle', $2, $3, $4, $5, now() + make_interval(days => $6))
         RETURNING id, created_at, expires_at",
        token_hash,
        access.vehicle_id(),
        role.as_str(),
        note,
        access.user_id(),
        LIFETIME_DAYS,
    )
    .fetch_one(executor)
    .await
}

/// How many open invitations a user has made, of both kinds.
pub async fn open_count_of(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM invitations
           WHERE created_by = $1 AND accepted_at IS NULL AND revoked_at IS NULL
             AND expires_at > now()"#,
        user_id,
    )
    .fetch_one(executor)
    .await
}

/// An open invitation, as the invitation page sees it.
#[derive(Debug, Clone)]
pub struct Open {
    pub id: Uuid,
    pub created_by: Uuid,
    /// The inviter's display name.
    pub invited_by: String,
    pub expires_at: OffsetDateTime,
    /// `None`: an invitation to the instance.
    pub vehicle: Option<OpenVehicle>,
}

/// What an open invitation to a vehicle gives.
#[derive(Debug, Clone)]
pub struct OpenVehicle {
    pub id: Uuid,
    pub name: String,
    pub role: MemberRole,
}

/// The open invitation with this token hash.
pub async fn find_open_by_token(
    conn: &mut PgConnection,
    token_hash: &[u8],
) -> Result<Option<Open>, sqlx::Error> {
    let row = sqlx::query!(
        r#"SELECT i.id, i.created_by, u.display_name AS invited_by, i.expires_at,
                  v.id AS "vehicle_id?", v.name AS "vehicle_name?", i.role
           FROM invitations i
           JOIN users u ON u.id = i.created_by
           CROSS JOIN instance_settings s
           LEFT JOIN vehicles v ON v.id = i.vehicle_id AND v.deleted_at IS NULL
                               AND v.archived_on IS NULL AND v.owner_id = i.created_by
           WHERE i.token_hash = $1
             AND i.accepted_at IS NULL AND i.revoked_at IS NULL AND i.expires_at > now()
             AND u.disabled_at IS NULL
             AND ((i.kind = 'instance' AND (u.is_admin OR s.invite_new_users = 'everyone'))
                  OR (i.kind = 'vehicle' AND v.id IS NOT NULL AND s.share_by_link))"#,
        token_hash,
    )
    .fetch_optional(conn)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let vehicle = match (row.vehicle_id, row.vehicle_name) {
        (Some(id), Some(name)) => {
            // The database allows no other role and none missing (CHECK).
            let Some(role) = row.role.as_deref().and_then(MemberRole::parse) else {
                return Ok(None);
            };
            Some(OpenVehicle { id, name, role })
        }
        _ => None,
    };
    Ok(Some(Open {
        id: row.id,
        created_by: row.created_by,
        invited_by: row.invited_by,
        expires_at: row.expires_at,
        vehicle,
    }))
}

/// The same, locked until the transaction ends (accepting it): the settings,
/// the vehicle, the inviter and the invitation, plus the user who accepts
/// (`accepting`; none yet at a sign-up). A concurrent accept, revocation,
/// deletion or transfer of the vehicle, disabling of the inviter or change of
/// the settings waits, or is finished and then seen: the conditions are
/// read after all locks are held.
pub async fn lock_open_by_token(
    conn: &mut PgConnection,
    token_hash: &[u8],
    accepting: Option<Uuid>,
) -> Result<Option<Open>, sqlx::Error> {
    let Some(found) = sqlx::query!(
        "SELECT vehicle_id, created_by FROM invitations WHERE token_hash = $1",
        token_hash,
    )
    .fetch_optional(&mut *conn)
    .await?
    else {
        return Ok(None);
    };
    super::instance::sharing_for_share(&mut *conn).await?;
    if let Some(vehicle_id) = found.vehicle_id {
        sqlx::query!(
            "SELECT id FROM vehicles WHERE id = $1 FOR UPDATE",
            vehicle_id
        )
        .fetch_optional(&mut *conn)
        .await?;
    }
    let mut users = vec![found.created_by];
    users.extend(accepting);
    super::users::lock_enabled(&mut *conn, &users).await?;
    sqlx::query!(
        "SELECT id FROM invitations WHERE token_hash = $1 FOR UPDATE",
        token_hash,
    )
    .fetch_optional(&mut *conn)
    .await?;
    find_open_by_token(conn, token_hash).await
}

/// The open invitation with this ID (sign-up through the identity provider:
/// the flow keeps the ID), locked until the transaction ends.
pub async fn lock_open_by_id(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<Option<Open>, sqlx::Error> {
    let token_hash = sqlx::query_scalar!("SELECT token_hash FROM invitations WHERE id = $1", id)
        .fetch_optional(&mut *conn)
        .await?;
    match token_hash {
        Some(hash) => lock_open_by_token(conn, &hash, None).await,
        None => Ok(None),
    }
}

/// A vehicle the user joined with exactly this invitation and still sees, and
/// their role now: the request was sent again after its answer got lost.
pub async fn joined_with(
    executor: impl PgExecutor<'_>,
    token_hash: &[u8],
    user_id: Uuid,
) -> Result<Option<(Uuid, VehicleRole)>, sqlx::Error> {
    let row = sqlx::query!(
        r#"SELECT a.vehicle_id AS "vehicle_id!", a.role AS "role!"
           FROM invitations i
           JOIN vehicle_access a ON a.vehicle_id = i.vehicle_id AND a.user_id = i.accepted_by
           WHERE i.token_hash = $1 AND i.kind = 'vehicle' AND i.accepted_by = $2"#,
        token_hash,
        user_id,
    )
    .fetch_optional(executor)
    .await?;
    Ok(row.and_then(|row| VehicleRole::parse(&row.role).map(|role| (row.vehicle_id, role))))
}

/// Marks a (locked, open) invitation as used by this user.
pub async fn mark_accepted(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    user_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE invitations SET accepted_at = now(), accepted_by = $2 WHERE id = $1",
        id,
        user_id,
    )
    .execute(executor)
    .await?;
    Ok(())
}

/// An open invitation to the instance in a list.
#[derive(Debug, Clone)]
pub struct Listed {
    pub id: Uuid,
    pub note: Option<String>,
    pub created_by: Uuid,
    pub creator_username: String,
    pub created_at: OffsetDateTime,
    pub expires_at: OffsetDateTime,
}

/// Open invitations to the instance, newest first: all of them (`created_by` `None`, for
/// admins) or those of one user. Invitations that no longer work because
/// their creator was disabled or may no longer invite are not listed.
pub async fn list_open(
    executor: impl PgExecutor<'_>,
    created_by: Option<Uuid>,
) -> Result<Vec<Listed>, sqlx::Error> {
    sqlx::query_as!(
        Listed,
        r#"SELECT i.id, i.note, i.created_by, u.username AS creator_username, i.created_at,
                  i.expires_at
           FROM invitations i
           JOIN users u ON u.id = i.created_by
           CROSS JOIN instance_settings s
           WHERE i.kind = 'instance'
             AND i.accepted_at IS NULL AND i.revoked_at IS NULL AND i.expires_at > now()
             AND u.disabled_at IS NULL
             AND (u.is_admin OR s.invite_new_users = 'everyone')
             AND ($1::uuid IS NULL OR i.created_by = $1)
           ORDER BY i.id DESC"#,
        created_by,
    )
    .fetch_all(executor)
    .await
}

/// An open invitation to a vehicle, in the list its owner sees.
#[derive(Debug, Clone)]
pub struct ListedForVehicle {
    pub id: Uuid,
    pub role: String,
    pub note: Option<String>,
    pub created_at: OffsetDateTime,
    pub expires_at: OffsetDateTime,
}

/// The open invitations to the vehicle, newest first.
pub async fn list_open_of_vehicle(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<impl OwnerOnly>,
) -> Result<Vec<ListedForVehicle>, sqlx::Error> {
    sqlx::query_as!(
        ListedForVehicle,
        r#"SELECT i.id, i.role AS "role!", i.note, i.created_at, i.expires_at
           FROM invitations i
           JOIN vehicles v ON v.id = i.vehicle_id AND v.owner_id = i.created_by
           WHERE i.vehicle_id = $1 AND i.created_by = $2 AND i.kind = 'vehicle'
             AND i.accepted_at IS NULL AND i.revoked_at IS NULL AND i.expires_at > now()
           ORDER BY i.id DESC"#,
        access.vehicle_id(),
        access.user_id(),
    )
    .fetch_all(executor)
    .await
}

/// Revokes an open invitation to the vehicle. False when there is no such one.
pub async fn revoke_of_vehicle(
    executor: impl PgExecutor<'_>,
    access: &VehicleAccess<impl OwnerOnly>,
    id: Uuid,
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE invitations SET revoked_at = now()
         WHERE id = $1 AND vehicle_id = $2 AND created_by = $3 AND kind = 'vehicle'
           AND accepted_at IS NULL AND revoked_at IS NULL AND expires_at > now()",
        id,
        access.vehicle_id(),
        access.user_id(),
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Revokes an invitation to the instance that is not used or revoked yet. `created_by`: only
/// if this user made it (`None`: anyone's, for admins). Returns its creator,
/// or `None` when there is no such invitation.
pub async fn revoke(
    executor: impl PgExecutor<'_>,
    id: Uuid,
    created_by: Option<Uuid>,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "UPDATE invitations SET revoked_at = now()
         WHERE id = $1 AND kind = 'instance' AND accepted_at IS NULL AND revoked_at IS NULL
           AND expires_at > now() AND ($2::uuid IS NULL OR created_by = $2)
         RETURNING created_by",
        id,
        created_by,
    )
    .fetch_optional(executor)
    .await
}

/// Revokes all open invitations of a user, of both kinds: when the account is disabled, its
/// password or TOTP is reset by an admin (it may be in the wrong hands).
/// Returns how many.
pub async fn revoke_all_of(
    executor: impl PgExecutor<'_>,
    created_by: Uuid,
) -> Result<u64, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE invitations SET revoked_at = now()
         WHERE id IN (SELECT id FROM invitations
                      WHERE created_by = $1 AND accepted_at IS NULL AND revoked_at IS NULL
                      ORDER BY id FOR UPDATE)",
        created_by,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected())
}

/// Revokes the open invitations to the instance of a user who may no longer
/// make any. Links to their vehicles stay. Returns how many.
pub async fn revoke_instance_of(
    executor: impl PgExecutor<'_>,
    created_by: Uuid,
) -> Result<u64, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE invitations SET revoked_at = now()
         WHERE id IN (SELECT id FROM invitations
                      WHERE created_by = $1 AND kind = 'instance' AND accepted_at IS NULL
                        AND revoked_at IS NULL
                      ORDER BY id FOR UPDATE)",
        created_by,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected())
}

/// Revokes all open invitations to vehicles: sharing by link was switched off.
/// Call it with the settings row locked. Returns how many.
pub async fn revoke_all_to_vehicles(executor: impl PgExecutor<'_>) -> Result<u64, sqlx::Error> {
    let done = sqlx::query!(
        "UPDATE invitations SET revoked_at = now()
         WHERE id IN (SELECT id FROM invitations
                      WHERE kind = 'vehicle' AND accepted_at IS NULL AND revoked_at IS NULL
                        AND expires_at > now()
                      ORDER BY id FOR UPDATE)"
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected())
}
