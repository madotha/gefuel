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
//! - An archived vehicle can be read and nothing else: every requirement is refused there with `409
//!   vehicle_archived`, unless its type says otherwise ([`Requirement::IN_ARCHIVE`]). So a new route that
//!   writes is refused without doing anything for it. Whoever locks the vehicle checks it again.

use std::{collections::HashMap, marker::PhantomData};

use axum::{
    extract::{FromRequestParts, Path},
    http::request::Parts,
};
use sqlx::PgExecutor;
use time::{Date, OffsetDateTime};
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
    /// Whether it can be done with an archived vehicle, too.
    const IN_ARCHIVE: bool = false;
}

/// What only the owner may do.
pub trait OwnerOnly: Requirement {}

/// See the vehicle, its stops and statistics; export; one's own settings for it; leave it.
#[derive(Debug, Clone, Copy)]
pub struct Read;
/// Add, edit and delete stops.
#[derive(Debug, Clone, Copy)]
pub struct Write;
/// Log a new stop. Also in the archive, but only one from before: [`VehicleAccess::for_stop`].
#[derive(Debug, Clone, Copy)]
pub struct LogStop;
/// Edit the vehicle and its plates, share, transfer, archive.
#[derive(Debug, Clone, Copy)]
pub struct Own;
/// What the owner can do with an archived vehicle, too: reactivate and delete it, take access away.
#[derive(Debug, Clone, Copy)]
pub struct OwnAlways;

impl Requirement for Read {
    const MINIMUM: VehicleRole = VehicleRole::ReadOnly;
    const IN_ARCHIVE: bool = true;
}
impl Requirement for Write {
    const MINIMUM: VehicleRole = VehicleRole::Member;
}
impl Requirement for LogStop {
    const MINIMUM: VehicleRole = VehicleRole::Member;
    const IN_ARCHIVE: bool = true;
}
impl Requirement for Own {
    const MINIMUM: VehicleRole = VehicleRole::Owner;
}
impl Requirement for OwnAlways {
    const MINIMUM: VehicleRole = VehicleRole::Owner;
    const IN_ARCHIVE: bool = true;
}
impl OwnerOnly for Own {}
impl OwnerOnly for OwnAlways {}

/// The answer to everything that cannot be done with an archived vehicle.
pub const VEHICLE_ARCHIVED: ApiError = ApiError::Conflict("vehicle_archived");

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
        // A key for one vehicle does not even learn that there are others.
        if !user.0.reaches(vehicle_id) {
            return Err(ApiError::NotFound);
        }
        let standing = db::vehicles::standing(executor, vehicle_id, user.id()).await?;
        Self::grant(vehicle_id, user.id(), standing)
    }

    /// The only constructor: the principal's role for the vehicle and whether it is archived, as
    /// loaded from the database, `None` without a role.
    fn grant(
        vehicle_id: Uuid,
        user_id: Uuid,
        standing: Option<(VehicleRole, bool)>,
    ) -> Result<Self, ApiError> {
        let (role, archived) = standing.ok_or(ApiError::NotFound)?;
        Self::check(role, archived)?;
        Ok(Self {
            vehicle_id,
            user_id,
            role,
            required: PhantomData,
        })
    }

    /// Whether `R` allows this; asked again with what is true once the vehicle is locked.
    pub fn check(role: VehicleRole, archived: bool) -> Result<(), ApiError> {
        if role < R::MINIMUM {
            Err(ApiError::Forbidden)
        } else if archived && !R::IN_ARCHIVE {
            Err(VEHICLE_ARCHIVED)
        } else {
            Ok(())
        }
    }
}

impl<R: OwnerOnly> VehicleAccess<R> {
    /// Locks the vehicle's row until the transaction ends, for a change by its owner; returns whether it is
    /// archived. Refused when the vehicle is gone or somebody else's by now, or archived and `R` does
    /// not allow that.
    pub async fn lock(&self, executor: impl PgExecutor<'_>) -> Result<bool, ApiError> {
        let archived = db::vehicles::lock_for_edit(executor, self)
            .await?
            .ok_or(ApiError::NotFound)?;
        Self::check(VehicleRole::Owner, archived)?;
        Ok(archived)
    }
}

/// Since when a vehicle is archived.
#[derive(Debug, Clone, Copy)]
pub struct Archived {
    /// The day that was typed.
    pub on: Date,
    /// When it was done.
    pub at: OffsetDateTime,
}

/// When the client made this ID, by its own clock; only a `UUIDv7` tells.
fn made_at(id: Uuid) -> Option<OffsetDateTime> {
    let (seconds, nanoseconds) = id.get_timestamp()?.to_unix();
    let nanoseconds = i128::from(seconds) * 1_000_000_000 + i128::from(nanoseconds);
    OffsetDateTime::from_unix_timestamp_nanos(nanoseconds).ok()
}

impl VehicleAccess<LogStop> {
    /// The right to store a new stop of this instant (with the offset it was entered in). `id`: the one the client
    /// made. `archived`: read with the vehicle locked.
    ///
    /// An archived vehicle takes only what was typed before it was archived and waited on a phone without a
    /// connection, because that may be the only copy: the ID says when it was typed, the stop is from before that
    /// moment, and its day is not after the one of the archive.
    pub fn for_stop(
        self,
        occurred_at: OffsetDateTime,
        id: Option<Uuid>,
        archived: Option<Archived>,
    ) -> Result<VehicleAccess<Write>, ApiError> {
        if let Some(archived) = archived {
            let waited = id
                .and_then(made_at)
                .is_some_and(|made_at| made_at <= archived.at);
            if !waited || occurred_at > archived.at || occurred_at.date() > archived.on {
                return Err(VEHICLE_ARCHIVED);
            }
        }
        Ok(VehicleAccess {
            vehicle_id: self.vehicle_id,
            user_id: self.user_id,
            role: self.role,
            required: PhantomData,
        })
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
        standing::<R>(role.map(|role| (role, false)))
    }

    fn standing<R: Requirement>(standing: Option<(VehicleRole, bool)>) -> &'static str {
        VehicleAccess::<R>::grant(Uuid::nil(), Uuid::nil(), standing)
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
    fn in_the_archive_only_what_says_so() {
        use VehicleRole::{Member, Owner, ReadOnly};
        let roles = [None, Some(ReadOnly), Some(Member), Some(Owner)];
        let all = |outcome: fn(Option<(VehicleRole, bool)>) -> &'static str| {
            roles.map(|role| outcome(role.map(|role| (role, true))))
        };
        let refused = "vehicle_archived";
        assert_eq!(all(standing::<Read>), ["not_found", "ok", "ok", "ok"]);
        assert_eq!(
            all(standing::<Write>),
            ["not_found", "forbidden", refused, refused]
        );
        assert_eq!(
            all(standing::<LogStop>),
            ["not_found", "forbidden", "ok", "ok"]
        );
        assert_eq!(
            all(standing::<Own>),
            ["not_found", "forbidden", "forbidden", refused]
        );
        assert_eq!(
            all(standing::<OwnAlways>),
            ["not_found", "forbidden", "forbidden", "ok"]
        );
    }

    #[test]
    fn an_archived_vehicle_takes_only_stops_that_waited() {
        use time::macros::{date, datetime};
        let id = |made: OffsetDateTime| {
            let seconds = u64::try_from(made.unix_timestamp()).unwrap();
            Uuid::new_v7(uuid::Timestamp::from_unix(uuid::NoContext, seconds, 0))
        };
        let archived = Archived {
            on: date!(2026 - 03 - 08),
            at: datetime!(2026-03-10 12:00 UTC),
        };
        let take = |occurred_at, id, archived| {
            let role = Some((VehicleRole::Member, true));
            let access = VehicleAccess::<LogStop>::grant(Uuid::nil(), Uuid::nil(), role).unwrap();
            access.for_stop(occurred_at, id, archived).is_ok()
        };
        let before = Some(id(datetime!(2026-03-10 11:59 UTC)));
        let after = Some(id(datetime!(2026-03-10 12:01 UTC)));
        let stop = datetime!(2026-03-08 23:59 +02:00);
        assert!(take(stop, after, None) && take(stop, None, None));
        assert!(take(stop, before, Some(archived)));
        // Typed afterwards, or nobody knows when.
        assert!(!take(stop, after, Some(archived)));
        assert!(!take(stop, None, Some(archived)));
        assert!(!take(stop, Some(Uuid::nil()), Some(archived)));
        // The next day where it was entered; and later on the day of the archive itself.
        assert!(!take(
            datetime!(2026-03-09 00:01 +02:00),
            before,
            Some(archived)
        ));
        let today = Archived {
            on: date!(2026 - 03 - 10),
            ..archived
        };
        assert!(take(datetime!(2026-03-10 12:00 UTC), before, Some(today)));
        assert!(!take(datetime!(2026-03-10 12:01 UTC), before, Some(today)));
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
