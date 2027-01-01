//! `/vehicles`: the user's vehicles and their plates.
//!
//! - Every route below `/vehicles/{vehicle_id}` takes a [`VehicleAccess`]: no role gives
//!   404 (the vehicle's existence is not revealed), a role that is too low 403.
//!   See the role table in the architecture (section 7).
//! - The list shows the vehicles the user owns or is a member of, with the user's
//!   role. An instance admin sees only their own vehicles like everyone else.
//! - Edits send the `version` they read; another version gives `409
//!   version_conflict` with the current vehicle.
//! - Audit entries name the vehicle by ID only: admins read the audit log, and
//!   never see a vehicle's contents.

use std::collections::HashMap;

use axum::{Json, extract::State, http::StatusCode};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use time::{Date, Month, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    access::{
        CurrentUser,
        vehicle::{Own, OwnAlways, OwnerOnly, Read, VehicleAccess, VehicleRole},
    },
    api::{
        archive::ArchivedInfo,
        extract::{ApiJson, ApiPath},
    },
    board::{Board, ChangeBoard},
    currency,
    db::{
        self,
        audit::Action,
        limits,
        vehicles::{Imported, Plate, Vehicle, VehicleFields},
    },
    error::{ApiError, FieldError, ProblemDoc},
    text,
    web::AppState,
};

/// Longest vehicle name, in characters.
pub const NAME_MAX: usize = 100;
/// Longest name of another fuel, in characters (after trimming).
pub const FUEL_TYPE_OTHER_MAX: usize = 50;
/// Longest plate, in characters (after trimming).
pub const PLATE_MAX: usize = 20;
/// Longest plate note, in characters.
pub const PLATE_NOTE_MAX: usize = 100;
/// Plates one vehicle may have.
pub const MAX_PLATES: i64 = 10;
/// Largest tank, in litres.
pub const TANK_MAX_L: Decimal = Decimal::from_parts(1000, 0, 0, false, 0);
/// Odometer readings are below this (`NUMERIC(8,1)`).
pub const ODOMETER_LIMIT_KM: Decimal = Decimal::from_parts(10_000_000, 0, 0, false, 0);

/// The coarse type of a vehicle, for clients up to 0.2.0, which know only these
/// values. Newer clients use [`VehicleKind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum VehicleType {
    Car,
    Motorbike,
    /// Mopeds and scooters.
    Moped,
    Van,
    Other,
}

impl VehicleType {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        VehicleKind::from(self).as_str()
    }
}

/// The kind of vehicle. It only chooses the icon and never affects a
/// calculation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum VehicleKind {
    #[default]
    Car,
    Compact,
    Sedan,
    Estate,
    Suv,
    /// Convertibles and sports cars.
    Convertible,
    /// Minivans and minibuses.
    Minivan,
    Pickup,
    Van,
    Camper,
    Truck,
    Tractor,
    Motorbike,
    /// Mopeds and scooters.
    Moped,
    Other,
}

impl VehicleKind {
    pub const ALL: [Self; 15] = [
        Self::Car,
        Self::Compact,
        Self::Sedan,
        Self::Estate,
        Self::Suv,
        Self::Convertible,
        Self::Minivan,
        Self::Pickup,
        Self::Van,
        Self::Camper,
        Self::Truck,
        Self::Tractor,
        Self::Motorbike,
        Self::Moped,
        Self::Other,
    ];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Car => "car",
            Self::Compact => "compact",
            Self::Sedan => "sedan",
            Self::Estate => "estate",
            Self::Suv => "suv",
            Self::Convertible => "convertible",
            Self::Minivan => "minivan",
            Self::Pickup => "pickup",
            Self::Van => "van",
            Self::Camper => "camper",
            Self::Truck => "truck",
            Self::Tractor => "tractor",
            Self::Motorbike => "motorbike",
            Self::Moped => "moped",
            Self::Other => "other",
        }
    }

    fn parse(stored: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == stored)
            .unwrap_or(Self::Other)
    }

    /// The coarse type it belongs to (the database checks the same pairs).
    #[must_use]
    pub fn vehicle_type(self) -> VehicleType {
        match self {
            Self::Car
            | Self::Compact
            | Self::Sedan
            | Self::Estate
            | Self::Suv
            | Self::Convertible
            | Self::Minivan
            | Self::Pickup => VehicleType::Car,
            Self::Van | Self::Camper => VehicleType::Van,
            Self::Motorbike => VehicleType::Motorbike,
            Self::Moped => VehicleType::Moped,
            Self::Truck | Self::Tractor | Self::Other => VehicleType::Other,
        }
    }

    /// Writes the two columns: the coarse type release 0.2.0 knows, and the kind
    /// only where the type does not say it already.
    fn store(self, fields: &mut VehicleFields) {
        let coarse = self.vehicle_type();
        fields.vehicle_type = coarse.as_str();
        fields.vehicle_kind = (Self::from(coarse) != self).then(|| self.as_str());
    }

    /// What a request asks for: the kind, or the coarse type from a client that
    /// does not know kinds. Such a client sends back the type it was shown, so a
    /// type that still fits keeps the finer kind of `current`; only another type
    /// replaces it. `None`: the request names neither.
    fn requested(
        kind: Option<Self>,
        coarse: Option<VehicleType>,
        current: Option<Self>,
    ) -> Option<Self> {
        kind.or_else(|| {
            coarse.map(|coarse| {
                current
                    .filter(|current| current.vehicle_type() == coarse)
                    .unwrap_or_else(|| coarse.into())
            })
        })
    }
}

impl From<VehicleType> for VehicleKind {
    fn from(coarse: VehicleType) -> Self {
        match coarse {
            VehicleType::Car => Self::Car,
            VehicleType::Motorbike => Self::Motorbike,
            VehicleType::Moped => Self::Moped,
            VehicleType::Van => Self::Van,
            VehicleType::Other => Self::Other,
        }
    }
}

/// What the vehicle runs on. `electric` joins with kWh support.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FuelType {
    Petrol,
    Diesel,
    Lpg,
    Cng,
    Other,
}

impl FuelType {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Petrol => "petrol",
            Self::Diesel => "diesel",
            Self::Lpg => "lpg",
            Self::Cng => "cng",
            Self::Other => "other",
        }
    }

    pub(super) fn parse(stored: &str) -> Self {
        match stored {
            "petrol" => Self::Petrol,
            "diesel" => Self::Diesel,
            "lpg" => Self::Lpg,
            "cng" => Self::Cng,
            _ => Self::Other,
        }
    }
}

/// One plate of a vehicle.
#[derive(Debug, Serialize, ToSchema)]
pub struct PlateResponse {
    pub id: Uuid,
    /// In capitals, spaces as typed (runs of spaces collapsed).
    pub plate: String,
    pub note: Option<String>,
    /// 0 is shown first.
    pub position: i16,
}

impl From<Plate> for PlateResponse {
    fn from(plate: Plate) -> Self {
        Self {
            id: plate.id,
            plate: plate.plate,
            note: plate.note,
            position: plate.position,
        }
    }
}

/// A vehicle as the signed-in user sees it.
#[derive(Debug, Serialize, ToSchema)]
pub struct VehicleResponse {
    pub id: Uuid,
    pub name: String,
    pub vehicle_kind: VehicleKind,
    /// Deprecated: the coarse type `vehicle_kind` belongs to, for clients up to
    /// 0.2.0.
    pub vehicle_type: VehicleType,
    pub fuel_type: FuelType,
    /// The name of the fuel as typed (`E85`); only with `fuel_type` `other`.
    pub fuel_type_other: Option<String>,
    /// Litres, decimal string (up to 2 decimals).
    pub tank_capacity_l: Option<String>,
    /// ISO 4217 code; statistics are shown in it. Changeable only while the
    /// vehicle has no fuel stops.
    pub currency: String,
    /// `YYYY-MM-DD`.
    #[schema(format = Date)]
    pub purchase_date: Option<String>,
    /// Kilometres, decimal string (up to 1 decimal).
    pub purchase_odometer_km: Option<String>,
    /// The tank was full at purchase. With `purchase_odometer_km` the way from there to the first
    /// full stop counts for the consumption and the kilometres.
    pub purchase_full_tank: bool,
    /// Send it back with an edit.
    pub version: i32,
    /// The signed-in user's role for this vehicle.
    pub role: VehicleRole,
    pub owner_display_name: String,
    /// The vehicle has costs besides fuel that are not deleted, also while the instance or the user has costs
    /// switched off: their CSV is worth offering.
    pub has_costs: bool,
    /// The user gets the reminders of this vehicle (`PUT /vehicles/{vehicle_id}/reminders`).
    pub reminders: bool,
    /// The user's own tiles for the overview of this vehicle (`PATCH /vehicles/{vehicle_id}/board`). `null`: the choice
    /// for all vehicles counts (`board` of `/me`).
    pub board: Option<Board>,
    /// There is a photo, `GET /vehicles/{vehicle_id}/photo`; another value with every new one. `null`: none, or photos are off.
    pub photo_version: Option<Uuid>,
    /// `null`: in use. Else it can only be read (`409 vehicle_archived`), rests with its plans, and is nobody's
    /// default vehicle.
    pub archived: Option<ArchivedInfo>,
    /// In `position` order.
    pub plates: Vec<PlateResponse>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

impl VehicleResponse {
    pub(super) fn new(vehicle: Vehicle, plates: Vec<Plate>) -> Result<Self, ApiError> {
        let role = VehicleRole::parse(&vehicle.role).ok_or_else(|| {
            ApiError::Internal(format!("unknown vehicle role {}", vehicle.role).into())
        })?;
        let vehicle_kind = VehicleKind::parse(&vehicle.vehicle_kind);
        let archived = ArchivedInfo::of(&vehicle);
        Ok(Self {
            id: vehicle.id,
            name: vehicle.name,
            vehicle_kind,
            vehicle_type: vehicle_kind.vehicle_type(),
            fuel_type: FuelType::parse(&vehicle.fuel_type),
            fuel_type_other: vehicle.fuel_type_other,
            tank_capacity_l: vehicle.tank_capacity_l.map(decimal_text),
            currency: vehicle.currency,
            purchase_date: vehicle.purchase_date.map(date_text),
            purchase_odometer_km: vehicle.purchase_odometer_km.map(decimal_text),
            purchase_full_tank: vehicle.purchase_full_tank,
            version: vehicle.version,
            role,
            owner_display_name: vehicle.owner_display_name,
            has_costs: vehicle.has_costs,
            reminders: vehicle.reminders,
            board: Board::own(vehicle.board.as_deref()),
            photo_version: vehicle.photo_version,
            archived,
            plates: plates.into_iter().map(PlateResponse::from).collect(),
            created_at: vehicle.created_at,
            updated_at: vehicle.updated_at,
        })
    }
}

/// The fields of a new vehicle.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateVehicle {
    /// 1 to 100 characters (surrounding spaces are removed), no control or
    /// invisible format characters.
    pub name: String,
    /// Left out: `car`.
    #[serde(default)]
    pub vehicle_kind: Option<VehicleKind>,
    /// Deprecated: for clients up to 0.2.0; ignored when `vehicle_kind` is there.
    #[serde(default)]
    pub vehicle_type: Option<VehicleType>,
    pub fuel_type: FuelType,
    /// The name of the fuel, only with `fuel_type` `other` (else
    /// `not_allowed`): up to 50 characters, no control or invisible format
    /// characters; empty means none.
    #[serde(default)]
    pub fuel_type_other: Option<String>,
    /// Litres as a decimal string, more than 0 and at most 1000, up to 2
    /// decimals.
    #[serde(default)]
    pub tank_capacity_l: Option<String>,
    /// ISO 4217 code in capitals. Left out: the user's default currency, else
    /// the instance's.
    #[serde(default)]
    pub currency: Option<String>,
    /// `YYYY-MM-DD`, from 1886-01-01 to tomorrow.
    #[serde(default)]
    #[schema(format = Date)]
    pub purchase_date: Option<String>,
    /// Kilometres as a decimal string, 0 or more, below 10 000 000, up to 1
    /// decimal.
    #[serde(default)]
    pub purchase_odometer_km: Option<String>,
    /// The tank was full at purchase; it counts only with `purchase_odometer_km`. Left out: `false`.
    #[serde(default)]
    pub purchase_full_tank: bool,
}

/// All editable fields of a vehicle, and the version they replace.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateVehicle {
    /// The `version` of the vehicle as read.
    pub version: i32,
    /// Same rules as at creation.
    pub name: String,
    /// Needed (else `required`), unless a client up to 0.2.0 sends
    /// `vehicle_type`.
    #[serde(default)]
    pub vehicle_kind: Option<VehicleKind>,
    /// Deprecated: for clients up to 0.2.0; ignored when `vehicle_kind` is
    /// there. The type the vehicle has already changes nothing, another one
    /// replaces its kind.
    #[serde(default)]
    pub vehicle_type: Option<VehicleType>,
    pub fuel_type: FuelType,
    #[serde(default)]
    pub fuel_type_other: Option<String>,
    #[serde(default)]
    pub tank_capacity_l: Option<String>,
    /// A different currency only while the vehicle has no fuel stops and no costs (else `409
    /// currency_locked`).
    pub currency: String,
    #[serde(default)]
    #[schema(format = Date)]
    pub purchase_date: Option<String>,
    #[serde(default)]
    pub purchase_odometer_km: Option<String>,
    /// Left out: stays as it is (an app that does not know the field).
    #[serde(default)]
    pub purchase_full_tank: Option<bool>,
}

/// The fields as typed, before they are checked.
struct Typed<'a> {
    name: &'a str,
    fuel_type: FuelType,
    fuel_type_other: Option<&'a str>,
    tank_capacity_l: Option<&'a str>,
    currency: Option<&'a str>,
    purchase_date: Option<&'a str>,
    purchase_odometer_km: Option<&'a str>,
}

impl Typed<'_> {
    /// The checked fields, or every rejected field at once. The caller fills in
    /// the kind ([`VehicleKind::store`]), the switch and the currency (`None`: left out).
    fn check(&self, today: Date) -> Result<(VehicleFields, Option<String>), ApiError> {
        let mut errors = Vec::new();
        let name = self.name.trim();
        if name.is_empty() {
            errors.push(FieldError::new("name", "required"));
        } else if name.chars().count() > NAME_MAX {
            errors.push(FieldError::new("name", "too_long"));
        } else if text::has_hidden(name) {
            errors.push(FieldError::new("name", "invalid"));
        }
        let fuel_type_other = parse_fuel_type_other(Some(self.fuel_type), self.fuel_type_other)
            .unwrap_or_else(|code| {
                errors.push(FieldError::new("fuel_type_other", code));
                None
            });
        let tank = parse_decimal(self.tank_capacity_l, 2)
            .and_then(|tank| match tank {
                Some(litres) if litres <= Decimal::ZERO || litres > TANK_MAX_L => {
                    Err("out_of_range")
                }
                other => Ok(other),
            })
            .unwrap_or_else(|code| {
                errors.push(FieldError::new("tank_capacity_l", code));
                None
            });
        let odometer = parse_decimal(self.purchase_odometer_km, 1)
            .and_then(|km| match km {
                Some(km) if km >= ODOMETER_LIMIT_KM => Err("out_of_range"),
                other => Ok(other),
            })
            .unwrap_or_else(|code| {
                errors.push(FieldError::new("purchase_odometer_km", code));
                None
            });
        let purchase_date = match self.purchase_date.map(parse_date) {
            None => None,
            Some(None) => {
                errors.push(FieldError::new("purchase_date", "invalid"));
                None
            }
            Some(Some(date)) if date < earliest_date() || Some(date) > today.next_day() => {
                errors.push(FieldError::new("purchase_date", "out_of_range"));
                None
            }
            Some(Some(date)) => Some(date),
        };
        let currency = match self.currency {
            Some(code) if !currency::is_known(code) => {
                errors.push(FieldError::new("currency", "unknown_currency"));
                None
            }
            other => other.map(str::to_owned),
        };
        if !errors.is_empty() {
            return Err(ApiError::Validation(errors));
        }
        Ok((
            VehicleFields {
                name: name.to_owned(),
                vehicle_type: "",
                vehicle_kind: None,
                fuel_type: self.fuel_type.as_str(),
                fuel_type_other,
                tank_capacity_l: tank,
                currency: String::new(),
                purchase_date,
                purchase_odometer_km: odometer,
                purchase_full_tank: false,
            },
            currency,
        ))
    }
}

impl CreateVehicle {
    /// The checked fields, or every rejected one, and the currency (`None`: left out, the caller
    /// fills in the user's default).
    pub(super) fn check(&self) -> Result<(VehicleFields, Option<String>), ApiError> {
        let (mut fields, currency) = Typed {
            name: &self.name,
            fuel_type: self.fuel_type,
            fuel_type_other: self.fuel_type_other.as_deref(),
            tank_capacity_l: self.tank_capacity_l.as_deref(),
            currency: self.currency.as_deref(),
            purchase_date: self.purchase_date.as_deref(),
            purchase_odometer_km: self.purchase_odometer_km.as_deref(),
        }
        .check(today())?;
        VehicleKind::requested(self.vehicle_kind, self.vehicle_type, None)
            .unwrap_or_default()
            .store(&mut fields);
        fields.purchase_full_tank = self.purchase_full_tank;
        Ok((fields, currency))
    }
}

/// Stores a new vehicle of the user, with its audit entry. `None`: the ID of `imported` is taken.
pub(super) async fn store_new(
    conn: &mut PgConnection,
    user_id: Uuid,
    fields: &VehicleFields,
    imported: Option<Imported>,
) -> Result<Option<Vehicle>, ApiError> {
    let vehicle = db::vehicles::create(&mut *conn, user_id, fields, imported).await?;
    if let Some(vehicle) = &vehicle {
        db::audit::record(
            conn,
            Some(user_id),
            Action::VehicleCreated,
            Some(("vehicle", vehicle.id)),
            json!({}),
        )
        .await?;
    }
    Ok(vehicle)
}

/// Deletes the vehicle, whose row is locked, ends the open invitations to it and writes the audit
/// entry. False: it was gone already.
pub(super) async fn delete_locked(
    conn: &mut PgConnection,
    access: &VehicleAccess<impl OwnerOnly>,
) -> Result<bool, ApiError> {
    db::members::lock_people(&mut *conn, access).await?;
    let members: Vec<Uuid> = db::members::list(&mut *conn, access)
        .await?
        .into_iter()
        .map(|member| member.user_id)
        .collect();
    if !db::vehicles::soft_delete(&mut *conn, access).await? {
        return Ok(false);
    }
    db::inbox::access_ended(&mut *conn, access.vehicle_id(), &members, true).await?;
    let revoked = db::vehicles::revoke_open_invitations(&mut *conn, access).await?;
    db::audit::record(
        conn,
        Some(access.user_id()),
        Action::VehicleDeleted,
        Some(("vehicle", access.vehicle_id())),
        json!({ "invitations_revoked": revoked }),
    )
    .await?;
    Ok(true)
}

/// The first vehicle (1886): nothing older is a purchase date.
pub(super) fn earliest_date() -> Date {
    Date::from_calendar_date(1886, Month::January, 1).expect("a valid date")
}

/// The typed name of a fuel, trimmed; empty means none. Only the fuel type
/// `other` has one.
pub(super) fn parse_fuel_type_other(
    fuel_type: Option<FuelType>,
    typed: Option<&str>,
) -> Result<Option<String>, &'static str> {
    let Some(name) = typed.map(str::trim).filter(|name| !name.is_empty()) else {
        return Ok(None);
    };
    if fuel_type != Some(FuelType::Other) {
        return Err("not_allowed");
    }
    if name.chars().count() > FUEL_TYPE_OTHER_MAX {
        return Err("too_long");
    }
    if text::has_hidden(name) {
        return Err("invalid");
    }
    Ok(Some(name.to_owned()))
}

/// A decimal string with digits, at most one point and at most `scale`
/// decimals (`45`, `45.5`); no sign, exponent or spaces.
fn parse_decimal(typed: Option<&str>, scale: usize) -> Result<Option<Decimal>, &'static str> {
    let Some(typed) = typed else {
        return Ok(None);
    };
    let (whole, fraction) = typed.split_once('.').unwrap_or((typed, ""));
    let digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty()
        || whole.len() > 12
        || !digits(whole)
        || !digits(fraction)
        || (typed.contains('.') && fraction.is_empty())
    {
        return Err("invalid");
    }
    if fraction.len() > scale {
        return Err("too_many_decimals");
    }
    Decimal::from_str_exact(typed)
        .map(Some)
        .map_err(|_| "invalid")
}

/// `YYYY-MM-DD`, nothing else.
pub(super) fn parse_date(typed: &str) -> Option<Date> {
    let bytes = typed.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let number = |range: std::ops::Range<usize>| -> Option<u16> {
        let part = typed.get(range)?;
        if !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    };
    let year = i32::from(number(0..4)?);
    let month = Month::try_from(u8::try_from(number(5..7)?).ok()?).ok()?;
    let day = u8::try_from(number(8..10)?).ok()?;
    Date::from_calendar_date(year, month, day).ok()
}

pub(super) fn date_text(date: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

pub(super) fn decimal_text(value: Decimal) -> String {
    value.normalize().to_string()
}

fn today() -> Date {
    OffsetDateTime::now_utc().date()
}

/// The names of the fields that differ (for the audit log; never values).
fn changed_fields(before: &Vehicle, after: &VehicleFields) -> Vec<&'static str> {
    let mut changed = Vec::new();
    if before.name != after.name {
        changed.push("name");
    }
    if before.vehicle_kind != after.vehicle_kind.unwrap_or(after.vehicle_type) {
        changed.push("vehicle_kind");
    }
    if before.fuel_type != after.fuel_type {
        changed.push("fuel_type");
    }
    if before.fuel_type_other != after.fuel_type_other {
        changed.push("fuel_type_other");
    }
    if before.tank_capacity_l != after.tank_capacity_l {
        changed.push("tank_capacity_l");
    }
    if before.currency != after.currency {
        changed.push("currency");
    }
    if before.purchase_date != after.purchase_date {
        changed.push("purchase_date");
    }
    if before.purchase_odometer_km != after.purchase_odometer_km {
        changed.push("purchase_odometer_km");
    }
    if before.purchase_full_tank != after.purchase_full_tank {
        changed.push("purchase_full_tank");
    }
    changed
}

/// Whether the currency may change: only while the vehicle has no fuel stops
/// (stored exchange rates point to the vehicle's currency).
fn check_currency_change(before: &str, after: &str, entries: i64) -> Result<(), ApiError> {
    if before != after && entries > 0 {
        return Err(ApiError::Conflict("currency_locked"));
    }
    Ok(())
}

/// The vehicles the user owns or is a member of, by name, each with the user's
/// role, also archived ones (`archived`). Deleted vehicles are not listed. An empty list is normal: a user needs no
/// vehicle (an invited user may wait for a shared one).
#[utoipa::path(
    get,
    path = "/vehicles",
    operation_id = "list_vehicles",
    tag = "vehicles",
    responses(
        (status = 200, description = "The vehicles, by name", body = Vec<VehicleResponse>),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Vec<VehicleResponse>>, ApiError> {
    let vehicles = db::vehicles::list_visible(&state.pool, user.id()).await?;
    let mut plates: HashMap<Uuid, Vec<Plate>> = HashMap::new();
    for plate in db::vehicles::plates_of_visible(&state.pool, user.id()).await? {
        plates.entry(plate.vehicle_id).or_default().push(plate);
    }
    vehicles
        .into_iter()
        .filter(|vehicle| user.0.reaches(vehicle.id))
        .map(|vehicle| {
            let own = plates.remove(&vehicle.id).unwrap_or_default();
            VehicleResponse::new(vehicle, own)
        })
        .collect::<Result<Vec<_>, ApiError>>()
        .map(Json)
}

/// Creates a vehicle owned by the signed-in user. A user who had no vehicle (or whose
/// default vehicle is gone) and now sees exactly this one gets it as default vehicle.
#[utoipa::path(
    post,
    path = "/vehicles",
    operation_id = "create_vehicle",
    tag = "vehicles",
    request_body = CreateVehicle,
    responses(
        (status = 201, description = "Created", body = VehicleResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`too_many_vehicles`: the user owns 100 (archived ones count, deleted ones for 30 days)", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`name`: `required`, `too_long`, `invalid`; `fuel_type_other`: `not_allowed` (another fuel type), `too_long`, `invalid`; `tank_capacity_l`, `purchase_odometer_km`: `invalid`, `too_many_decimals`, `out_of_range`; `purchase_date`: `invalid`, `out_of_range`; `currency`: `unknown_currency`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<CreateVehicle>,
) -> Result<(StatusCode, Json<VehicleResponse>), ApiError> {
    let (mut fields, currency) = body.check()?;
    let mut tx = state.pool.begin().await?;
    fields.currency = match currency {
        Some(code) => code,
        None => db::vehicles::default_currency(&mut *tx, user.id()).await?,
    };
    if !limits::vehicles_fit(&mut tx, user.id(), 1, true).await? {
        return Err(ApiError::Conflict("too_many_vehicles"));
    }
    let vehicle = store_new(&mut tx, user.id(), &fields, None)
        .await?
        .ok_or_else(|| ApiError::Internal("a new vehicle got an ID that is taken".into()))?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(VehicleResponse::new(vehicle, Vec::new())?),
    ))
}

#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}",
    operation_id = "show_vehicle",
    tag = "vehicles",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    responses(
        (status = 200, description = "The vehicle with its plates and the user's role", body = VehicleResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn show(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
) -> Result<Json<VehicleResponse>, ApiError> {
    let vehicle = db::vehicles::get(&state.pool, &access)
        .await?
        .ok_or(ApiError::NotFound)?;
    let plates = db::vehicles::plates(&state.pool, &access).await?;
    Ok(Json(VehicleResponse::new(vehicle, plates)?))
}

/// Chooses the tiles of the overview and their order for this vehicle only, for the signed-in user (every role, also in the
/// archive); `"tiles": null` ends that, and the choice for all vehicles counts again. The rules of the list are those of
/// `PATCH /me/board`. The choice goes when the access ends. Not audited: it is a display preference.
#[utoipa::path(
    patch,
    path = "/vehicles/{vehicle_id}/board",
    operation_id = "update_vehicle_board",
    tag = "vehicles",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    request_body = ChangeBoard,
    responses(
        (status = 200, description = "The vehicle as it is now (its `version` stays)", body = VehicleResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`tiles`: `too_many` (more than 16), `unknown` (a tile this server does not know), `duplicate`; `body`: `invalid`; nothing was changed", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn update_board(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    ApiJson(body): ApiJson<ChangeBoard>,
) -> Result<Json<VehicleResponse>, ApiError> {
    let change = body
        .check()
        .map_err(|code| ApiError::field("tiles", code))?;
    let mut tx = state.pool.begin().await?;
    if let Some(board) = change {
        // Under the lock: whoever loses the access meanwhile leaves nothing behind.
        let locked = db::members::lock_vehicle(&mut *tx, &access).await?;
        let role = db::vehicles::role(&mut *tx, access.vehicle_id(), access.user_id()).await?;
        if !locked || role.is_none() {
            return Err(ApiError::NotFound);
        }
        let stored = board.map(|board| board.to_stored().to_string());
        db::vehicles::set_board(&mut *tx, &access, stored.as_deref()).await?;
    }
    let vehicle = db::vehicles::get(&mut *tx, &access)
        .await?
        .ok_or(ApiError::NotFound)?;
    let plates = db::vehicles::plates(&mut *tx, &access).await?;
    tx.commit().await?;
    Ok(Json(VehicleResponse::new(vehicle, plates)?))
}

/// Replaces the vehicle's fields (owner only). The `version` must be the current
/// one, else `409 version_conflict` with the current vehicle in `current`. The
/// currency can change only while the vehicle has no fuel stops.
#[utoipa::path(
    put,
    path = "/vehicles/{vehicle_id}",
    operation_id = "update_vehicle",
    tag = "vehicles",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    request_body = UpdateVehicle,
    responses(
        (status = 200, description = "The vehicle as it is now (new `version`)", body = VehicleResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: only the owner edits the vehicle", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`version_conflict`: changed in the meantime (`current` holds the vehicle as it is now); `currency_locked`: the vehicle has fuel stops or costs", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "As at creation; `vehicle_kind`: `required`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn update(
    State(state): State<AppState>,
    access: VehicleAccess<Own>,
    ApiJson(body): ApiJson<UpdateVehicle>,
) -> Result<Json<VehicleResponse>, ApiError> {
    if body.vehicle_kind.is_none() && body.vehicle_type.is_none() {
        return Err(ApiError::field("vehicle_kind", "required"));
    }
    let (mut fields, currency) = Typed {
        name: &body.name,
        fuel_type: body.fuel_type,
        fuel_type_other: body.fuel_type_other.as_deref(),
        tank_capacity_l: body.tank_capacity_l.as_deref(),
        currency: Some(&body.currency),
        purchase_date: body.purchase_date.as_deref(),
        purchase_odometer_km: body.purchase_odometer_km.as_deref(),
    }
    .check(today())?;
    fields.currency = currency.unwrap_or_default();
    let mut tx = state.pool.begin().await?;
    access.lock(&mut *tx).await?;
    let before = db::vehicles::get(&mut *tx, &access)
        .await?
        .ok_or(ApiError::NotFound)?;
    if before.version != body.version {
        let plates = db::vehicles::plates(&mut *tx, &access).await?;
        let current = serde_json::to_value(VehicleResponse::new(before, plates)?)
            .map_err(ApiError::internal)?;
        return Err(ApiError::VersionConflict(Box::new(current)));
    }
    let entries = db::vehicles::entry_count(&mut *tx, &access).await?;
    check_currency_change(&before.currency, &fields.currency, entries)?;
    let current = VehicleKind::parse(&before.vehicle_kind);
    VehicleKind::requested(body.vehicle_kind, body.vehicle_type, Some(current))
        .unwrap_or(current)
        .store(&mut fields);
    fields.purchase_full_tank = body.purchase_full_tank.unwrap_or(before.purchase_full_tank);
    let changed = changed_fields(&before, &fields);
    if !changed.is_empty() {
        db::vehicles::update(&mut *tx, &access, &fields).await?;
        db::audit::record(
            &mut *tx,
            Some(access.user_id()),
            Action::VehicleUpdated,
            Some(("vehicle", access.vehicle_id())),
            json!({ "fields": changed }),
        )
        .await?;
    }
    let vehicle = db::vehicles::get(&mut *tx, &access)
        .await?
        .ok_or(ApiError::NotFound)?;
    let plates = db::vehicles::plates(&mut *tx, &access).await?;
    tx.commit().await?;
    Ok(Json(VehicleResponse::new(vehicle, plates)?))
}

/// Deletes the vehicle (owner only), also an archived one. It disappears for everyone at once and is
/// purged after 30 days. Open invitations to it end. Everyone whose default
/// vehicle it was gets their only remaining vehicle as default if they see exactly
/// one, else none.
#[utoipa::path(
    delete,
    path = "/vehicles/{vehicle_id}",
    operation_id = "remove_vehicle",
    tag = "vehicles",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    responses(
        (status = 204, description = "Deleted"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: only the owner deletes the vehicle", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn remove(
    State(state): State<AppState>,
    access: VehicleAccess<OwnAlways>,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.pool.begin().await?;
    access.lock(&mut *tx).await?;
    if !delete_locked(&mut tx, &access).await? {
        return Err(ApiError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// A new plate.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreatePlate {
    /// 1 to 20 characters; stored trimmed, runs of spaces as one, in
    /// capitals. Unique per vehicle.
    pub plate: String,
    /// What it is for (e.g. "summer"), 1 to 100 characters; empty means none.
    #[serde(default)]
    pub note: Option<String>,
}

/// A plate's new text, note and (optionally) place in the list.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdatePlate {
    pub plate: String,
    #[serde(default)]
    pub note: Option<String>,
    /// The new place, 0 first; past the end means last. Left out: stays.
    #[serde(default)]
    pub position: Option<u8>,
}

/// The plate as stored, or the field error.
fn normalize_plate(typed: &str) -> Result<String, ApiError> {
    let plate = typed.split_whitespace().collect::<Vec<_>>().join(" ");
    if plate.is_empty() {
        return Err(ApiError::field("plate", "required"));
    }
    if text::has_hidden(&plate) {
        return Err(ApiError::field("plate", "invalid"));
    }
    let plate = plate.to_uppercase();
    if plate.chars().count() > PLATE_MAX {
        return Err(ApiError::field("plate", "too_long"));
    }
    Ok(plate)
}

fn plate_note(typed: Option<&str>) -> Result<Option<String>, ApiError> {
    let Some(note) = typed.map(str::trim).filter(|note| !note.is_empty()) else {
        return Ok(None);
    };
    if note.chars().count() > PLATE_NOTE_MAX {
        return Err(ApiError::field("note", "too_long"));
    }
    if text::has_hidden(note) {
        return Err(ApiError::field("note", "invalid"));
    }
    Ok(Some(note.to_owned()))
}

async fn audit_plates(
    executor: impl sqlx::PgExecutor<'_>,
    access: &VehicleAccess<Own>,
) -> Result<(), ApiError> {
    db::audit::record(
        executor,
        Some(access.user_id()),
        Action::VehicleUpdated,
        Some(("vehicle", access.vehicle_id())),
        json!({ "fields": ["plates"] }),
    )
    .await?;
    Ok(())
}

#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/plates",
    tag = "vehicles",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    responses(
        (status = 200, description = "The plates, in order", body = Vec<PlateResponse>),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn plates(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
) -> Result<Json<Vec<PlateResponse>>, ApiError> {
    let plates = db::vehicles::plates(&state.pool, &access).await?;
    Ok(Json(plates.into_iter().map(PlateResponse::from).collect()))
}

/// Adds a plate at the end of the list (owner only). At most 10 per vehicle.
#[utoipa::path(
    post,
    path = "/vehicles/{vehicle_id}/plates",
    tag = "vehicles",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    request_body = CreatePlate,
    responses(
        (status = 201, description = "Added", body = PlateResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: only the owner changes plates", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`too_many_plates`: remove one first", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`plate`: `required`, `too_long`, `invalid`, `taken` (the vehicle has it already); `note`: `too_long`, `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn add_plate(
    State(state): State<AppState>,
    access: VehicleAccess<Own>,
    ApiJson(body): ApiJson<CreatePlate>,
) -> Result<(StatusCode, Json<PlateResponse>), ApiError> {
    let plate = normalize_plate(&body.plate)?;
    let note = plate_note(body.note.as_deref())?;
    let mut tx = state.pool.begin().await?;
    access.lock(&mut *tx).await?;
    if db::vehicles::count_plates(&mut *tx, &access).await? >= MAX_PLATES {
        return Err(ApiError::Conflict("too_many_plates"));
    }
    let added = db::vehicles::add_plate(&mut *tx, &access, &plate, note.as_deref())
        .await?
        .ok_or_else(|| ApiError::field("plate", "taken"))?;
    audit_plates(&mut *tx, &access).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(added.into())))
}

/// Changes a plate (owner only). A plate ID of another vehicle is not found.
#[utoipa::path(
    put,
    path = "/vehicles/{vehicle_id}/plates/{plate_id}",
    tag = "vehicles",
    params(
        ("vehicle_id" = Uuid, Path, description = "The vehicle"),
        ("plate_id" = Uuid, Path, description = "The plate"),
    ),
    request_body = UpdatePlate,
    responses(
        (status = 200, description = "The plate as it is now", body = PlateResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: only the owner changes plates", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "As when adding one", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn update_plate(
    State(state): State<AppState>,
    access: VehicleAccess<Own>,
    ApiPath((_, plate_id)): ApiPath<(Uuid, Uuid)>,
    ApiJson(body): ApiJson<UpdatePlate>,
) -> Result<Json<PlateResponse>, ApiError> {
    let plate = normalize_plate(&body.plate)?;
    let note = plate_note(body.note.as_deref())?;
    let mut tx = state.pool.begin().await?;
    access.lock(&mut *tx).await?;
    let updated = match db::vehicles::update_plate(
        &mut *tx,
        &access,
        plate_id,
        &plate,
        note.as_deref(),
    )
    .await
    {
        Ok(Some(updated)) => updated,
        Ok(None) => return Err(ApiError::NotFound),
        Err(sqlx::Error::Database(error)) if error.is_unique_violation() => {
            return Err(ApiError::field("plate", "taken"));
        }
        Err(error) => return Err(error.into()),
    };
    let mut order: Vec<Uuid> = db::vehicles::plates(&mut *tx, &access)
        .await?
        .into_iter()
        .map(|plate| plate.id)
        .filter(|id| *id != plate_id)
        .collect();
    let index = body
        .position
        .map_or(usize::try_from(updated.position).unwrap_or(0), usize::from)
        .min(order.len());
    order.insert(index, plate_id);
    db::vehicles::set_plate_order(&mut *tx, &access, &order).await?;
    audit_plates(&mut *tx, &access).await?;
    tx.commit().await?;
    Ok(Json(PlateResponse {
        position: i16::try_from(index).unwrap_or(i16::MAX),
        ..updated.into()
    }))
}

/// Removes a plate (owner only). A plate ID of another vehicle is not found.
#[utoipa::path(
    delete,
    path = "/vehicles/{vehicle_id}/plates/{plate_id}",
    tag = "vehicles",
    params(
        ("vehicle_id" = Uuid, Path, description = "The vehicle"),
        ("plate_id" = Uuid, Path, description = "The plate"),
    ),
    responses(
        (status = 204, description = "Removed"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: only the owner changes plates", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn delete_plate(
    State(state): State<AppState>,
    access: VehicleAccess<Own>,
    ApiPath((_, plate_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.pool.begin().await?;
    access.lock(&mut *tx).await?;
    if !db::vehicles::delete_plate(&mut *tx, &access, plate_id).await? {
        return Err(ApiError::NotFound);
    }
    let order: Vec<Uuid> = db::vehicles::plates(&mut *tx, &access)
        .await?
        .into_iter()
        .map(|plate| plate.id)
        .collect();
    db::vehicles::set_plate_order(&mut *tx, &access, &order).await?;
    audit_plates(&mut *tx, &access).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    #[test]
    fn decimals_are_strict() {
        let parse = |typed: &str, scale| parse_decimal(Some(typed), scale);
        assert_eq!(parse("45", 2), Ok(Some(Decimal::from(45))));
        assert_eq!(parse("45.5", 2), Ok(Some(Decimal::new(455, 1))));
        assert_eq!(parse("45.50", 2), Ok(Some(Decimal::new(4550, 2))));
        assert_eq!(parse("0", 1), Ok(Some(Decimal::ZERO)));
        for bad in [
            "", ".5", "5.", "-1", "+1", "1e3", " 5", "5 ", "1,5", "1.2.3", "0x10",
        ] {
            assert_eq!(parse(bad, 2), Err("invalid"), "{bad:?}");
        }
        assert_eq!(parse("1.234", 2), Err("too_many_decimals"));
        assert_eq!(parse("1.25", 1), Err("too_many_decimals"));
        assert_eq!(parse_decimal(None, 2), Ok(None));
    }

    #[test]
    fn a_coarse_type_keeps_the_finer_kind_it_fits() {
        use VehicleKind as Kind;
        use VehicleType as Type;
        for kind in Kind::ALL {
            assert_eq!(Kind::parse(kind.as_str()), kind);
            assert_eq!(
                serde_json::to_value(kind).unwrap(),
                Value::from(kind.as_str())
            );
            // Sent back as shown.
            let coarse = Some(kind.vehicle_type());
            assert_eq!(Kind::requested(None, coarse, Some(kind)), Some(kind));
        }
        let requested = Kind::requested;
        assert_eq!(
            requested(None, Some(Type::Moped), Some(Kind::Estate)),
            Some(Kind::Moped)
        );
        assert_eq!(
            requested(None, Some(Type::Van), None),
            Some(Kind::Van),
            "a new vehicle"
        );
        assert_eq!(
            requested(Some(Kind::Suv), Some(Type::Van), Some(Kind::Camper)),
            Some(Kind::Suv),
            "the kind counts"
        );
        assert_eq!(requested(None, None, Some(Kind::Suv)), None);
    }

    #[test]
    fn dates_are_iso_only() {
        assert_eq!(
            parse_date("2024-02-29"),
            Some(Date::from_calendar_date(2024, Month::February, 29).unwrap())
        );
        for bad in [
            "2023-02-29",
            "2024-2-29",
            "24-02-29",
            "2024/02/29",
            "2024-13-01",
            "+024-01-01",
            "2024-01-1x",
        ] {
            assert_eq!(parse_date(bad), None, "{bad}");
        }
        assert_eq!(date_text(parse_date("0999-01-05").unwrap()), "0999-01-05");
    }

    #[test]
    fn plates_are_stored_in_one_form() {
        assert_eq!(normalize_plate("  zh   123 456 ").unwrap(), "ZH 123 456");
        assert_eq!(normalize_plate("m-ab 1234e").unwrap(), "M-AB 1234E");
        assert!(normalize_plate("   ").is_err());
        assert!(normalize_plate("ZH\u{200b}1").is_err());
        assert!(normalize_plate(&"A".repeat(21)).is_err());
        assert!(normalize_plate(&"A".repeat(20)).is_ok());
    }

    /// With stops, the currency is locked (through the API: `tests/server/fuel_stops.rs`).
    #[test]
    fn the_currency_is_locked_once_the_vehicle_has_stops() {
        assert!(check_currency_change("CHF", "EUR", 0).is_ok());
        assert!(check_currency_change("CHF", "CHF", 3).is_ok());
        assert_eq!(
            check_currency_change("CHF", "EUR", 1).unwrap_err().code(),
            "currency_locked"
        );
    }
}
