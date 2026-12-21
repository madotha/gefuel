//! `/cars`: the user's cars and their plates.
//!
//! - Every route below `/cars/{car_id}` takes a [`CarAccess`]: no role gives
//!   404 (the car's existence is not revealed), a role that is too low 403.
//!   See the role table in the architecture (section 7).
//! - The list shows the cars the user owns or is a member of, with the user's
//!   role. An instance admin sees only their own cars like everyone else.
//! - Edits send the `version` they read; another version gives `409
//!   version_conflict` with the current car.
//! - Audit entries name the car by ID only: admins read the audit log, and
//!   never see a car's contents.

use std::collections::HashMap;

use axum::{Json, extract::State, http::StatusCode};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::{Date, Month, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    access::{
        CurrentUser,
        car::{CarAccess, CarRole, Own, Read},
    },
    api::extract::{ApiJson, ApiPath},
    currency,
    db::{
        self,
        audit::Action,
        cars::{Car, CarFields, Plate},
    },
    error::{ApiError, FieldError, ProblemDoc},
    text,
    web::AppState,
};

/// Longest car name, in characters.
pub const NAME_MAX: usize = 100;
/// Longest plate, in characters (after trimming).
pub const PLATE_MAX: usize = 20;
/// Longest plate note, in characters.
pub const PLATE_NOTE_MAX: usize = 100;
/// Plates one car may have.
pub const MAX_PLATES: i64 = 10;
/// Largest tank, in litres.
pub const TANK_MAX_L: Decimal = Decimal::from_parts(1000, 0, 0, false, 0);
/// Odometer readings are below this (`NUMERIC(8,1)`).
pub const ODOMETER_LIMIT_KM: Decimal = Decimal::from_parts(10_000_000, 0, 0, false, 0);

/// What the car runs on. `electric` joins with kWh support.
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

/// One plate of a car.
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

/// A car as the signed-in user sees it.
#[derive(Debug, Serialize, ToSchema)]
pub struct CarResponse {
    pub id: Uuid,
    pub name: String,
    pub fuel_type: FuelType,
    /// Litres, decimal string (up to 2 decimals).
    pub tank_capacity_l: Option<String>,
    /// ISO 4217 code; statistics are shown in it. Changeable only while the
    /// car has no fuel stops.
    pub currency: String,
    /// `YYYY-MM-DD`.
    #[schema(format = Date)]
    pub purchase_date: Option<String>,
    /// Kilometres, decimal string (up to 1 decimal).
    pub purchase_odometer_km: Option<String>,
    /// Send it back with an edit.
    pub version: i32,
    /// The signed-in user's role for this car.
    pub role: CarRole,
    pub owner_display_name: String,
    /// In `position` order.
    pub plates: Vec<PlateResponse>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

impl CarResponse {
    fn new(car: Car, plates: Vec<Plate>) -> Result<Self, ApiError> {
        let role = CarRole::parse(&car.role)
            .ok_or_else(|| ApiError::Internal(format!("unknown car role {}", car.role).into()))?;
        Ok(Self {
            id: car.id,
            name: car.name,
            fuel_type: FuelType::parse(&car.fuel_type),
            tank_capacity_l: car.tank_capacity_l.map(decimal_text),
            currency: car.currency,
            purchase_date: car.purchase_date.map(date_text),
            purchase_odometer_km: car.purchase_odometer_km.map(decimal_text),
            version: car.version,
            role,
            owner_display_name: car.owner_display_name,
            plates: plates.into_iter().map(PlateResponse::from).collect(),
            created_at: car.created_at,
            updated_at: car.updated_at,
        })
    }
}

/// The fields of a new car.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateCar {
    /// 1 to 100 characters (surrounding spaces are removed), no control or
    /// invisible format characters.
    pub name: String,
    pub fuel_type: FuelType,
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
}

/// All editable fields of a car, and the version they replace.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateCar {
    /// The `version` of the car as read.
    pub version: i32,
    /// Same rules as at creation.
    pub name: String,
    pub fuel_type: FuelType,
    #[serde(default)]
    pub tank_capacity_l: Option<String>,
    /// A different currency only while the car has no fuel stops (else `409
    /// currency_locked`).
    pub currency: String,
    #[serde(default)]
    #[schema(format = Date)]
    pub purchase_date: Option<String>,
    #[serde(default)]
    pub purchase_odometer_km: Option<String>,
}

/// The fields as typed, before they are checked.
struct Typed<'a> {
    name: &'a str,
    fuel_type: FuelType,
    tank_capacity_l: Option<&'a str>,
    currency: Option<&'a str>,
    purchase_date: Option<&'a str>,
    purchase_odometer_km: Option<&'a str>,
}

impl Typed<'_> {
    /// The checked fields, or every rejected field at once. `currency` `None`
    /// is filled in by the caller.
    fn check(&self, today: Date) -> Result<(CarFields, Option<String>), ApiError> {
        let mut errors = Vec::new();
        let name = self.name.trim();
        if name.is_empty() {
            errors.push(FieldError::new("name", "required"));
        } else if name.chars().count() > NAME_MAX {
            errors.push(FieldError::new("name", "too_long"));
        } else if text::has_hidden(name) {
            errors.push(FieldError::new("name", "invalid"));
        }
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
            CarFields {
                name: name.to_owned(),
                fuel_type: self.fuel_type.as_str(),
                tank_capacity_l: tank,
                currency: String::new(),
                purchase_date,
                purchase_odometer_km: odometer,
            },
            currency,
        ))
    }
}

/// The first car (1886): nothing older is a purchase date.
pub(super) fn earliest_date() -> Date {
    Date::from_calendar_date(1886, Month::January, 1).expect("a valid date")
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
fn parse_date(typed: &str) -> Option<Date> {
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
fn changed_fields(before: &Car, after: &CarFields) -> Vec<&'static str> {
    let mut changed = Vec::new();
    if before.name != after.name {
        changed.push("name");
    }
    if before.fuel_type != after.fuel_type {
        changed.push("fuel_type");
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
    changed
}

/// Whether the currency may change: only while the car has no fuel stops
/// (stored exchange rates point to the car's currency).
fn check_currency_change(before: &str, after: &str, stops: i64) -> Result<(), ApiError> {
    if before != after && stops > 0 {
        return Err(ApiError::Conflict("currency_locked"));
    }
    Ok(())
}

/// The cars the user owns or is a member of, by name, each with the user's
/// role. Deleted cars are not listed. An empty list is normal: a user needs no
/// car (an invited user may wait for a shared one).
#[utoipa::path(
    get,
    path = "/cars",
    tag = "cars",
    responses(
        (status = 200, description = "The cars, by name", body = Vec<CarResponse>),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Vec<CarResponse>>, ApiError> {
    let cars = db::cars::list_visible(&state.pool, user.id()).await?;
    let mut plates: HashMap<Uuid, Vec<Plate>> = HashMap::new();
    for plate in db::cars::plates_of_visible(&state.pool, user.id()).await? {
        plates.entry(plate.car_id).or_default().push(plate);
    }
    cars.into_iter()
        .map(|car| {
            let own = plates.remove(&car.id).unwrap_or_default();
            CarResponse::new(car, own)
        })
        .collect::<Result<Vec<_>, ApiError>>()
        .map(Json)
}

/// Creates a car owned by the signed-in user. A user who had no car (or whose
/// default car is gone) and now sees exactly this one gets it as default car.
#[utoipa::path(
    post,
    path = "/cars",
    tag = "cars",
    request_body = CreateCar,
    responses(
        (status = 201, description = "Created", body = CarResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`name`: `required`, `too_long`, `invalid`; `tank_capacity_l`, `purchase_odometer_km`: `invalid`, `too_many_decimals`, `out_of_range`; `purchase_date`: `invalid`, `out_of_range`; `currency`: `unknown_currency`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<CreateCar>,
) -> Result<(StatusCode, Json<CarResponse>), ApiError> {
    let (mut fields, currency) = Typed {
        name: &body.name,
        fuel_type: body.fuel_type,
        tank_capacity_l: body.tank_capacity_l.as_deref(),
        currency: body.currency.as_deref(),
        purchase_date: body.purchase_date.as_deref(),
        purchase_odometer_km: body.purchase_odometer_km.as_deref(),
    }
    .check(today())?;
    let mut tx = state.pool.begin().await?;
    fields.currency = match currency {
        Some(code) => code,
        None => db::cars::default_currency(&mut *tx, user.id()).await?,
    };
    let car = db::cars::create(&mut *tx, user.id(), &fields).await?;
    db::audit::record(
        &mut *tx,
        Some(user.id()),
        Action::CarCreated,
        Some(("car", car.id)),
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(CarResponse::new(car, Vec::new())?),
    ))
}

#[utoipa::path(
    get,
    path = "/cars/{car_id}",
    tag = "cars",
    params(("car_id" = Uuid, Path, description = "The car")),
    responses(
        (status = 200, description = "The car with its plates and the user's role", body = CarResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such car, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn show(
    State(state): State<AppState>,
    access: CarAccess<Read>,
) -> Result<Json<CarResponse>, ApiError> {
    let car = db::cars::get(&state.pool, &access)
        .await?
        .ok_or(ApiError::NotFound)?;
    let plates = db::cars::plates(&state.pool, &access).await?;
    Ok(Json(CarResponse::new(car, plates)?))
}

/// Replaces the car's fields (owner only). The `version` must be the current
/// one, else `409 version_conflict` with the current car in `current`. The
/// currency can change only while the car has no fuel stops.
#[utoipa::path(
    put,
    path = "/cars/{car_id}",
    tag = "cars",
    params(("car_id" = Uuid, Path, description = "The car")),
    request_body = UpdateCar,
    responses(
        (status = 200, description = "The car as it is now (new `version`)", body = CarResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: only the owner edits the car", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`version_conflict`: changed in the meantime (`current` holds the car as it is now); `currency_locked`: the car has fuel stops", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "As at creation; `currency`: `unknown_currency`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn update(
    State(state): State<AppState>,
    access: CarAccess<Own>,
    ApiJson(body): ApiJson<UpdateCar>,
) -> Result<Json<CarResponse>, ApiError> {
    let (mut fields, currency) = Typed {
        name: &body.name,
        fuel_type: body.fuel_type,
        tank_capacity_l: body.tank_capacity_l.as_deref(),
        currency: Some(&body.currency),
        purchase_date: body.purchase_date.as_deref(),
        purchase_odometer_km: body.purchase_odometer_km.as_deref(),
    }
    .check(today())?;
    fields.currency = currency.unwrap_or_default();
    let mut tx = state.pool.begin().await?;
    if !db::cars::lock_for_edit(&mut *tx, &access).await? {
        return Err(ApiError::NotFound);
    }
    let before = db::cars::get(&mut *tx, &access)
        .await?
        .ok_or(ApiError::NotFound)?;
    if before.version != body.version {
        let plates = db::cars::plates(&mut *tx, &access).await?;
        let current =
            serde_json::to_value(CarResponse::new(before, plates)?).map_err(ApiError::internal)?;
        return Err(ApiError::VersionConflict(Box::new(current)));
    }
    let stops = db::cars::stop_count(&mut *tx, &access).await?;
    check_currency_change(&before.currency, &fields.currency, stops)?;
    let changed = changed_fields(&before, &fields);
    if !changed.is_empty() {
        db::cars::update(&mut *tx, &access, &fields).await?;
        db::audit::record(
            &mut *tx,
            Some(access.user_id()),
            Action::CarUpdated,
            Some(("car", access.car_id())),
            json!({ "fields": changed }),
        )
        .await?;
    }
    let car = db::cars::get(&mut *tx, &access)
        .await?
        .ok_or(ApiError::NotFound)?;
    let plates = db::cars::plates(&mut *tx, &access).await?;
    tx.commit().await?;
    Ok(Json(CarResponse::new(car, plates)?))
}

/// Deletes the car (owner only). It disappears for everyone at once and is
/// purged after 30 days. Open invitations to it end. Everyone whose default
/// car it was gets their only remaining car as default if they see exactly
/// one, else none.
#[utoipa::path(
    delete,
    path = "/cars/{car_id}",
    tag = "cars",
    params(("car_id" = Uuid, Path, description = "The car")),
    responses(
        (status = 204, description = "Deleted"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: only the owner deletes the car", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn remove(
    State(state): State<AppState>,
    access: CarAccess<Own>,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.pool.begin().await?;
    if !db::cars::soft_delete(&mut *tx, &access).await? {
        return Err(ApiError::NotFound);
    }
    let revoked = db::cars::revoke_open_invitations(&mut *tx, &access).await?;
    db::audit::record(
        &mut *tx,
        Some(access.user_id()),
        Action::CarDeleted,
        Some(("car", access.car_id())),
        json!({ "invitations_revoked": revoked }),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// A new plate.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreatePlate {
    /// 1 to 20 characters; stored trimmed, runs of spaces as one, in
    /// capitals. Unique per car.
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
    access: &CarAccess<Own>,
) -> Result<(), ApiError> {
    db::audit::record(
        executor,
        Some(access.user_id()),
        Action::CarUpdated,
        Some(("car", access.car_id())),
        json!({ "fields": ["plates"] }),
    )
    .await?;
    Ok(())
}

#[utoipa::path(
    get,
    path = "/cars/{car_id}/plates",
    tag = "cars",
    params(("car_id" = Uuid, Path, description = "The car")),
    responses(
        (status = 200, description = "The plates, in order", body = Vec<PlateResponse>),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn plates(
    State(state): State<AppState>,
    access: CarAccess<Read>,
) -> Result<Json<Vec<PlateResponse>>, ApiError> {
    let plates = db::cars::plates(&state.pool, &access).await?;
    Ok(Json(plates.into_iter().map(PlateResponse::from).collect()))
}

/// Adds a plate at the end of the list (owner only). At most 10 per car.
#[utoipa::path(
    post,
    path = "/cars/{car_id}/plates",
    tag = "cars",
    params(("car_id" = Uuid, Path, description = "The car")),
    request_body = CreatePlate,
    responses(
        (status = 201, description = "Added", body = PlateResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: only the owner changes plates", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`too_many_plates`: remove one first", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`plate`: `required`, `too_long`, `invalid`, `taken` (the car has it already); `note`: `too_long`, `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn add_plate(
    State(state): State<AppState>,
    access: CarAccess<Own>,
    ApiJson(body): ApiJson<CreatePlate>,
) -> Result<(StatusCode, Json<PlateResponse>), ApiError> {
    let plate = normalize_plate(&body.plate)?;
    let note = plate_note(body.note.as_deref())?;
    let mut tx = state.pool.begin().await?;
    let count = db::cars::lock_plates(&mut *tx, &access)
        .await?
        .ok_or(ApiError::NotFound)?;
    if count >= MAX_PLATES {
        return Err(ApiError::Conflict("too_many_plates"));
    }
    let added = db::cars::add_plate(&mut *tx, &access, &plate, note.as_deref())
        .await?
        .ok_or_else(|| ApiError::field("plate", "taken"))?;
    audit_plates(&mut *tx, &access).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(added.into())))
}

/// Changes a plate (owner only). A plate ID of another car is not found.
#[utoipa::path(
    put,
    path = "/cars/{car_id}/plates/{plate_id}",
    tag = "cars",
    params(
        ("car_id" = Uuid, Path, description = "The car"),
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
    access: CarAccess<Own>,
    ApiPath((_, plate_id)): ApiPath<(Uuid, Uuid)>,
    ApiJson(body): ApiJson<UpdatePlate>,
) -> Result<Json<PlateResponse>, ApiError> {
    let plate = normalize_plate(&body.plate)?;
    let note = plate_note(body.note.as_deref())?;
    let mut tx = state.pool.begin().await?;
    db::cars::lock_plates(&mut *tx, &access)
        .await?
        .ok_or(ApiError::NotFound)?;
    let updated =
        match db::cars::update_plate(&mut *tx, &access, plate_id, &plate, note.as_deref()).await {
            Ok(Some(updated)) => updated,
            Ok(None) => return Err(ApiError::NotFound),
            Err(sqlx::Error::Database(error)) if error.is_unique_violation() => {
                return Err(ApiError::field("plate", "taken"));
            }
            Err(error) => return Err(error.into()),
        };
    let mut order: Vec<Uuid> = db::cars::plates(&mut *tx, &access)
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
    db::cars::set_plate_order(&mut *tx, &access, &order).await?;
    audit_plates(&mut *tx, &access).await?;
    tx.commit().await?;
    Ok(Json(PlateResponse {
        position: i16::try_from(index).unwrap_or(i16::MAX),
        ..updated.into()
    }))
}

/// Removes a plate (owner only). A plate ID of another car is not found.
#[utoipa::path(
    delete,
    path = "/cars/{car_id}/plates/{plate_id}",
    tag = "cars",
    params(
        ("car_id" = Uuid, Path, description = "The car"),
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
    access: CarAccess<Own>,
    ApiPath((_, plate_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.pool.begin().await?;
    db::cars::lock_plates(&mut *tx, &access)
        .await?
        .ok_or(ApiError::NotFound)?;
    if !db::cars::delete_plate(&mut *tx, &access, plate_id).await? {
        return Err(ApiError::NotFound);
    }
    let order: Vec<Uuid> = db::cars::plates(&mut *tx, &access)
        .await?
        .into_iter()
        .map(|plate| plate.id)
        .collect();
    db::cars::set_plate_order(&mut *tx, &access, &order).await?;
    audit_plates(&mut *tx, &access).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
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

    /// With stops, the currency is locked (through the API: `tests/fuel_stops.rs`).
    #[test]
    fn the_currency_is_locked_once_the_car_has_stops() {
        assert!(check_currency_change("CHF", "EUR", 0).is_ok());
        assert!(check_currency_change("CHF", "CHF", 3).is_ok());
        assert_eq!(
            check_currency_change("CHF", "EUR", 1).unwrap_err().code(),
            "currency_locked"
        );
    }
}
