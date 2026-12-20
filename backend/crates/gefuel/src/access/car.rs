//! Access to one car (M1): the shape is fixed now, the extractor comes with
//! the car tables.
//!
//! - All car data lives under `/api/v1/cars/{car_id}/...`. `CarAccess<R>` loads
//!   the principal's role for that car: no role gives **404** (the car's
//!   existence is not revealed), a role that is too low gives 403.
//! - Database functions for car data take a `CarAccess` value, not a bare car
//!   ID, and that value can only be created here. Child rows are always fetched
//!   with `WHERE id = $1 AND car_id = $2`.
//! - An instance admin is not a member of other people's cars: no role, 404.

use std::marker::PhantomData;

use uuid::Uuid;

use crate::error::ApiError;

/// A user's role for a car. The order matters: each role can do everything
/// the ones before it can.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CarRole {
    ReadOnly,
    Member,
    Owner,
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
    role: CarRole,
    required: PhantomData<R>,
}

impl<R: Requirement> CarAccess<R> {
    #[must_use]
    pub fn car_id(&self) -> Uuid {
        self.car_id
    }

    #[must_use]
    pub fn role(&self) -> CarRole {
        self.role
    }

    /// The only constructor, for the extractor (M1): `role` is the principal's
    /// role for the car as loaded from the database, `None` without one.
    #[allow(dead_code)] // used by the `CarAccess` extractor, which arrives with the car tables
    pub(crate) fn grant(car_id: Uuid, role: Option<CarRole>) -> Result<Self, ApiError> {
        match role {
            None => Err(ApiError::NotFound),
            Some(role) if role < R::MINIMUM => Err(ApiError::Forbidden),
            Some(role) => Ok(Self {
                car_id,
                role,
                required: PhantomData,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome<R: Requirement>(role: Option<CarRole>) -> &'static str {
        CarAccess::<R>::grant(Uuid::nil(), role)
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
}
