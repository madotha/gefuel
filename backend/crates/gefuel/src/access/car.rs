//! Access to one car.
//!
//! - All car data lives under `/api/v1/cars/{car_id}/...`. `CarAccess<R>` loads
//!   the principal's role for that car: no role gives **404** (the car's
//!   existence is not revealed), a role that is too low gives 403.
//! - Database functions for car data take a `CarAccess` value, not a bare car
//!   ID, and that value can only be created here. Child rows are always fetched
//!   with `WHERE id = $1 AND car_id = $2`.
//! - An instance admin is not a member of other people's cars: no role, 404.
//! - Roles come from the database view `car_access` (owner from `cars`,
//!   members from `car_members`; deleted cars are seen by nobody).

use std::{collections::HashMap, marker::PhantomData};

use axum::{
    extract::{FromRequestParts, Path},
    http::request::Parts,
};
use uuid::Uuid;

use crate::{access::CurrentUser, db, error::ApiError, web::AppState};

/// The name of the path parameter that holds the car's ID in every car route.
pub const CAR_ID_PARAM: &str = "car_id";

/// A user's role for a car. The order matters: each role can do everything
/// the ones before it can.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CarRole {
    ReadOnly,
    Member,
    Owner,
}

impl CarRole {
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

/// What an endpoint needs; see the role table in the architecture (section 7).
pub trait Requirement {
    const MINIMUM: CarRole;
}

/// See the car, its stops and statistics; export.
#[derive(Debug, Clone, Copy)]
pub struct Read;
/// Add, edit and delete stops.
#[derive(Debug, Clone, Copy)]
pub struct Write;
/// Edit the car and its plates, share, transfer, delete.
#[derive(Debug, Clone, Copy)]
pub struct Own;

impl Requirement for Read {
    const MINIMUM: CarRole = CarRole::ReadOnly;
}
impl Requirement for Write {
    const MINIMUM: CarRole = CarRole::Member;
}
impl Requirement for Own {
    const MINIMUM: CarRole = CarRole::Owner;
}

/// Proof that the principal may do `R` with this car.
#[derive(Debug, Clone, Copy)]
pub struct CarAccess<R: Requirement> {
    car_id: Uuid,
    user_id: Uuid,
    role: CarRole,
    required: PhantomData<R>,
}

impl<R: Requirement> CarAccess<R> {
    #[must_use]
    pub fn car_id(&self) -> Uuid {
        self.car_id
    }

    /// The user the access was granted to.
    #[must_use]
    pub fn user_id(&self) -> Uuid {
        self.user_id
    }

    #[must_use]
    pub fn role(&self) -> CarRole {
        self.role
    }

    /// The only constructor, for the extractor: `role` is the principal's
    /// role for the car as loaded from the database, `None` without one.
    fn grant(car_id: Uuid, user_id: Uuid, role: Option<CarRole>) -> Result<Self, ApiError> {
        match role {
            None => Err(ApiError::NotFound),
            Some(role) if role < R::MINIMUM => Err(ApiError::Forbidden),
            Some(role) => Ok(Self {
                car_id,
                user_id,
                role,
                required: PhantomData,
            }),
        }
    }
}

/// Reads the car ID from the path (`{car_id}`), then the signed-in user's role
/// for that car. A car ID that is no UUID is simply not found.
impl<R: Requirement + Send + Sync> FromRequestParts<AppState> for CarAccess<R> {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, ApiError> {
        let user = CurrentUser::from_request_parts(parts, state).await?;
        let Path(params) = Path::<HashMap<String, String>>::from_request_parts(parts, state)
            .await
            .map_err(|_| ApiError::NotFound)?;
        let car_id = params
            .get(CAR_ID_PARAM)
            .and_then(|id| Uuid::parse_str(id).ok())
            .ok_or(ApiError::NotFound)?;
        let role = db::cars::role(&state.pool, car_id, user.id()).await?;
        Self::grant(car_id, user.id(), role)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome<R: Requirement>(role: Option<CarRole>) -> &'static str {
        CarAccess::<R>::grant(Uuid::nil(), Uuid::nil(), role)
            .err()
            .map_or("ok", |error| error.code())
    }

    #[test]
    fn the_role_matrix() {
        use CarRole::{Member, Owner, ReadOnly};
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
        for role in [CarRole::ReadOnly, CarRole::Member, CarRole::Owner] {
            assert_eq!(CarRole::parse(role.as_str()), Some(role));
        }
        assert_eq!(CarRole::parse("admin"), None);
    }
}
