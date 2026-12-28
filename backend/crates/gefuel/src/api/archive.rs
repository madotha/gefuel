//! `/vehicles/{vehicle_id}/archive` and `/reactivate`: a vehicle that was sold or scrapped.
//!
//! - Only the owner, at any time, and back again. In the archive everything can still be read by
//!   everyone who sees the vehicle, and nothing can be changed: that is decided in one place,
//!   `access::vehicle`.
//! - Its plans rest ([`crate::reminders`]), and open links to it lead nowhere meanwhile. The members find it in
//!   their inbox.
//! - A mistaken tap that is taken back changes nothing for anybody: nothing is thrown away when a vehicle is
//!   archived, only left out while it is.
//! - Like every change of a vehicle both lock its row first, then the people: a stop or cost that is being
//!   written is there before the vehicle is archived, or it finds the vehicle archived.

use axum::{Json, extract::State};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::{
    access::vehicle::{OwnAlways, Requirement, VEHICLE_ARCHIVED, VehicleAccess},
    api::{
        costs::{parse_amount, parse_day},
        extract::ApiJson,
        fuel_stops::{money, number, parse_odometer},
        vehicles::{VehicleResponse, date_text, decimal_text},
    },
    currency,
    db::{
        self,
        audit::Action,
        vehicles::{Archive, Vehicle},
    },
    error::{ApiError, FieldError, ProblemDoc},
    reminders,
    web::AppState,
};

/// Why a vehicle is in the archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ArchiveReason {
    Sold,
    Scrapped,
    Other,
}

impl ArchiveReason {
    fn as_str(self) -> &'static str {
        match self {
            Self::Sold => "sold",
            Self::Scrapped => "scrapped",
            Self::Other => "other",
        }
    }

    fn parse(stored: &str) -> Self {
        match stored {
            "sold" => Self::Sold,
            "scrapped" => Self::Scrapped,
            _ => Self::Other,
        }
    }
}

/// What was typed when the vehicle was archived.
#[derive(Debug, Serialize, ToSchema)]
pub struct ArchivedInfo {
    pub reason: ArchiveReason,
    /// `YYYY-MM-DD`: the day it was sold or scrapped.
    #[schema(format = Date)]
    pub date: String,
    /// The last reading of the odometer, in kilometres, decimal string.
    pub odometer_km: Option<String>,
    /// In the vehicle's currency, with its decimals; only with `sold`. In no statistics.
    pub sale_price: Option<String>,
}

impl ArchivedInfo {
    pub(super) fn of(vehicle: &Vehicle) -> Option<Self> {
        Some(Self {
            date: date_text(vehicle.archived_on?),
            reason: ArchiveReason::parse(vehicle.archive_reason.as_deref()?),
            odometer_km: vehicle.archive_odometer_km.map(decimal_text),
            sale_price: vehicle
                .sale_price
                .map(|price| money(price, &vehicle.currency)),
        })
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ArchiveVehicle {
    /// The `version` of the vehicle as read.
    pub version: i32,
    pub reason: ArchiveReason,
    /// `YYYY-MM-DD`, not after today and not before the newest fuel stop.
    #[schema(format = Date)]
    pub date: String,
    /// Kilometres as a decimal string, up to 1 decimal, not below any fuel stop.
    #[serde(default)]
    pub odometer_km: Option<String>,
    /// Decimal string in the vehicle's currency, 0 or more, up to its decimals. Only with `sold`.
    #[serde(default)]
    pub sale_price: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReactivateVehicle {
    /// The `version` of the vehicle as read.
    pub version: i32,
}

/// The vehicle as it is now, while its row is locked.
async fn load<R: Requirement>(
    conn: &mut PgConnection,
    access: &VehicleAccess<R>,
) -> Result<(Vehicle, VehicleResponse), ApiError> {
    let vehicle = db::vehicles::get(&mut *conn, access)
        .await?
        .ok_or(ApiError::NotFound)?;
    let plates = db::vehicles::plates(conn, access).await?;
    let response = VehicleResponse::new(vehicle.clone(), plates)?;
    Ok((vehicle, response))
}

fn conflict(current: &VehicleResponse) -> ApiError {
    serde_json::to_value(current).map_or_else(ApiError::internal, |current| {
        ApiError::VersionConflict(Box::new(current))
    })
}

impl ArchiveVehicle {
    /// Whether the vehicle is archived with just these values: the same request again.
    fn is_repeat(&self, vehicle: &Vehicle) -> bool {
        let same = |typed: Option<&str>, stored: Option<Decimal>| match typed {
            None => stored.is_none(),
            Some(typed) => number(typed).is_ok_and(|typed| Some(typed) == stored),
        };
        vehicle.archive_reason.as_deref() == Some(self.reason.as_str())
            && vehicle.archived_on.map(date_text).as_ref() == Some(&self.date)
            && same(self.odometer_km.as_deref(), vehicle.archive_odometer_km)
            && same(self.sale_price.as_deref(), vehicle.sale_price)
    }

    /// Everything that is checked, every rejected field at once.
    async fn check(
        &self,
        conn: &mut PgConnection,
        access: &VehicleAccess<OwnAlways>,
        currency: &str,
    ) -> Result<Archive, ApiError> {
        let today = db::inbox::viewer(&mut *conn, access.user_id()).await?.today;
        let stops = db::vehicles::stops_until(conn, access).await?;
        let day = parse_day(&self.date).and_then(|day| {
            if day > today {
                Err("out_of_range")
            } else if stops.date.is_some_and(|last| day < last) {
                Err("before_last_stop")
            } else {
                Ok(day)
            }
        });
        let odometer = self.odometer_km.as_deref().map(|typed| {
            let km = parse_odometer(typed)?;
            if stops.odometer_km.is_some_and(|last| km < last) {
                return Err("below_last_stop");
            }
            Ok(km)
        });
        let price = self.sale_price.as_deref().map(|typed| {
            if self.reason != ArchiveReason::Sold {
                return Err("not_allowed");
            }
            let decimals = currency::decimals(currency);
            parse_amount(
                typed,
                decimals.unwrap_or(gefuel_calc::pricing::MAX_CURRENCY_DECIMALS),
            )
        });
        let mut errors = Vec::new();
        let mut refuse = |field, code| errors.push(FieldError::new(field, code));
        let day = day.map_err(|code| refuse("date", code)).ok();
        let mut value = |field, typed: Option<Result<Decimal, &'static str>>| {
            typed.and_then(|typed| typed.map_err(|code| refuse(field, code)).ok())
        };
        let odometer_km = value("odometer_km", odometer);
        let sale_price = value("sale_price", price);
        match day {
            Some(on) if errors.is_empty() => Ok(Archive {
                on,
                reason: self.reason.as_str(),
                odometer_km,
                sale_price,
            }),
            _ => Err(ApiError::Validation(errors)),
        }
    }
}

/// Archives the vehicle (owner only): it was sold or scrapped. Can be taken back at any time with
/// `POST /vehicles/{vehicle_id}/reactivate`. Archived already with the same values it is answered as it is,
/// whatever the `version`, so a repeat is safe.
///
/// From then on it can only be read, by everyone who sees it. What would change something of it answers
/// `409 vehicle_archived`; what still works: a new fuel stop that waited on a phone, deleting the vehicle, taking
/// access or rights away from a member, leaving, and one's own settings for it. Its plans rest: no reminders, no
/// payments entered by the app, no contracts renewed. Open links to it lead nowhere meanwhile. It is nobody's default
/// vehicle any more. The members are told in their inbox.
///
/// `GET /vehicles/{vehicle_id}/plans` names what is still open before (contracts, dates); costs may be later than
/// the day of the archive (a last bill), fuel stops may not.
#[utoipa::path(
    post,
    path = "/vehicles/{vehicle_id}/archive",
    operation_id = "archive_vehicle",
    tag = "vehicles",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    request_body = ArchiveVehicle,
    responses(
        (status = 200, description = "The vehicle with `archived` and a new `version`", body = VehicleResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: only the owner archives the vehicle", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`version_conflict`: changed in the meantime (`current` holds the vehicle as it is now); `vehicle_archived`: it is archived already with other values, to change them reactivate it first", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`date`: `invalid`, `out_of_range` (after today where the user is, or before 1886), `before_last_stop`; `odometer_km`: `invalid`, `too_many_decimals`, `out_of_range`, `below_last_stop`; `sale_price`: `invalid`, `out_of_range` (below 0), `too_many_decimals`, `too_large`, `not_allowed` (another reason than `sold`); `body`: `invalid` (also an unknown reason)", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn archive(
    State(state): State<AppState>,
    access: VehicleAccess<OwnAlways>,
    ApiJson(body): ApiJson<ArchiveVehicle>,
) -> Result<Json<VehicleResponse>, ApiError> {
    let mut tx = state.pool.begin().await?;
    let archived = access.lock(&mut *tx).await?;
    let (before, current) = load(&mut tx, &access).await?;
    if archived {
        return if body.is_repeat(&before) {
            Ok(Json(current))
        } else {
            Err(VEHICLE_ARCHIVED)
        };
    }
    if before.version != body.version {
        return Err(conflict(&current));
    }
    let archive = body.check(&mut tx, &access, &before.currency).await?;
    db::members::lock_people(&mut *tx, &access).await?;
    db::vehicles::archive(&mut tx, &access, &archive).await?;
    let (vehicle_id, owner) = (access.vehicle_id(), access.user_id());
    db::inbox::tell_archived(&mut tx, vehicle_id, owner).await?;
    let mut fields = vec!["reason", "date"];
    fields.extend(archive.odometer_km.map(|_| "odometer_km"));
    fields.extend(archive.sale_price.map(|_| "sale_price"));
    db::audit::record(
        &mut *tx,
        Some(owner),
        Action::VehicleArchived,
        Some(("vehicle", vehicle_id)),
        json!({ "fields": fields }),
    )
    .await?;
    let (_, vehicle) = load(&mut tx, &access).await?;
    tx.commit().await?;
    Ok(Json(vehicle))
}

/// Takes the vehicle back into use (owner only). What was typed when it was archived goes. A vehicle that is in
/// use is answered as it is, whatever the `version`, so a repeat is safe.
///
/// Plans that came due meanwhile are due, and everyone with reminders is told once. Payments the app enters by itself
/// are not caught up: those after the day it was archived and before today are left out, one from before that was not
/// entered yet still is. Links work again until they run out. The vehicle becomes the default vehicle of everyone who
/// has none and sees no other; taken back within a day, of everyone who had it before, and only members who have
/// read that it was archived are told.
#[utoipa::path(
    post,
    path = "/vehicles/{vehicle_id}/reactivate",
    operation_id = "reactivate_vehicle",
    tag = "vehicles",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    request_body = ReactivateVehicle,
    responses(
        (status = 200, description = "The vehicle, `archived` is `null`", body = VehicleResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: only the owner reactivates the vehicle", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`version_conflict`: changed in the meantime (`current` holds the vehicle as it is now)", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`body`: `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn reactivate(
    State(state): State<AppState>,
    access: VehicleAccess<OwnAlways>,
    ApiJson(body): ApiJson<ReactivateVehicle>,
) -> Result<Json<VehicleResponse>, ApiError> {
    let mut tx = state.pool.begin().await?;
    let archived = access.lock(&mut *tx).await?;
    let (before, current) = load(&mut tx, &access).await?;
    if !archived {
        return Ok(Json(current));
    }
    if before.version != body.version {
        return Err(conflict(&current));
    }
    db::members::lock_people(&mut *tx, &access).await?;
    let (vehicle_id, owner) = (access.vehicle_id(), access.user_id());
    let now = OffsetDateTime::now_utc();
    let soon = reminders::reactivate(&mut tx, vehicle_id, owner, now).await?;
    db::vehicles::give_back_defaults(&mut tx, &access, soon).await?;
    db::inbox::tell_reactivated(&mut tx, vehicle_id, owner, soon).await?;
    db::audit::record(
        &mut *tx,
        Some(owner),
        Action::VehicleReactivated,
        Some(("vehicle", vehicle_id)),
        json!({}),
    )
    .await?;
    let (_, vehicle) = load(&mut tx, &access).await?;
    tx.commit().await?;
    Ok(Json(vehicle))
}
