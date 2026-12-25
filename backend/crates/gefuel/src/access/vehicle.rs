//! Access to one vehicle.
//!
//! - All vehicle data lives under `/api/v1/vehicles/{vehicle_id}/...`. `VehicleAccess<R>` loads
//!   the principal's role for that vehicle: no role gives **404** (the vehicle's
//!   existence is not revealed), a role that is too low gives 403.
//! - Database functions for vehicle data take a `VehicleAccess` value, not a bare vehicle
//!   ID, and that value can only be created here. Child rows are always fetched
//!   with `WHERE id = $1 AND vehicle_id = $2`.
//! - An instance admin is not a member of other people's vehicles: no role, 404.
//! - Roles come from the database view `vehicle_access` (owner from `vehicles`,
//!   members from `vehicle_members`; deleted vehicles are seen by nobody).

use std::{collections::HashMap, marker::PhantomData};

use axum::{
    extract::{FromRequestParts, Path},
    http::request::Parts,
};
use sqlx::PgExecutor;
use uuid::Uuid;

use crate::{access::CurrentUser, db, error::ApiError, web::AppState};

/// The name of the path parameter that holds the vehicle's ID in every vehicle route.
pub const VEHICLE_ID_PARAM: &str = "vehicle_id";

/// A user's role for a vehicle. The order matters: each role can do everything
/// the ones before it can.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum VehicleRole {
    ReadOnly,
    Member,
    Owner,
}

impl VehicleRole {
    /// As stored and sent by the API.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "read_only",
            Self::Member => "member",
            Self::Owner => "owner",
        }
    }

    #[must_use]
    pub fn parse(stored: &str) -> Option<Self> {
        match stored {
            "read_only" => Some(Self::ReadOnly),
            "member" => Some(Self::Member),
            "owner" => Some(Self::Owner),
            _ => None,
        }
    }
}

/// The role of someone a vehicle is shared with. The owner is no member: that
/// changes only with a transfer.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum MemberRole {
    /// Sees the vehicle, its stops and statistics.
    ReadOnly,
    /// Also adds, edits and deletes stops.
    Member,
}

impl MemberRole {
    /// As stored and sent by the API.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        VehicleRole::from(self).as_str()
    }

    #[must_use]
    pub fn parse(stored: &str) -> Option<Self> {
        match stored {
            "read_only" => Some(Self::ReadOnly),
            "member" => Some(Self::Member),
            _ => None,
        }
    }
}

impl From<MemberRole> for VehicleRole {
    fn from(role: MemberRole) -> Self {
        match role {
            MemberRole::ReadOnly => Self::ReadOnly,
            MemberRole::Member => Self::Member,
        }
    }
}

/// What an endpoint needs; see the role table in the architecture (section 7).
pub trait Requirement {
    const MINIMUM: VehicleRole;
}

/// See the vehicle, its stops and statistics; export.
#[derive(Debug, Clone, Copy)]
pub struct Read;
/// Add, edit and delete stops.
#[derive(Debug, Clone, Copy)]
pub struct Write;
/// Edit the vehicle and its plates, share, transfer, delete.
#[derive(Debug, Clone, Copy)]
pub struct Own;

impl Requirement for Read {
    const MINIMUM: VehicleRole = VehicleRole::ReadOnly;
}
impl Requirement for Write {
    const MINIMUM: VehicleRole = VehicleRole::Member;
}
impl Requirement for Own {
    const MINIMUM: VehicleRole = VehicleRole::Owner;
}

/// Proof that the principal may do `R` with this vehicle.
#[derive(Debug, Clone, Copy)]
pub struct VehicleAccess<R: Requirement> {
    vehicle_id: Uuid,
    user_id: Uuid,
    role: VehicleRole,
    required: PhantomData<R>,
}

impl<R: Requirement> VehicleAccess<R> {
    #[must_use]
    pub fn vehicle_id(&self) -> Uuid {
        self.vehicle_id
    }

    /// The user the access was granted to.
    #[must_use]
    pub fn user_id(&self) -> Uuid {
        self.user_id
    }

    #[must_use]
    pub fn role(&self) -> VehicleRole {
        self.role
    }

    /// For a vehicle named in the body instead of the path (an import): the role is loaded for the
    /// signed-in user as the extractor does, with the same answers.
    pub async fn load(
        executor: impl PgExecutor<'_>,
        vehicle_id: Uuid,
        user: &CurrentUser,
    ) -> Result<Self, ApiError> {
        let role = db::vehicles::role(executor, vehicle_id, user.id()).await?;
        Self::grant(vehicle_id, user.id(), role)
    }

    /// The only constructor: `role` is the principal's
    /// role for the vehicle as loaded from the database, `None` without one.
    fn grant(vehicle_id: Uuid, user_id: Uuid, role: Option<VehicleRole>) -> Result<Self, ApiError> {
        match role {
            None => Err(ApiError::NotFound),
            Some(role) if role < R::MINIMUM => Err(ApiError::Forbidden),
            Some(role) => Ok(Self {
                vehicle_id,
                user_id,
                role,
                required: PhantomData,
            }),
        }
    }
}

/// Reads the vehicle ID from the path (`{vehicle_id}`), then the signed-in user's role
/// for that vehicle. A vehicle ID that is no UUID is simply not found.
impl<R: Requirement + Send + Sync> FromRequestParts<AppState> for VehicleAccess<R> {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let user = CurrentUser::from_request_parts(parts, state).await?;
        let Path(params) = Path::<HashMap<String, String>>::from_request_parts(parts, state)
            .await
            .map_err(|_| ApiError::NotFound)?;
        let vehicle_id = params
            .get(VEHICLE_ID_PARAM)
            .and_then(|id| Uuid::parse_str(id).ok())
            .ok_or(ApiError::NotFound)?;
        Self::load(&state.pool, vehicle_id, &user).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome<R: Requirement>(role: Option<VehicleRole>) -> &'static str {
        VehicleAccess::<R>::grant(Uuid::nil(), Uuid::nil(), role)
            .err()
            .map_or("ok", |error| error.code())
    }

    #[test]
    fn the_role_matrix() {
        use VehicleRole::{Member, Owner, ReadOnly};
        let roles = [None, Some(ReadOnly), Some(Member), Some(Owner)];
        let read: Vec<_> = roles.iter().map(|r| outcome::<Read>(*r)).collect();
        let write: Vec<_> = roles.iter().map(|r| outcome::<Write>(*r)).collect();
        let own: Vec<_> = roles.iter().map(|r| outcome::<Own>(*r)).collect();
        assert_eq!(read, ["not_found", "ok", "ok", "ok"]);
        assert_eq!(write, ["not_found", "forbidden", "ok", "ok"]);
        assert_eq!(own, ["not_found", "forbidden", "forbidden", "ok"]);
    }

    #[test]
    fn roles_round_trip() {
        for role in [
            VehicleRole::ReadOnly,
            VehicleRole::Member,
            VehicleRole::Owner,
        ] {
            assert_eq!(VehicleRole::parse(role.as_str()), Some(role));
        }
        assert_eq!(VehicleRole::parse("admin"), None);
        for role in [MemberRole::ReadOnly, MemberRole::Member] {
            assert_eq!(MemberRole::parse(role.as_str()), Some(role));
        }
        assert_eq!(MemberRole::parse("owner"), None);
    }
}
