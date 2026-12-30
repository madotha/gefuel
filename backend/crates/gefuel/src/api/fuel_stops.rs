//! `/vehicles/{vehicle_id}/fuel-stops`: the fuel stops of a vehicle.
//!
//! - Everyone with a role for the vehicle reads them; members and the owner add,
//!   edit, delete and restore every stop of the vehicle, not only their own
//!   (architecture, section 7). No role: 404, read-only: 403.
//! - The server calculates everything (`gefuel-calc`): the client sends what
//!   the user typed, never a derived value.
//! - A create may carry the stop's ID (`UUIDv7`), which makes it repeatable:
//!   see [`create`].
//! - Every write locks the vehicle's row first, so the odometer order and the
//!   vehicle's currency hold until the write is done.
//! - Audit entries hold IDs and field names, never contents.

use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
};

use axum::{
    Json,
    extract::{Query, State, rejection::QueryRejection},
    http::StatusCode,
};
use gefuel_calc::{
    Deletion, EurRate, FullAtPurchase, Fx, FxSource, OdometerStop, PaidEntry, PriceEntry, Pricing,
    PricingInput, StopConsumption, check_odometer_order, compute_pricing, convert_to_vehicle,
    price_per_l, resolve_fx, round_half_away, settle_deletions, stop_consumptions, stop_order,
    stops_after_gaps, validate_fx_rate, validate_pricing,
};
use rust_decimal::{Decimal, prelude::ToPrimitive};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::{Connection, PgConnection, Postgres, Transaction};
use time::{Date, Duration, OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};
use utoipa::{IntoParams, ToSchema};
use uuid::{Uuid, Variant};

use crate::{
    access::vehicle::{LogStop, Read, Requirement, VehicleAccess, Write},
    api::{
        extract::{ApiJson, ApiPath},
        vehicles::{
            FuelType, ODOMETER_LIMIT_KM, date_text, decimal_text, earliest_date,
            parse_fuel_type_other,
        },
    },
    currency,
    db::{
        self,
        audit::Action,
        fuel_stops::{DeletedStop, Existing, FuelStop, Locked, Origin, StopFields, TimelineStop},
        limits::{self, Adding, EntryKind},
    },
    error::{ApiError, FieldError, NextStop, OdometerNeighbour, OdometerNeighbours, ProblemDoc},
    text,
    web::AppState,
};

/// Stops per page of the list unless the request says otherwise.
pub(super) const PAGE_SIZE: usize = 50;
/// Most stops per page.
pub(super) const PAGE_MAX: usize = 200;
/// Longest text to search for, in characters.
const SEARCH_MAX: usize = 100;
/// Most stops one batch changes.
pub(super) const BATCH_MAX: usize = 200;
/// Most stops one question about gaps names: as many as a selection may have.
const GAPS_MAX: usize = 5000;
/// Longest station name, in characters.
pub const STATION_NAME_MAX: usize = 100;
/// Longest note, in characters.
pub const NOTE_MAX: usize = 1000;
/// Longest tag, in characters.
pub const TAG_MAX: usize = 30;
/// Tags one stop may have.
pub const MAX_TAGS: usize = 10;
/// Decimals of a coordinate (about 10 cm).
const COORDINATE_DECIMALS: u32 = 6;
/// A trip meter shows less than this (`NUMERIC(7,1)`).
const TRIP_LIMIT_KM: Decimal = Decimal::from_parts(1_000_000, 0, 0, false, 0);
const LATITUDE_LIMIT: Decimal = Decimal::from_parts(90, 0, 0, false, 0);
const LONGITUDE_LIMIT: Decimal = Decimal::from_parts(180, 0, 0, false, 0);
/// Offsets from UTC in use anywhere, in minutes (-12:00 to +14:00).
const UTC_OFFSETS: std::ops::RangeInclusive<i16> = -720..=840;
/// `paid_total_vehicle` is below this (`NUMERIC(12,3)`).
pub(super) const TOTAL_LIMIT: Decimal = Decimal::from_parts(1_000_000_000, 0, 0, false, 0);

/// Which pump price the user typed; the server derives the other one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PriceEntryKind {
    /// `pump_total` was typed.
    Total,
    /// `pump_price_per_l` was typed.
    Unit,
}

impl PriceEntryKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Total => "total",
            Self::Unit => "unit",
        }
    }

    fn stored(value: &str) -> Self {
        if value == Self::Unit.as_str() {
            Self::Unit
        } else {
            Self::Total
        }
    }
}

/// Whether the amount paid is calculated or typed from the receipt.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PaidEntryKind {
    /// Pump total minus litres x coupon.
    #[default]
    Calculated,
    /// `paid_total` was typed.
    Typed,
}

impl PaidEntryKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Calculated => "calculated",
            Self::Typed => "typed",
        }
    }

    fn stored(value: &str) -> Self {
        if value == Self::Typed.as_str() {
            Self::Typed
        } else {
            Self::Calculated
        }
    }
}

/// Where the exchange rate comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FxSourceKind {
    /// The stop is in the vehicle's currency; the rate is 1.
    Same,
    /// The ECB's euro reference rates, published on `fx_rate_date`.
    Ecb,
    /// Typed by the user.
    Manual,
}

impl From<FxSource> for FxSourceKind {
    fn from(source: FxSource) -> Self {
        match source {
            FxSource::Same => Self::Same,
            FxSource::Ecb => Self::Ecb,
            FxSource::Manual => Self::Manual,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConsumptionState {
    /// Nothing to show: a partial fill, an unknown odometer, or the first
    /// full stop.
    None,
    /// A full stop whose stretch cannot be measured (a stop in it was missed,
    /// or no distance was driven).
    Void,
    /// A full stop with the consumption since the previous full stop.
    Known,
}

/// The consumption of the stretch a full stop closes; always calculated from
/// the vehicle's stops as they are now.
#[derive(Debug, Serialize, ToSchema)]
pub struct ConsumptionResponse {
    pub state: ConsumptionState,
    /// Decimal string with 2 decimals; only when `state` is `known`.
    pub l_per_100km: Option<String>,
}

impl From<StopConsumption> for ConsumptionResponse {
    fn from(consumption: StopConsumption) -> Self {
        let (state, value) = match consumption {
            StopConsumption::None => (ConsumptionState::None, None),
            StopConsumption::Void => (ConsumptionState::Void, None),
            StopConsumption::Value(value) => (ConsumptionState::Known, Some(value.to_string())),
        };
        Self {
            state,
            l_per_100km: value,
        }
    }
}

/// A fuel stop. Decimals are strings: money with its currency's decimals,
/// prices per litre with 3, everything else without trailing zeros.
#[derive(Debug, Serialize, ToSchema)]
pub struct FuelStopResponse {
    pub id: Uuid,
    /// With the offset it was entered in.
    #[serde(with = "time::serde::rfc3339")]
    pub occurred_at: OffsetDateTime,
    /// The date as entered, `YYYY-MM-DD`; periods use it.
    #[schema(format = Date)]
    pub local_date: String,
    /// `null`: unknown.
    pub odometer_km: Option<String>,
    /// Trip meter A: the distance since the last stop, as read; `null`: not logged.
    pub trip_a_km: Option<String>,
    /// Trip meter B: a running distance, as read; `null`: not logged.
    pub trip_b_km: Option<String>,
    pub is_full: bool,
    /// A fuel-up before this stop was not logged.
    pub missed_previous: bool,
    pub volume_l: String,
    pub price_entry: PriceEntryKind,
    /// In `currency`, like the other prices.
    pub pump_total: String,
    pub pump_price_per_l: String,
    pub coupon_per_l: Option<String>,
    pub paid_entry: PaidEntryKind,
    pub paid_total: String,
    /// `paid_total` per litre.
    pub paid_price_per_l: String,
    /// ISO 4217 code of the stop.
    pub currency: String,
    /// Units of the vehicle's currency for 1 unit of `currency`, fixed when the
    /// stop was saved.
    pub fx_rate: String,
    pub fx_source: FxSourceKind,
    /// Publication date of the rate; only for `ecb`.
    #[schema(format = Date)]
    pub fx_rate_date: Option<String>,
    /// The amount paid in the vehicle's currency; statistics use it.
    pub paid_total_vehicle: String,
    /// Only when it differs from the vehicle's.
    pub fuel_type: Option<FuelType>,
    /// The name of the fuel as typed (`E85`); only with `fuel_type` `other`.
    pub fuel_type_other: Option<String>,
    pub station_name: Option<String>,
    pub station_lat: Option<String>,
    pub station_lon: Option<String>,
    /// The station of OpenStreetMap it was taken over from, e.g. `node/123`.
    pub station_osm_id: Option<String>,
    pub tags: Vec<String>,
    pub note: Option<String>,
    pub consumption: ConsumptionResponse,
    /// Send it back with an edit.
    pub version: i32,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

pub(super) fn money_decimals(code: &str) -> u32 {
    currency::decimals(code).unwrap_or(gefuel_calc::pricing::MAX_CURRENCY_DECIMALS)
}

/// Money with its currency's decimals.
pub(super) fn money(value: Decimal, code: &str) -> String {
    round_half_away(value, money_decimals(code)).to_string()
}

/// An instant with the offset it was entered in.
pub(super) fn as_entered(at: OffsetDateTime, utc_offset_minutes: i16) -> OffsetDateTime {
    UtcOffset::from_whole_seconds(i32::from(utc_offset_minutes) * 60)
        .map_or(at, |offset| at.to_offset(offset))
}

impl FuelStopResponse {
    pub(super) fn new(stop: FuelStop, consumption: StopConsumption) -> Self {
        Self {
            id: stop.id,
            occurred_at: as_entered(stop.occurred_at, stop.utc_offset_minutes),
            local_date: date_text(stop.local_date),
            odometer_km: stop.odometer_km.map(decimal_text),
            trip_a_km: stop.trip_a_km.map(decimal_text),
            trip_b_km: stop.trip_b_km.map(decimal_text),
            is_full: stop.is_full,
            missed_previous: stop.missed_previous,
            volume_l: decimal_text(stop.volume_l),
            price_entry: PriceEntryKind::stored(&stop.price_entry),
            pump_total: money(stop.pump_total, &stop.currency),
            // A 0 comes from the database without its decimals.
            pump_price_per_l: round_half_away(
                stop.pump_price_per_l,
                gefuel_calc::pricing::PRICE_PER_L_DECIMALS,
            )
            .to_string(),
            coupon_per_l: stop.coupon_per_l.map(decimal_text),
            paid_entry: PaidEntryKind::stored(&stop.paid_entry),
            paid_total: money(stop.paid_total, &stop.currency),
            paid_price_per_l: price_per_l(stop.paid_total, stop.volume_l).to_string(),
            fx_rate: decimal_text(stop.fx_rate),
            fx_source: fx_source(&stop.fx_source).into(),
            fx_rate_date: stop.fx_rate_date.map(date_text),
            paid_total_vehicle: money(stop.paid_total_vehicle, &stop.vehicle_currency),
            currency: stop.currency,
            fuel_type: stop.fuel_type.as_deref().map(FuelType::parse),
            fuel_type_other: stop.fuel_type_other,
            station_name: stop.station_name,
            station_lat: stop.station_lat.map(decimal_text),
            station_lon: stop.station_lon.map(decimal_text),
            station_osm_id: stop.station_osm_id,
            tags: stop.tags,
            note: stop.note,
            consumption: consumption.into(),
            version: stop.version,
            created_at: stop.created_at,
            updated_at: stop.updated_at,
        }
    }
}

pub(super) fn fx_source(stored: &str) -> FxSource {
    match stored {
        "same" => FxSource::Same,
        "ecb" => FxSource::Ecb,
        _ => FxSource::Manual,
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct FuelStopPage {
    /// Newest first.
    pub stops: Vec<FuelStopResponse>,
    /// Pass as `before` for the next page (with the same `year` and `q`); `null` on
    /// the last page.
    pub next_cursor: Option<Uuid>,
    pub matching: Matching,
    /// Every year in which the vehicle has stops, newest first, whatever `year` and `q`
    /// say (dates as entered).
    pub years: Vec<i32>,
}

/// Everything that matches `year` and `q`, on all pages together.
#[derive(Debug, Serialize, ToSchema)]
pub struct Matching {
    pub stop_count: usize,
    /// Litres.
    pub volume_l: String,
    /// Amount paid, in the vehicle's currency.
    pub paid_total: String,
    /// ISO 4217 code of the vehicle.
    pub currency: String,
}

/// Tells a field that was left out (`None`) from `null` (`Some(None)`).
#[allow(clippy::option_option)]
pub(super) fn present<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(deserializer).map(Some)
}

fn yes() -> bool {
    true
}

/// A new fuel stop, as typed. Numbers are decimal strings with a point.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[allow(clippy::option_option)]
pub struct CreateFuelStop {
    /// A `UUIDv7` made by the client, so a repeated request creates the stop
    /// once. Left out: made by the server.
    #[serde(default)]
    pub id: Option<Uuid>,
    /// RFC 3339 with the offset of the place, e.g. `2026-03-08T14:30:00+01:00`.
    /// From 1886 to one day from now.
    #[schema(format = DateTime)]
    pub occurred_at: String,
    /// Kilometres, 0 or more, below 10 000 000, up to 1 decimal. `null`:
    /// unknown (must be said; leaving it out is `required`).
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, required = true)]
    pub odometer_km: Option<Option<String>>,
    /// Trip meter A, reset at every stop: kilometres, 0 to 999 999.9, up to 1 decimal.
    #[serde(default)]
    pub trip_a_km: Option<String>,
    /// Trip meter B, a running distance: like `trip_a_km`.
    #[serde(default)]
    pub trip_b_km: Option<String>,
    /// Left out: `true`.
    #[serde(default = "yes")]
    pub is_full: bool,
    /// A fuel-up before this stop was not logged. Left out: `false`.
    #[serde(default)]
    pub missed_previous: bool,
    /// Litres, more than 0, below 10 000, up to 3 decimals.
    pub volume_l: String,
    /// Which of the two prices is sent.
    pub price_entry: PriceEntryKind,
    /// Only with `price_entry` `total`; up to the currency's decimals. `0`: the fuel was free. Then
    /// there is neither `coupon_per_l` nor a `paid_total` above 0 (`not_allowed`); `paid_entry` is
    /// stored as `calculated`.
    #[serde(default)]
    pub pump_total: Option<String>,
    /// Only with `price_entry` `unit`; up to 3 decimals. `0` as for `pump_total`.
    #[serde(default)]
    pub pump_price_per_l: Option<String>,
    /// Discount per litre, up to 4 decimals. Not for free fuel.
    #[serde(default)]
    pub coupon_per_l: Option<String>,
    /// Left out: `calculated`.
    #[serde(default)]
    pub paid_entry: PaidEntryKind,
    /// Only with `paid_entry` `typed`; it may be above the pump total, or `0` (a voucher for all of it).
    #[serde(default)]
    pub paid_total: Option<String>,
    /// ISO 4217 code in capitals. Left out: the vehicle's currency.
    #[serde(default)]
    pub currency: Option<String>,
    /// Units of the vehicle's currency for 1 unit of `currency`, up to 8
    /// decimals. Ignored when both are the same. Left out: the ECB rate of the
    /// stop's date (see `/exchange-rates`), if there is one.
    #[serde(default)]
    pub fx_rate: Option<String>,
    /// Only when it differs from the vehicle's.
    #[serde(default)]
    pub fuel_type: Option<FuelType>,
    /// The name of the fuel, only with `fuel_type` `other`: up to 50
    /// characters; empty means none.
    #[serde(default)]
    pub fuel_type_other: Option<String>,
    /// Up to 100 characters; empty means none.
    #[serde(default)]
    pub station_name: Option<String>,
    /// Degrees, -90 to 90, up to 6 decimals; only together with `station_lon`.
    #[serde(default)]
    pub station_lat: Option<String>,
    /// Degrees, -180 to 180, up to 6 decimals.
    #[serde(default)]
    pub station_lon: Option<String>,
    /// The `osm_id` of a station taken over from the map, whatever name it is given here.
    /// Only with `station_name`.
    #[serde(default)]
    pub station_osm_id: Option<String>,
    /// Up to 10, each up to 30 characters; empty ones and repeated ones
    /// (ignoring case) are dropped.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Up to 1000 characters, line breaks allowed; empty means none.
    #[serde(default)]
    pub note: Option<String>,
}

/// All editable fields of a fuel stop, and the version they replace. Same
/// rules as at creation; an optional field left out is emptied, except
/// `fx_rate`, `trip_a_km` and `trip_b_km`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[allow(clippy::option_option)]
pub struct UpdateFuelStop {
    /// The `version` of the stop as read.
    pub version: i32,
    #[schema(format = DateTime)]
    pub occurred_at: String,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, required = true)]
    pub odometer_km: Option<Option<String>>,
    /// Left out: stays as it is (an app that does not know the field must not delete it).
    /// `null`: emptied.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub trip_a_km: Option<Option<String>>,
    /// Like `trip_a_km`.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub trip_b_km: Option<Option<String>>,
    pub is_full: bool,
    pub missed_previous: bool,
    pub volume_l: String,
    pub price_entry: PriceEntryKind,
    #[serde(default)]
    pub pump_total: Option<String>,
    #[serde(default)]
    pub pump_price_per_l: Option<String>,
    #[serde(default)]
    pub coupon_per_l: Option<String>,
    pub paid_entry: PaidEntryKind,
    #[serde(default)]
    pub paid_total: Option<String>,
    pub currency: String,
    /// Left out while `currency` stays the same: the stop keeps its rate and
    /// where it came from.
    #[serde(default)]
    pub fx_rate: Option<String>,
    /// Gives up the stored rate, also a typed one, for the ECB rate of the stop's
    /// date. Not together with `fx_rate`. Left out: `false`.
    #[serde(default)]
    pub refresh_fx_rate: bool,
    #[serde(default)]
    pub fuel_type: Option<FuelType>,
    #[serde(default)]
    pub fuel_type_other: Option<String>,
    #[serde(default)]
    pub station_name: Option<String>,
    #[serde(default)]
    pub station_lat: Option<String>,
    #[serde(default)]
    pub station_lon: Option<String>,
    /// Left out: stays as long as the place stays (an app that does not know the field).
    /// `null`: emptied.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub station_osm_id: Option<Option<String>>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// The fields of a create or an edit as typed, before they are checked.
#[allow(clippy::option_option)]
pub(super) struct Typed {
    occurred_at: String,
    odometer_km: Option<Option<String>>,
    trip_a_km: Option<String>,
    trip_b_km: Option<String>,
    is_full: bool,
    missed_previous: bool,
    volume_l: String,
    price_entry: PriceEntryKind,
    pump_total: Option<String>,
    pump_price_per_l: Option<String>,
    coupon_per_l: Option<String>,
    paid_entry: PaidEntryKind,
    paid_total: Option<String>,
    currency: Option<String>,
    fx_rate: Option<String>,
    fuel_type: Option<FuelType>,
    fuel_type_other: Option<String>,
    station_name: Option<String>,
    station_lat: Option<String>,
    station_lon: Option<String>,
    station_osm_id: Option<String>,
    tags: Vec<String>,
    note: Option<String>,
}

impl From<CreateFuelStop> for Typed {
    fn from(body: CreateFuelStop) -> Self {
        Self {
            occurred_at: body.occurred_at,
            odometer_km: body.odometer_km,
            trip_a_km: body.trip_a_km,
            trip_b_km: body.trip_b_km,
            is_full: body.is_full,
            missed_previous: body.missed_previous,
            volume_l: body.volume_l,
            price_entry: body.price_entry,
            pump_total: body.pump_total,
            pump_price_per_l: body.pump_price_per_l,
            coupon_per_l: body.coupon_per_l,
            paid_entry: body.paid_entry,
            paid_total: body.paid_total,
            currency: body.currency,
            fx_rate: body.fx_rate,
            fuel_type: body.fuel_type,
            fuel_type_other: body.fuel_type_other,
            station_name: body.station_name,
            station_lat: body.station_lat,
            station_lon: body.station_lon,
            station_osm_id: body.station_osm_id,
            tags: body.tags,
            note: body.note,
        }
    }
}

impl UpdateFuelStop {
    /// What the request does not say about the trip meters and the station's OSM ID stays as
    /// it is stored; the ID only if the stop is still at that station.
    fn keep_unsaid(&mut self, stored: &FuelStop) {
        let as_stored = |km: Option<Decimal>| km.map(decimal_text);
        self.trip_a_km
            .get_or_insert_with(|| as_stored(stored.trip_a_km));
        self.trip_b_km
            .get_or_insert_with(|| as_stored(stored.trip_b_km));
        let same = |typed: &Option<String>, stored: Option<Decimal>| {
            typed.as_deref().and_then(|typed| number(typed).ok()) == stored
        };
        let stays = self
            .station_name
            .as_deref()
            .is_some_and(|name| !name.trim().is_empty())
            && same(&self.station_lat, stored.station_lat)
            && same(&self.station_lon, stored.station_lon);
        self.station_osm_id
            .get_or_insert_with(|| stored.station_osm_id.clone().filter(|_| stays));
    }
}

impl From<UpdateFuelStop> for Typed {
    fn from(body: UpdateFuelStop) -> Self {
        Self {
            occurred_at: body.occurred_at,
            odometer_km: body.odometer_km,
            trip_a_km: body.trip_a_km.flatten(),
            trip_b_km: body.trip_b_km.flatten(),
            is_full: body.is_full,
            missed_previous: body.missed_previous,
            volume_l: body.volume_l,
            price_entry: body.price_entry,
            pump_total: body.pump_total,
            pump_price_per_l: body.pump_price_per_l,
            coupon_per_l: body.coupon_per_l,
            paid_entry: body.paid_entry,
            paid_total: body.paid_total,
            currency: Some(body.currency),
            fx_rate: body.fx_rate,
            fuel_type: body.fuel_type,
            fuel_type_other: body.fuel_type_other,
            station_name: body.station_name,
            station_lat: body.station_lat,
            station_lon: body.station_lon,
            station_osm_id: body.station_osm_id.flatten(),
            tags: body.tags,
            note: body.note,
        }
    }
}

/// A checked stop without its exchange rate, which may need stored rates.
#[derive(Debug)]
pub(super) struct Draft {
    occurred_at: OffsetDateTime,
    odometer_km: Option<Decimal>,
    trip_a_km: Option<Decimal>,
    trip_b_km: Option<Decimal>,
    is_full: bool,
    missed_previous: bool,
    volume_l: Decimal,
    price_entry: PriceEntryKind,
    coupon_per_l: Option<Decimal>,
    paid_entry: PaidEntryKind,
    pricing: Pricing,
    currency: String,
    typed_rate: Option<Decimal>,
    fuel_type: Option<FuelType>,
    fuel_type_other: Option<String>,
    station_name: Option<String>,
    pin: Option<(Decimal, Decimal)>,
    station_osm_id: Option<String>,
    tags: Vec<String>,
    note: Option<String>,
}

/// Collects the rejected fields, so all are reported at once.
#[derive(Default)]
pub(super) struct Errors(Vec<FieldError>);

impl Errors {
    pub(super) fn push(&mut self, field: &str, code: &str) {
        self.0.push(FieldError::new(field, code));
    }

    fn has(&self, field: &str) -> bool {
        self.0.iter().any(|error| error.field == field)
    }

    /// The value, or none and an error for the field.
    pub(super) fn take<T>(&mut self, field: &str, value: Result<T, &'static str>) -> Option<T> {
        value.map_err(|code| self.push(field, code)).ok()
    }

    /// The checked value, unless a field was rejected.
    pub(super) fn finish<T>(self, value: T) -> Result<T, ApiError> {
        if self.0.is_empty() {
            Ok(value)
        } else {
            Err(ApiError::Validation(self.0))
        }
    }
}

/// A plain decimal string (`45`, `45.5`, `-1`): no exponent, spaces or `+`.
/// Limits are checked by the caller.
pub(super) fn number(typed: &str) -> Result<Decimal, &'static str> {
    let unsigned = typed.strip_prefix('-').unwrap_or(typed);
    let (whole, fraction) = match unsigned.split_once('.') {
        Some((whole, fraction)) if !fraction.is_empty() => (whole, fraction),
        Some(_) => return Err("invalid"),
        None => (unsigned, ""),
    };
    let digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty()
        || whole.len() > 12
        || fraction.len() > 15
        || !digits(whole)
        || !digits(fraction)
    {
        return Err("invalid");
    }
    Decimal::from_str_exact(typed).map_err(|_| "invalid")
}

/// Decimals that count (`1.850` has 2).
pub(super) fn check_decimals(value: Decimal, most: u32) -> Result<Decimal, &'static str> {
    if value.normalize().scale() > most {
        Err("too_many_decimals")
    } else {
        Ok(value)
    }
}

pub(super) fn parse_odometer(typed: &str) -> Result<Decimal, &'static str> {
    let km = number(typed)?;
    if km < Decimal::ZERO || km >= ODOMETER_LIMIT_KM {
        return Err("out_of_range");
    }
    check_decimals(km, 1)
}

fn parse_trip(typed: &str) -> Result<Decimal, &'static str> {
    let km = number(typed)?;
    if km < Decimal::ZERO || km >= TRIP_LIMIT_KM {
        return Err("out_of_range");
    }
    check_decimals(km, 1)
}

fn parse_coordinate(typed: &str, limit: Decimal) -> Result<Decimal, &'static str> {
    let degrees = number(typed)?;
    if degrees.abs() > limit {
        return Err("out_of_range");
    }
    check_decimals(degrees, COORDINATE_DECIMALS)
}

/// A coordinate in millionths of a degree; `limit` in degrees.
pub(super) fn parse_coordinate_micro(typed: &str, limit: i32) -> Result<i32, &'static str> {
    let degrees = parse_coordinate(typed, Decimal::from(limit))?;
    (degrees * Decimal::from(1_000_000))
        .to_i32()
        .ok_or("out_of_range")
}

/// The instant in the offset it was typed with, to the microsecond (what the
/// database keeps).
pub(super) fn parse_occurred_at(
    typed: &str,
    now: OffsetDateTime,
) -> Result<OffsetDateTime, &'static str> {
    let at = OffsetDateTime::parse(typed, &Rfc3339).map_err(|_| "invalid")?;
    let at = at
        .replace_nanosecond(at.nanosecond() / 1000 * 1000)
        .map_err(|_| "invalid")?;
    if !UTC_OFFSETS.contains(&at.offset().whole_minutes()) {
        return Err("invalid");
    }
    if at.date() < earliest_date() || at > now + Duration::DAY {
        return Err("out_of_range");
    }
    Ok(at)
}

/// A name of up to 100 characters: trimmed; empty means none.
pub(super) fn parse_name(typed: Option<&str>) -> Result<Option<String>, &'static str> {
    let Some(name) = typed.map(str::trim).filter(|name| !name.is_empty()) else {
        return Ok(None);
    };
    if name.chars().count() > STATION_NAME_MAX {
        return Err("too_long");
    }
    if text::has_hidden(name) {
        return Err("invalid");
    }
    Ok(Some(name.to_owned()))
}

/// `node/1`, `way/1` or `relation/1`; whether there is such a station is not checked, it
/// may be gone from the map.
fn parse_osm_id(typed: Option<&str>, named: bool) -> Result<Option<String>, &'static str> {
    let Some(typed) = typed else {
        return Ok(None);
    };
    let valid = typed.split_once('/').is_some_and(|(kind, number)| {
        matches!(kind, "node" | "way" | "relation")
            && (1..=18).contains(&number.len())
            && !number.starts_with('0')
            && number.bytes().all(|byte| byte.is_ascii_digit())
    });
    if !valid {
        Err("invalid")
    } else if named {
        Ok(Some(typed.to_owned()))
    } else {
        Err("not_allowed")
    }
}

/// Like the station name, but with line breaks.
pub(super) fn parse_note(typed: Option<&str>) -> Result<Option<String>, &'static str> {
    let note = typed.unwrap_or_default().replace("\r\n", "\n");
    let note = note.trim();
    if note.is_empty() {
        return Ok(None);
    }
    if note.chars().count() > NOTE_MAX {
        return Err("too_long");
    }
    if note.chars().any(|c| c != '\n' && text::is_hidden(c)) {
        return Err("invalid");
    }
    Ok(Some(note.to_owned()))
}

/// A typed exchange rate; its limits count only when the currency is `foreign`.
pub(super) fn parse_fx_rate(typed: &str, foreign: bool) -> Result<Decimal, &'static str> {
    let rate = number(typed)?;
    match validate_fx_rate(rate) {
        Some(error) if foreign => Err(error.code.as_str()),
        _ => Ok(rate),
    }
}

/// Trimmed, runs of spaces as one; empty and repeated tags (ignoring case)
/// are dropped.
pub(super) fn parse_tags(typed: &[String]) -> Result<Vec<String>, &'static str> {
    let mut tags: Vec<String> = Vec::new();
    for tag in typed {
        let tag = tag.split_whitespace().collect::<Vec<_>>().join(" ");
        if tag.is_empty() {
            continue;
        }
        if tag.chars().count() > TAG_MAX {
            return Err("too_long");
        }
        if text::has_hidden(&tag) {
            return Err("invalid");
        }
        if tags.iter().any(|t| t.to_lowercase() == tag.to_lowercase()) {
            continue;
        }
        if tags.len() == MAX_TAGS {
            return Err("too_many");
        }
        tags.push(tag);
    }
    Ok(tags)
}

impl Typed {
    /// Checks everything that does not depend on other rows; every rejected
    /// field is reported at once.
    pub(super) fn check(
        self,
        vehicle_currency: &str,
        now: OffsetDateTime,
    ) -> Result<Draft, ApiError> {
        let mut errors = Errors::default();
        let occurred_at = errors.take("occurred_at", parse_occurred_at(&self.occurred_at, now));
        let odometer_km = match &self.odometer_km {
            None => {
                errors.push("odometer_km", "required");
                None
            }
            Some(None) => None,
            Some(Some(km)) => errors.take("odometer_km", parse_odometer(km)),
        };
        let mut trip = |field: &str, typed: Option<&str>| {
            typed.and_then(|km| errors.take(field, parse_trip(km)))
        };
        let trips = (
            trip("trip_a_km", self.trip_a_km.as_deref()),
            trip("trip_b_km", self.trip_b_km.as_deref()),
        );
        let currency = self
            .currency
            .as_deref()
            .unwrap_or(vehicle_currency)
            .to_owned();
        let decimals = currency::decimals(&currency);
        if decimals.is_none() {
            errors.push("currency", "unknown_currency");
        }
        let typed_rate = self.fx_rate.as_deref().and_then(|rate| {
            let foreign = currency != vehicle_currency;
            errors.take("fx_rate", parse_fx_rate(rate, foreign))
        });
        let coupon_per_l = self
            .coupon_per_l
            .as_deref()
            .and_then(|coupon| errors.take("coupon_per_l", number(coupon)));
        let volume_l = errors.take("volume_l", number(&self.volume_l));
        let pricing = self.pricing(&mut errors, volume_l, coupon_per_l, decimals);
        let pin = parse_pin(
            &mut errors,
            self.station_lat.as_deref(),
            self.station_lon.as_deref(),
        );
        let fuel_type_other = errors.take(
            "fuel_type_other",
            parse_fuel_type_other(self.fuel_type, self.fuel_type_other.as_deref()),
        );
        let station_name = errors.take("station_name", parse_name(self.station_name.as_deref()));
        let named = !matches!(station_name, Some(None));
        let station_osm_id = errors.take(
            "station_osm_id",
            parse_osm_id(self.station_osm_id.as_deref(), named),
        );
        let tags = errors.take("tags", parse_tags(&self.tags));
        let note = errors.take("note", parse_note(self.note.as_deref()));

        let (Some(occurred_at), Some(volume_l), Some(pricing), true) =
            (occurred_at, volume_l, pricing, errors.0.is_empty())
        else {
            return Err(ApiError::Validation(errors.0));
        };
        // Free fuel with "paid 0" says the same twice: it is stored in one way.
        let paid_entry = if pricing.pump_total.is_zero() {
            PaidEntryKind::Calculated
        } else {
            self.paid_entry
        };
        Ok(Draft {
            occurred_at,
            odometer_km,
            trip_a_km: trips.0,
            trip_b_km: trips.1,
            is_full: self.is_full,
            missed_previous: self.missed_previous,
            volume_l,
            price_entry: self.price_entry,
            coupon_per_l,
            paid_entry,
            pricing,
            currency,
            typed_rate,
            fuel_type: self.fuel_type,
            fuel_type_other: fuel_type_other.flatten(),
            station_name: station_name.flatten(),
            pin,
            station_osm_id: station_osm_id.flatten(),
            tags: tags.unwrap_or_default(),
            note: note.flatten(),
        })
    }

    /// The prices. A derived value is never accepted from the client: it is
    /// refused (`not_allowed`) instead of silently dropped.
    fn pricing(
        &self,
        errors: &mut Errors,
        volume_l: Option<Decimal>,
        coupon_per_l: Option<Decimal>,
        decimals: Option<u32>,
    ) -> Option<Pricing> {
        let mut entered = |field: &str, typed: Option<&str>, wanted: bool| match (typed, wanted) {
            (Some(value), true) => errors.take(field, number(value)),
            (None, true) => {
                errors.push(field, "required");
                None
            }
            (Some(_), false) => {
                errors.push(field, "not_allowed");
                None
            }
            (None, false) => None,
        };
        let by_total = self.price_entry == PriceEntryKind::Total;
        let paid_typed = self.paid_entry == PaidEntryKind::Typed;
        let total = entered("pump_total", self.pump_total.as_deref(), by_total);
        let unit = entered(
            "pump_price_per_l",
            self.pump_price_per_l.as_deref(),
            !by_total,
        );
        let paid = entered("paid_total", self.paid_total.as_deref(), paid_typed);
        let readable = volume_l.is_some()
            && (total.is_some() || unit.is_some())
            && paid.is_some() == paid_typed
            && coupon_per_l.is_some() == self.coupon_per_l.is_some()
            && decimals.is_some();

        // An unreadable value is replaced by 1, only to check the others too.
        let input = PricingInput {
            volume_l: volume_l.unwrap_or(Decimal::ONE),
            price: if by_total {
                PriceEntry::Total(total.unwrap_or(Decimal::ONE))
            } else {
                PriceEntry::Unit(unit.unwrap_or(Decimal::ONE))
            },
            coupon_per_l,
            paid: match self.paid_entry {
                PaidEntryKind::Calculated => PaidEntry::Calculated,
                PaidEntryKind::Typed => PaidEntry::Typed(paid.unwrap_or(Decimal::ONE)),
            },
            currency_decimals: decimals.unwrap_or(gefuel_calc::pricing::MAX_CURRENCY_DECIMALS),
        };
        let result = if readable {
            compute_pricing(&input)
        } else {
            Err(validate_pricing(&input))
        };
        result
            .map_err(|found| {
                for error in found {
                    // One that cannot be read, or is missing, has its error already.
                    if !errors.has(error.field.as_str()) {
                        errors.push(error.field.as_str(), error.code.as_str());
                    }
                }
            })
            .ok()
    }
}

/// The pin: both coordinates or none.
fn parse_pin(
    errors: &mut Errors,
    lat: Option<&str>,
    lon: Option<&str>,
) -> Option<(Decimal, Decimal)> {
    if lat.is_none() && lon.is_none() {
        return None;
    }
    let mut one = |field: &str, typed: Option<&str>, limit: Decimal| {
        errors.take(
            field,
            typed
                .ok_or("required")
                .and_then(|typed| parse_coordinate(typed, limit)),
        )
    };
    let lat = one("station_lat", lat, LATITUDE_LIMIT);
    let lon = one("station_lon", lon, LONGITUDE_LIMIT);
    lat.zip(lon)
}

impl Draft {
    pub(super) fn local_date(&self) -> Date {
        self.occurred_at.date()
    }

    pub(super) fn currency(&self) -> &str {
        &self.currency
    }

    /// SHA-256 of what the user typed, in one form (`45.50` is `45.5`), for
    /// recognising a repeated create. Derived values and the automatic
    /// exchange rate are left out: they are the server's. Empty fields are
    /// left out too, so a field added later does not change the hash of a
    /// request without it. Do not rename or reorder what is here.
    fn hash(&self) -> [u8; 32] {
        let mut parts: Vec<(&str, String)> = vec![
            (
                "occurred_at",
                self.occurred_at.unix_timestamp_nanos().to_string(),
            ),
            (
                "utc_offset",
                self.occurred_at.offset().whole_minutes().to_string(),
            ),
            ("is_full", self.is_full.to_string()),
            ("missed_previous", self.missed_previous.to_string()),
            ("volume_l", decimal_text(self.volume_l)),
            match self.price_entry {
                PriceEntryKind::Total => ("pump_total", decimal_text(self.pricing.pump_total)),
                PriceEntryKind::Unit => (
                    "pump_price_per_l",
                    decimal_text(self.pricing.pump_price_per_l),
                ),
            },
            ("currency", self.currency.clone()),
        ];
        let mut add = |name, value: Option<String>| {
            if let Some(value) = value {
                parts.push((name, value));
            }
        };
        add("odometer_km", self.odometer_km.map(decimal_text));
        add("coupon_per_l", self.coupon_per_l.map(decimal_text));
        add(
            "paid_total",
            (self.paid_entry == PaidEntryKind::Typed)
                .then(|| decimal_text(self.pricing.paid_total)),
        );
        add("fx_rate", self.typed_rate.map(decimal_text));
        add("fuel_type", self.fuel_type.map(|f| f.as_str().to_owned()));
        add("fuel_type_other", self.fuel_type_other.clone());
        add("station_name", self.station_name.clone());
        add("station_lat", self.pin.map(|(lat, _)| decimal_text(lat)));
        add("station_lon", self.pin.map(|(_, lon)| decimal_text(lon)));
        for tag in &self.tags {
            add("tag", Some(tag.clone()));
        }
        add("note", self.note.clone());
        add("trip_a_km", self.trip_a_km.map(decimal_text));
        add("trip_b_km", self.trip_b_km.map(decimal_text));
        add("station_osm_id", self.station_osm_id.clone());
        hash_of(&parts)
    }

    /// Adds the exchange rate: `kept` (an edit that leaves the rate alone),
    /// else by the order of `resolve_fx` from the stored ECB `rates`.
    pub(super) fn finish(
        self,
        vehicle_currency: &str,
        kept: Option<Fx>,
        rates: &[EurRate],
    ) -> Result<StopFields, ApiError> {
        let payment = Payment {
            amount: self.pricing.paid_total,
            currency: &self.currency,
            date: self.local_date(),
            typed_rate: self.typed_rate,
        };
        let (fx, paid_total_vehicle) = payment.exchange(vehicle_currency, kept, rates)?;
        Ok(StopFields {
            occurred_at: self.occurred_at,
            local_date: self.local_date(),
            utc_offset_minutes: self.occurred_at.offset().whole_minutes(),
            odometer_km: self.odometer_km,
            trip_a_km: self.trip_a_km,
            trip_b_km: self.trip_b_km,
            is_full: self.is_full,
            missed_previous: self.missed_previous,
            volume_l: self.volume_l,
            price_entry: self.price_entry.as_str(),
            pump_total: self.pricing.pump_total,
            pump_price_per_l: self.pricing.pump_price_per_l,
            coupon_per_l: self.coupon_per_l,
            paid_entry: self.paid_entry.as_str(),
            paid_total: self.pricing.paid_total,
            currency: self.currency,
            fx_rate: fx.rate,
            fx_source: fx.source.as_str(),
            fx_rate_date: fx.rate_date,
            paid_total_vehicle,
            fuel_type: self.fuel_type.map(FuelType::as_str),
            fuel_type_other: self.fuel_type_other,
            station_name: self.station_name,
            station_lat: self.pin.map(|(lat, _)| lat),
            station_lon: self.pin.map(|(_, lon)| lon),
            station_osm_id: self.station_osm_id,
            tags: self.tags,
            note: self.note,
        })
    }
}

/// SHA-256 of named values in this order.
pub(super) fn hash_of(parts: &[(&str, String)]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    for (name, value) in parts {
        // The length keeps a value from running into the next name.
        hasher.update(format!("{name}:{}:{value}\n", value.len()));
    }
    hasher.finalize().into()
}

/// An amount paid, as typed.
pub(super) struct Payment<'a> {
    pub amount: Decimal,
    pub currency: &'a str,
    /// It decides which ECB rate counts.
    pub date: Date,
    pub typed_rate: Option<Decimal>,
}

impl Payment<'_> {
    /// The exchange rate and the amount in the vehicle's currency. The rate is `kept` (an edit
    /// that leaves it alone), else by the order of `resolve_fx` from the stored ECB `rates`.
    pub(super) fn exchange(
        &self,
        vehicle_currency: &str,
        kept: Option<Fx>,
        rates: &[EurRate],
    ) -> Result<(Fx, Decimal), ApiError> {
        let fx = match kept {
            Some(fx) => fx,
            None => resolve_fx(
                self.currency,
                vehicle_currency,
                self.date,
                self.typed_rate,
                rates,
            )
            .map_err(|error| ApiError::field(error.field.as_str(), error.code.as_str()))?,
        };
        let decimals = currency::decimals(vehicle_currency).ok_or_else(|| {
            ApiError::Internal(format!("unknown vehicle currency {vehicle_currency}").into())
        })?;
        let converted = convert_to_vehicle(self.amount, fx.rate, decimals);
        // The rate alone is in range, but the amount it gives may not be.
        if converted <= Decimal::ZERO && self.amount > Decimal::ZERO {
            return Err(ApiError::field("fx_rate", "not_positive"));
        }
        if converted >= TOTAL_LIMIT {
            return Err(ApiError::field("fx_rate", "too_large"));
        }
        Ok((fx, converted))
    }
}

/// Has the ECB rates for a stop fetched if they are missing. Before the vehicle is
/// locked, because it can take seconds; nothing is decided here, and a field that is
/// wrong is reported later.
pub(super) async fn ensure_rates<R: Requirement>(
    state: &AppState,
    access: &VehicleAccess<R>,
    currency: &str,
    occurred_at: &str,
) -> Result<(), ApiError> {
    let Ok(at) = parse_occurred_at(occurred_at, OffsetDateTime::now_utc()) else {
        return Ok(());
    };
    let vehicle_currency = db::fuel_stops::vehicle_currency(&state.pool, access).await?;
    if currency::decimals(currency).is_some()
        && vehicle_currency.is_some_and(|vehicle| vehicle != currency)
    {
        state.rates.ensure(&state.pool, at.date()).await?;
    }
    Ok(())
}

/// A `UUIDv7`, the only kind of ID a client may choose.
pub(super) fn is_client_id(id: Uuid) -> bool {
    id.get_version_num() == 7 && id.get_variant() == Variant::RFC4122
}

/// The names of the fields that differ (for the audit log; never values).
fn changed_fields(before: &FuelStop, after: &StopFields) -> Vec<&'static str> {
    [
        (
            "occurred_at",
            before.occurred_at != after.occurred_at
                || before.utc_offset_minutes != after.utc_offset_minutes,
        ),
        ("odometer_km", before.odometer_km != after.odometer_km),
        ("trip_a_km", before.trip_a_km != after.trip_a_km),
        ("trip_b_km", before.trip_b_km != after.trip_b_km),
        ("is_full", before.is_full != after.is_full),
        (
            "missed_previous",
            before.missed_previous != after.missed_previous,
        ),
        ("volume_l", before.volume_l != after.volume_l),
        ("price_entry", before.price_entry != after.price_entry),
        ("pump_total", before.pump_total != after.pump_total),
        (
            "pump_price_per_l",
            before.pump_price_per_l != after.pump_price_per_l,
        ),
        ("coupon_per_l", before.coupon_per_l != after.coupon_per_l),
        ("paid_entry", before.paid_entry != after.paid_entry),
        ("paid_total", before.paid_total != after.paid_total),
        ("currency", before.currency != after.currency),
        (
            "fx_rate",
            before.fx_rate != after.fx_rate
                || before.fx_source != after.fx_source
                || before.fx_rate_date != after.fx_rate_date,
        ),
        ("fuel_type", before.fuel_type.as_deref() != after.fuel_type),
        (
            "fuel_type_other",
            before.fuel_type_other != after.fuel_type_other,
        ),
        ("station_name", before.station_name != after.station_name),
        (
            "station_position",
            before.station_lat != after.station_lat || before.station_lon != after.station_lon,
        ),
        (
            "station_osm_id",
            before.station_osm_id != after.station_osm_id,
        ),
        ("tags", before.tags != after.tags),
        ("note", before.note != after.note),
    ]
    .into_iter()
    .filter_map(|(name, differs)| differs.then_some(name))
    .collect()
}

/// What a create finds under its ID: a repeat (`Ok`), or the defined answer.
/// Only the user's own stop of this vehicle is told apart; everything else is
/// `id_taken`, which says nothing about whose stop it is.
fn check_repeat(existing: &Existing, hash: &[u8]) -> Result<(), ApiError> {
    if !existing.own {
        return Err(ApiError::Conflict("id_taken"));
    }
    if existing.deleted {
        return Err(ApiError::Conflict("stop_deleted"));
    }
    if existing.create_hash.as_deref() != Some(hash) {
        return Err(ApiError::Conflict("stop_exists"));
    }
    Ok(())
}

/// The consumption of every stop.
pub(super) fn consumptions(
    timeline: &[TimelineStop],
    purchase: Option<FullAtPurchase>,
) -> HashMap<Uuid, StopConsumption> {
    stop_consumptions(timeline, purchase)
        .into_iter()
        .map(|result| (result.id, result.consumption))
        .collect()
}

/// Locks the vehicle for a write and returns its currency. The role is checked
/// again under that lock: removed since the request began gives 404, read-only
/// by now 403, archived by now `409 vehicle_archived`.
pub(super) async fn lock_for_write(
    conn: &mut PgConnection,
    access: &VehicleAccess<Write>,
) -> Result<String, ApiError> {
    Ok(lock(conn, access).await?.currency)
}

async fn lock<R: Requirement>(
    conn: &mut PgConnection,
    access: &VehicleAccess<R>,
) -> Result<Locked, ApiError> {
    let locked = db::fuel_stops::lock_vehicle(conn, access)
        .await?
        .ok_or(ApiError::NotFound)?;
    VehicleAccess::<R>::check(locked.role, locked.archived.is_some())?;
    Ok(locked)
}

/// The stop as it is now, with its consumption.
async fn load<R: Requirement>(
    connection: &mut PgConnection,
    access: &VehicleAccess<R>,
    stop_id: Uuid,
) -> Result<FuelStopResponse, ApiError> {
    let stop = db::fuel_stops::get(&mut *connection, access, stop_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let timeline = db::fuel_stops::timeline(&mut *connection, access).await?;
    let purchase = db::vehicles::full_at_purchase(&mut *connection, access).await?;
    let consumption = consumptions(&timeline, purchase)
        .remove(&stop_id)
        .unwrap_or(StopConsumption::None);
    Ok(FuelStopResponse::new(stop, consumption))
}

/// Refuses an odometer that does not lie between the nearest earlier and
/// later known ones. `timeline`: the vehicle's stops, read while its row is locked.
pub(super) async fn check_order(
    connection: &mut PgConnection,
    access: &VehicleAccess<Write>,
    timeline: &[TimelineStop],
    stop_id: Uuid,
    occurred_at: OffsetDateTime,
    odometer_km: Option<Decimal>,
) -> Result<(), ApiError> {
    let stops: Vec<OdometerStop<Uuid>> = timeline
        .iter()
        .map(|stop| OdometerStop {
            id: stop.id,
            occurred_at: stop.occurred_at,
            odometer_km: stop.odometer_km,
        })
        .collect();
    let stop = OdometerStop {
        id: stop_id,
        occurred_at,
        odometer_km,
    };
    let Err(conflict) = check_odometer_order(&stops, &stop) else {
        return Ok(());
    };
    let previous = conflict.previous.map(|stop| stop.id);
    let next = conflict.next.map(|stop| stop.id);
    let ids: Vec<Uuid> = previous.into_iter().chain(next).collect();
    // Read again for the offset they were entered in.
    let rows = db::fuel_stops::by_ids(&mut *connection, access, &ids).await?;
    let neighbour = |id: Option<Uuid>| {
        let row = rows.iter().find(|row| Some(row.id) == id)?;
        Some(OdometerNeighbour {
            id: row.id,
            occurred_at: as_entered(row.occurred_at, row.utc_offset_minutes),
            odometer_km: decimal_text(row.odometer_km?),
        })
    };
    Err(ApiError::OdometerOutOfOrder(Box::new(OdometerNeighbours {
        previous: neighbour(previous),
        next: neighbour(next),
    })))
}

/// The stops to mark when deleting these together would distort the consumption, oldest first.
async fn next_after_gaps(
    connection: &mut PgConnection,
    access: &VehicleAccess<Write>,
    timeline: &[TimelineStop],
    deleted: &[Uuid],
) -> Result<Vec<NextStop>, ApiError> {
    let purchase = db::vehicles::full_at_purchase(&mut *connection, access).await?;
    let ids = stops_after_gaps(timeline, deleted, purchase);
    let rows = db::fuel_stops::by_ids(&mut *connection, access, &ids).await?;
    Ok(ids
        .iter()
        .filter_map(|id| rows.iter().find(|row| row.id == *id))
        .map(|row| NextStop {
            id: row.id,
            version: row.version,
            local_date: date_text(row.local_date),
        })
        .collect())
}

/// Sets or takes back the mark "a stop before this one is missing", with its audit entry.
async fn set_mark(
    connection: &mut PgConnection,
    access: &VehicleAccess<Write>,
    stop_id: Uuid,
    missed: bool,
) -> Result<(), ApiError> {
    db::fuel_stops::set_missed_previous(&mut *connection, access, stop_id, missed).await?;
    let fields = Some(&["missed_previous"][..]);
    audit(connection, access, Action::FuelStopUpdated, stop_id, fields).await
}

/// Deletes one stop. False when it is not there (any more).
async fn delete_stop(
    connection: &mut PgConnection,
    access: &VehicleAccess<Write>,
    stop_id: Uuid,
) -> Result<bool, ApiError> {
    if !db::fuel_stops::soft_delete(&mut *connection, access, stop_id).await? {
        return Ok(false);
    }
    audit(connection, access, Action::FuelStopDeleted, stop_id, None).await?;
    Ok(true)
}

/// Brings one deleted stop back; refused when its odometer does not fit between the stops of the
/// `timeline`. After a refusal the caller rolls back.
async fn restore_stop(
    connection: &mut PgConnection,
    access: &VehicleAccess<Write>,
    timeline: &[TimelineStop],
    stop: &TimelineStop,
) -> Result<(), ApiError> {
    db::fuel_stops::restore(&mut *connection, access, stop.id).await?;
    check_order(
        connection,
        access,
        timeline,
        stop.id,
        stop.occurred_at,
        stop.odometer_km,
    )
    .await?;
    audit(connection, access, Action::FuelStopRestored, stop.id, None).await
}

/// The marks after a restore: those that the deletions of the `restored` stops set go, except
/// where another stop is still missing for which they stand (`settle_deletions`).
/// `timeline`: the stops as they are now, with the restored ones.
async fn settle_marks(
    connection: &mut PgConnection,
    access: &VehicleAccess<Write>,
    timeline: &mut [TimelineStop],
    restored: &[DeletedStop],
) -> Result<(), ApiError> {
    let Some(oldest) = restored.iter().map(|stop| stop.deleted_at).min() else {
        return Ok(());
    };
    // Every deletion since then, by its time.
    let mut since: BTreeMap<OffsetDateTime, Deletion<Uuid>> = BTreeMap::new();
    let none = || Deletion {
        missing: Vec::new(),
        flagged: Vec::new(),
    };
    for stop in restored {
        since.entry(stop.deleted_at).or_insert_with(none);
    }
    for row in db::fuel_stops::deleted_since(&mut *connection, access, oldest).await? {
        let deletion = since.entry(row.deleted_at).or_insert_with(none);
        deletion.missing.push(row.stop);
    }
    for (id, time) in db::fuel_stops::marked_since(&mut *connection, access, oldest).await? {
        if let Some(deletion) = since.get_mut(&time) {
            deletion.flagged.push(id);
        }
    }
    let (times, deletions): (Vec<_>, Vec<_>) = since.into_iter().unzip();
    let purchase = db::vehicles::full_at_purchase(&mut *connection, access).await?;
    let back: Vec<Uuid> = restored.iter().map(|stop| stop.stop.id).collect();
    let settled = settle_deletions(timeline, &back, &deletions, purchase);
    for (at, time) in times.iter().enumerate() {
        let joined = settled.joined.iter().filter(|(_, to)| *to == at);
        let joined: Vec<Uuid> = joined.map(|(id, _)| *id).collect();
        if !joined.is_empty() {
            db::fuel_stops::join_deletion(&mut *connection, access, &joined, *time).await?;
        }
    }
    for (ids, missed) in [(settled.take_back, false), (settled.set, true)] {
        for id in ids {
            set_mark(connection, access, id, missed).await?;
            if let Some(stop) = timeline.iter_mut().find(|stop| stop.id == id) {
                stop.missed_previous = missed;
            }
        }
    }
    Ok(())
}

/// Saves an edit: what differs from the stop as it is, or nothing. False: nothing differed.
async fn save(
    connection: &mut PgConnection,
    access: &VehicleAccess<Write>,
    timeline: &[TimelineStop],
    before: &FuelStop,
    fields: &StopFields,
) -> Result<bool, ApiError> {
    let changed = changed_fields(before, fields);
    if changed.is_empty() {
        return Ok(false);
    }
    check_order(
        connection,
        access,
        timeline,
        before.id,
        fields.occurred_at,
        fields.odometer_km,
    )
    .await?;
    db::fuel_stops::update(&mut *connection, access, before.id, fields).await?;
    audit(
        connection,
        access,
        Action::FuelStopUpdated,
        before.id,
        Some(&changed),
    )
    .await?;
    Ok(true)
}

async fn audit(
    connection: &mut PgConnection,
    access: &VehicleAccess<Write>,
    action: Action,
    stop_id: Uuid,
    fields: Option<&[&str]>,
) -> Result<(), ApiError> {
    let mut detail = json!({ "vehicle_id": access.vehicle_id() });
    if let Some(fields) = fields {
        detail["fields"] = json!(fields);
    }
    db::audit::record(
        connection,
        Some(access.user_id()),
        action,
        Some(("fuel_stop", stop_id)),
        detail,
    )
    .await?;
    Ok(())
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub struct FuelStopQuery {
    /// Cursor: the `next_cursor` of the previous page.
    #[param(value_type = Option<Uuid>)]
    pub before: Option<String>,
    /// Stops per page, 1 to 200, default 50.
    #[param(value_type = Option<u32>, minimum = 1, maximum = 200)]
    pub limit: Option<String>,
    /// Only the stops of this year (dates as entered).
    #[param(value_type = Option<u32>, minimum = 1886, maximum = 9999)]
    pub year: Option<String>,
    /// Only the stops with this text in the station name, the note or a tag, ignoring
    /// case, accents and repeated spaces; `%`, `_` and every other character stand
    /// for themselves. Up to 100 characters; empty: every stop.
    pub q: Option<String>,
}

/// A whole number in a query.
pub(super) fn whole_number(
    typed: &str,
    range: std::ops::RangeInclusive<usize>,
) -> Result<usize, &'static str> {
    if typed.is_empty() || !typed.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("invalid");
    }
    match typed.parse() {
        Ok(number) if range.contains(&number) => Ok(number),
        // Too many digits for a number are out of range too.
        _ => Err("out_of_range"),
    }
}

/// Which stops the list and the months are about.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Filter {
    pub(super) year: Option<i32>,
    pub(super) text: Option<String>,
}

impl Filter {
    pub(super) fn check(errors: &mut Errors, year: Option<&str>, q: Option<&str>) -> Self {
        let year = year
            .and_then(|typed| errors.take("year", whole_number(typed, 1886..=9999)))
            .and_then(|year| i32::try_from(year).ok());
        let text = q.map(str::trim).filter(|text| !text.is_empty());
        let text = text.and_then(|text| {
            errors.take(
                "q",
                if text.chars().count() > SEARCH_MAX {
                    Err("too_long")
                } else if text::has_hidden(text) {
                    Err("invalid")
                } else {
                    Ok(text.to_owned())
                },
            )
        });
        Self { year, text }
    }

    pub(super) fn parse(year: Option<&str>, q: Option<&str>) -> Result<Self, ApiError> {
        let mut errors = Errors::default();
        let filter = Self::check(&mut errors, year, q);
        errors.finish(filter)
    }

    /// The stops of the `timeline` that match. Whatever is calculated from more than one stop
    /// (consumption) needs the whole timeline, never this.
    pub(super) async fn apply<'a, R: Requirement>(
        &self,
        connection: &mut PgConnection,
        access: &VehicleAccess<R>,
        timeline: &'a [TimelineStop],
    ) -> Result<Vec<&'a TimelineStop>, ApiError> {
        let found: Option<HashSet<Uuid>> = match &self.text {
            None => None,
            Some(text) => Some(
                db::fuel_stops::matching_ids(connection, access, text)
                    .await?
                    .into_iter()
                    .collect(),
            ),
        };
        Ok(timeline
            .iter()
            .filter(|stop| self.year.is_none_or(|year| stop.local_date.year() == year))
            .filter(|stop| found.as_ref().is_none_or(|ids| ids.contains(&stop.id)))
            .collect())
    }
}

/// The vehicle's fuel stops, newest first (by `occurred_at`), each with the consumption it
/// closes. `year` and `q` choose the stops; the consumption is always calculated from
/// all stops of the vehicle.
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/fuel-stops",
    operation_id = "list_fuel_stops",
    tag = "fuel-stops",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle"), FuelStopQuery),
    responses(
        (status = 200, description = "One page of stops", body = FuelStopPage),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`before`: `invalid` (also for an unknown parameter); `limit`, `year`: `invalid`, `out_of_range`; `q`: `too_long`, `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    query: Result<Query<FuelStopQuery>, QueryRejection>,
) -> Result<Json<FuelStopPage>, ApiError> {
    let Query(query) = query.map_err(|_| ApiError::field("before", "invalid"))?;
    let mut errors = Errors::default();
    let before = query.before.as_deref();
    let before = before
        .and_then(|typed| errors.take("before", Uuid::try_parse(typed).map_err(|_| "invalid")));
    let limit = query.limit.as_deref();
    let limit = limit
        .and_then(|typed| errors.take("limit", whole_number(typed, 1..=PAGE_MAX)))
        .unwrap_or(PAGE_SIZE);
    let filter = Filter::check(&mut errors, query.year.as_deref(), query.q.as_deref());
    let filter = errors.finish(filter)?;

    // One snapshot for all queries, so the page and the totals belong together.
    let mut tx = state
        .pool
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await?;
    let currency = db::fuel_stops::vehicle_currency(&mut *tx, &access)
        .await?
        .ok_or(ApiError::NotFound)?;
    let cursor = match before {
        None => None,
        Some(id) => Some(
            db::fuel_stops::cursor(&mut *tx, &access, id)
                .await?
                .ok_or_else(|| ApiError::field("before", "invalid"))?,
        ),
    };
    let timeline = db::fuel_stops::timeline(&mut *tx, &access).await?;
    let mut order = filter.apply(&mut tx, &access, &timeline).await?;
    let matching = Matching {
        stop_count: order.len(),
        volume_l: decimal_text(order.iter().map(|stop| stop.volume_l).sum()),
        paid_total: money(
            order.iter().map(|stop| stop.paid_total_vehicle).sum(),
            &currency,
        ),
        currency,
    };
    if let Some(cursor) = &cursor {
        order.retain(|stop| stop_order(stop, cursor) == Ordering::Less);
    }
    order.sort_by(|a, b| stop_order(b, a));
    let more = order.len() > limit;
    let ids: Vec<Uuid> = order.iter().take(limit).map(|stop| stop.id).collect();
    let mut rows: HashMap<Uuid, FuelStop> = db::fuel_stops::by_ids(&mut *tx, &access, &ids)
        .await?
        .into_iter()
        .map(|row| (row.id, row))
        .collect();
    let purchase = db::vehicles::full_at_purchase(&mut *tx, &access).await?;
    tx.commit().await?;
    let consumptions = consumptions(&timeline, purchase);
    let stops = ids
        .iter()
        .filter_map(|id| rows.remove(id))
        .map(|row| {
            let consumption = consumptions
                .get(&row.id)
                .copied()
                .unwrap_or(StopConsumption::None);
            FuelStopResponse::new(row, consumption)
        })
        .collect();
    let years: BTreeSet<i32> = timeline.iter().map(|stop| stop.local_date.year()).collect();
    Ok(Json(FuelStopPage {
        stops,
        next_cursor: if more { ids.last().copied() } else { None },
        matching,
        years: years.into_iter().rev().collect(),
    }))
}

/// Logs a fuel stop (members and the owner).
///
/// With a client-made `id` the request can be repeated safely: the same
/// request again answers 200 with the stop as it is now and changes nothing.
/// The same ID otherwise answers 409: `stop_exists` (the user's own stop of
/// this vehicle, sent with other values: read it and edit it), `stop_deleted`
/// (the user's own stop of this vehicle, deleted since), `id_taken` (any other
/// stop; nothing about it is told: use a new ID).
///
/// An archived vehicle still takes a new stop that waited on a phone without a connection: one with an
/// `id` that the client made before the vehicle was archived, from before that moment, and whose day (as
/// entered) is not after the day it was archived on. Any other answers `409 vehicle_archived`.
#[utoipa::path(
    post,
    path = "/vehicles/{vehicle_id}/fuel-stops",
    operation_id = "create_fuel_stop",
    tag = "fuel-stops",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    request_body = CreateFuelStop,
    responses(
        (status = 200, description = "A repeat: the stop exists already", body = FuelStopResponse),
        (status = 201, description = "Created", body = FuelStopResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: read-only members add no stops", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`stop_exists`, `stop_deleted`, `id_taken`: see above; `odometer_out_of_order`: the odometer does not lie between the stops in `neighbours`; `vehicle_archived`: see above; `too_many_fuel_stops`: the vehicle has 20 000, or all vehicles of its owner 100 000 (deleted ones count for 30 days)", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`id`: `invalid` (no `UUIDv7`); `occurred_at`: `invalid`, `out_of_range`; `odometer_km`: `required`, `invalid`, `too_many_decimals`, `out_of_range`; `volume_l`, `pump_total`, `pump_price_per_l`, `coupon_per_l`, `paid_total`, `fx_rate`: `invalid`, `not_positive`, `too_many_decimals`, `too_large`; the prices also `required`, `not_allowed` (the value the server derives; `coupon_per_l` and `paid_total` for free fuel); `coupon_per_l`: `coupon_too_large`; `currency`: `unknown_currency`; `fx_rate`: `fx_rate_required` (told once the other fields are right); `fuel_type_other`: `not_allowed` (another fuel type), `too_long`, `invalid`; `station_name`, `note`: `too_long`, `invalid`; `station_osm_id`: `invalid`, `not_allowed` (without `station_name`); `station_lat`, `station_lon`: `required`, `invalid`, `too_many_decimals`, `out_of_range`; `tags`: `too_many`, `too_long`, `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    access: VehicleAccess<LogStop>,
    ApiJson(body): ApiJson<CreateFuelStop>,
) -> Result<(StatusCode, Json<FuelStopResponse>), ApiError> {
    let stop_id = match body.id {
        None => Uuid::now_v7(),
        Some(id) if is_client_id(id) => id,
        Some(_) => return Err(ApiError::field("id", "invalid")),
    };
    let client_id = body.id;
    if let (None, Some(currency)) = (&body.fx_rate, &body.currency) {
        // For a stop that an archived vehicle will not take, nobody is asked for a rate.
        let archived = db::fuel_stops::archive_state(&state.pool, &access).await?;
        let taken = parse_occurred_at(&body.occurred_at, OffsetDateTime::now_utc())
            .is_ok_and(|at| access.for_stop(at, client_id, archived).is_ok());
        if taken {
            ensure_rates(&state, &access, currency, &body.occurred_at).await?;
        }
    }
    let mut tx = state.pool.begin().await?;
    let vehicle = lock(&mut tx, &access).await?;
    let vehicle_currency = vehicle.currency;
    let draft = Typed::from(body).check(&vehicle_currency, OffsetDateTime::now_utc())?;
    let hash = draft.hash();
    // Before the rules that depend on other rows: a repeat must succeed even
    // when newer stops or missing rates would refuse it today.
    if let Some(existing) = db::fuel_stops::existing(&mut *tx, &access, stop_id).await? {
        check_repeat(&existing, &hash)?;
        let stop = load(&mut tx, &access, stop_id).await?;
        return Ok((StatusCode::OK, Json(stop)));
    }
    let access = access.for_stop(draft.occurred_at, client_id, vehicle.archived)?;
    let adding = Adding {
        vehicle_id: access.vehicle_id(),
        new_of: None,
        entries: 1,
    };
    if !limits::entries_fit(&mut tx, EntryKind::FuelStop, &[adding], true).await? {
        return Err(ApiError::Conflict("too_many_fuel_stops"));
    }
    let rates = state
        .rates
        .stored(
            &mut tx,
            [&draft.currency, &vehicle_currency],
            draft.local_date(),
        )
        .await?;
    let fields = draft.finish(&vehicle_currency, None, &rates)?;
    let timeline = db::fuel_stops::timeline(&mut *tx, &access).await?;
    check_order(
        &mut tx,
        &access,
        &timeline,
        stop_id,
        fields.occurred_at,
        fields.odometer_km,
    )
    .await?;
    if !db::fuel_stops::create(&mut *tx, &access, stop_id, Origin::Typed(&hash), &fields).await? {
        // Taken in the meantime. Creates on this vehicle wait for its lock, so it
        // is a stop of another vehicle.
        return Err(ApiError::Conflict("id_taken"));
    }
    audit(&mut tx, &access, Action::FuelStopCreated, stop_id, None).await?;
    let stop = load(&mut tx, &access, stop_id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(stop)))
}

#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/fuel-stops/{stop_id}",
    operation_id = "show_fuel_stop",
    tag = "fuel-stops",
    params(
        ("vehicle_id" = Uuid, Path, description = "The vehicle"),
        ("stop_id" = Uuid, Path, description = "The fuel stop"),
    ),
    responses(
        (status = 200, description = "The stop", body = FuelStopResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such stop on this vehicle, or deleted", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn show(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    ApiPath((_, stop_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<Json<FuelStopResponse>, ApiError> {
    let mut connection = state.pool.acquire().await?;
    Ok(Json(load(&mut connection, &access, stop_id).await?))
}

/// Replaces the stop's fields (members and the owner, also stops others
/// logged). The `version` must be the current one, else `409
/// version_conflict` with the current stop in `current`. The exchange rate
/// stays as it is, also when the date changes, unless another one is typed,
/// `refresh_fx_rate` is set or the currency changes.
#[utoipa::path(
    put,
    path = "/vehicles/{vehicle_id}/fuel-stops/{stop_id}",
    operation_id = "update_fuel_stop",
    tag = "fuel-stops",
    params(
        ("vehicle_id" = Uuid, Path, description = "The vehicle"),
        ("stop_id" = Uuid, Path, description = "The fuel stop"),
    ),
    request_body = UpdateFuelStop,
    responses(
        (status = 200, description = "The stop as it is now (new `version` if anything changed)", body = FuelStopResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: read-only members edit no stops", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such stop on this vehicle, or deleted", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`version_conflict`: changed in the meantime (`current` holds the stop as it is now); `odometer_out_of_order`: the odometer does not lie between the stops in `neighbours`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "As at creation; `refresh_fx_rate`: `not_allowed` (together with `fx_rate`)", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn update(
    State(state): State<AppState>,
    access: VehicleAccess<Write>,
    ApiPath((_, stop_id)): ApiPath<(Uuid, Uuid)>,
    ApiJson(mut body): ApiJson<UpdateFuelStop>,
) -> Result<Json<FuelStopResponse>, ApiError> {
    let version = body.version;
    let refresh = body.refresh_fx_rate;
    if refresh && body.fx_rate.is_some() {
        return Err(ApiError::field("refresh_fx_rate", "not_allowed"));
    }
    if body.fx_rate.is_none() {
        let stored = db::fuel_stops::get(&state.pool, &access, stop_id).await?;
        if stored.is_some_and(|stop| refresh || stop.currency != body.currency) {
            ensure_rates(&state, &access, &body.currency, &body.occurred_at).await?;
        }
    }
    let mut tx = state.pool.begin().await?;
    let vehicle_currency = lock_for_write(&mut tx, &access).await?;
    let before = db::fuel_stops::get(&mut *tx, &access, stop_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    body.keep_unsaid(&before);
    let draft = Typed::from(body).check(&vehicle_currency, OffsetDateTime::now_utc())?;
    if before.version != version {
        let current = load(&mut tx, &access, stop_id).await?;
        let current = serde_json::to_value(current).map_err(ApiError::internal)?;
        return Err(ApiError::VersionConflict(Box::new(current)));
    }
    let kept =
        (!refresh && draft.typed_rate.is_none() && draft.currency == before.currency).then(|| Fx {
            rate: before.fx_rate,
            source: fx_source(&before.fx_source),
            rate_date: before.fx_rate_date,
        });
    let rates = state
        .rates
        .stored(
            &mut tx,
            [&draft.currency, &vehicle_currency],
            draft.local_date(),
        )
        .await?;
    let fields = draft.finish(&vehicle_currency, kept, &rates)?;
    let timeline = db::fuel_stops::timeline(&mut *tx, &access).await?;
    save(&mut tx, &access, &timeline, &before, &fields).await?;
    let stop = load(&mut tx, &access, stop_id).await?;
    tx.commit().await?;
    Ok(Json(stop))
}

/// What a deletion does when the consumption would look too low without the stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum OnGap {
    /// Delete nothing and answer `consumption_gap` with the next stop.
    Ask,
    /// Delete, and mark the next stop with `missed_previous`.
    Mark,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub struct RemoveFuelStopQuery {
    /// Left out: delete whatever it does to the consumption.
    #[param(inline)]
    pub on_gap: Option<OnGap>,
    /// Only with `on_gap=mark`: the ID in `next_stop` of the answer to `ask`.
    pub next_stop: Option<Uuid>,
    /// Only with `on_gap=mark`: the version in `next_stop` of the answer to `ask`.
    pub next_version: Option<i32>,
}

impl RemoveFuelStopQuery {
    fn check(&self) -> Result<(), ApiError> {
        let mark = self.on_gap == Some(OnGap::Mark);
        let errors: Vec<FieldError> = [
            ("next_stop", self.next_stop.is_some()),
            ("next_version", self.next_version.is_some()),
        ]
        .into_iter()
        .filter(|(_, sent)| *sent != mark)
        .map(|(field, _)| FieldError::new(field, if mark { "required" } else { "not_allowed" }))
        .collect();
        if errors.is_empty() {
            Ok(())
        } else {
            Err(ApiError::Validation(errors))
        }
    }
}

/// Deletes the stop (members and the owner, also stops others logged). It can
/// be restored until it is purged after 30 days.
///
/// When a real stop is deleted between two full tanks, its litres are missing
/// and the consumption looks too low. `on_gap` says what to do then: ask first
/// (`409 consumption_gap`, nothing is deleted), or also mark the next stop with
/// `missed_previous`, so that this stretch has no consumption. Both happen or
/// neither; restoring the stop takes the mark back, unless the marked stop was
/// changed since.
#[utoipa::path(
    delete,
    path = "/vehicles/{vehicle_id}/fuel-stops/{stop_id}",
    operation_id = "remove_fuel_stop",
    tag = "fuel-stops",
    params(
        ("vehicle_id" = Uuid, Path, description = "The vehicle"),
        ("stop_id" = Uuid, Path, description = "The fuel stop"),
        RemoveFuelStopQuery,
    ),
    responses(
        (status = 204, description = "Deleted"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: read-only members delete no stops", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such stop on this vehicle, or deleted already", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`consumption_gap`: nothing is deleted; `next_stop` is the stop to mark. With `on_gap=mark`: it is not the stop sent, or not in that version", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`on_gap`: `invalid` (or another parameter that cannot be read); `next_stop`, `next_version`: `required`, `not_allowed` (without `on_gap=mark`)", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn remove(
    State(state): State<AppState>,
    access: VehicleAccess<Write>,
    ApiPath((_, stop_id)): ApiPath<(Uuid, Uuid)>,
    query: Result<Query<RemoveFuelStopQuery>, QueryRejection>,
) -> Result<StatusCode, ApiError> {
    let Query(query) = query.map_err(|_| ApiError::field("on_gap", "invalid"))?;
    query.check()?;
    let mut tx = state.pool.begin().await?;
    lock_for_write(&mut tx, &access).await?;
    let next = if query.on_gap.is_some() {
        let timeline = db::fuel_stops::timeline(&mut *tx, &access).await?;
        next_after_gaps(&mut tx, &access, &timeline, &[stop_id])
            .await?
            .pop()
    } else {
        None
    };
    if let Some(next) = &next
        && (query.next_stop, query.next_version) != (Some(next.id), Some(next.version))
    {
        // Not asked yet, or not about the stop as it is now.
        return Err(ApiError::ConsumptionGap(Box::new(next.clone())));
    }
    if !delete_stop(&mut tx, &access, stop_id).await? {
        return Err(ApiError::NotFound);
    }
    if let Some(next) = next {
        set_mark(&mut tx, &access, next.id, true).await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Brings a deleted stop back (undo; members and the owner). A stop that is
/// not deleted is answered as it is, so a repeat is safe. Refused when stops
/// added or changed since contradict its odometer. A mark that the deletion set
/// on the next stop is taken back, unless that stop was changed since.
#[utoipa::path(
    post,
    path = "/vehicles/{vehicle_id}/fuel-stops/{stop_id}/restore",
    tag = "fuel-stops",
    params(
        ("vehicle_id" = Uuid, Path, description = "The vehicle"),
        ("stop_id" = Uuid, Path, description = "The fuel stop"),
    ),
    responses(
        (status = 200, description = "The stop, not deleted any more", body = FuelStopResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: read-only members restore no stops", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such stop on this vehicle, or purged", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`odometer_out_of_order`: the odometer does not lie between the stops in `neighbours`; the stop stays deleted", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn restore(
    State(state): State<AppState>,
    access: VehicleAccess<Write>,
    ApiPath((_, stop_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<Json<FuelStopResponse>, ApiError> {
    let mut tx = state.pool.begin().await?;
    lock_for_write(&mut tx, &access).await?;
    if let Some(deleted) = db::fuel_stops::deleted(&mut *tx, &access, &[stop_id])
        .await?
        .pop()
    {
        let mut timeline = db::fuel_stops::timeline(&mut *tx, &access).await?;
        // A refusal rolls everything back.
        restore_stop(&mut tx, &access, &timeline, &deleted.stop).await?;
        timeline.push(deleted.stop.clone());
        settle_marks(&mut tx, &access, &mut timeline, &[deleted]).await?;
    }
    let stop = load(&mut tx, &access, stop_id).await?;
    tx.commit().await?;
    Ok(Json(stop))
}

/// What a batch does with its stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BatchAction {
    /// Like `DELETE` of each stop.
    Delete,
    /// Like `restore` of each stop, from the oldest to the newest.
    Restore,
    /// Replaces the station (name and pin) and leaves everything else.
    SetStation,
}

/// A stop as the client saw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StopVersion {
    pub id: Uuid,
    pub version: i32,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BatchFuelStops {
    pub action: BatchAction,
    /// 1 to 200 stops, each once. For `restore` the versions that the deletion answered
    /// (one more than the version it was sent).
    #[schema(min_items = 1, max_items = 200)]
    pub stops: Vec<StopVersion>,
    /// Only with `set_station`, and required there: up to 100 characters.
    #[serde(default)]
    pub station_name: Option<String>,
    /// Only with `set_station`: as for one stop. Left out: the stops have no pin any
    /// more, the old one belonged to another station.
    #[serde(default)]
    pub station_lat: Option<String>,
    #[serde(default)]
    pub station_lon: Option<String>,
    /// Only with `set_station`: as for one stop. Left out: the stops have none any more.
    #[serde(default)]
    pub station_osm_id: Option<String>,
    /// Only with `delete`. Left out: delete whatever it does to the consumption.
    #[serde(default)]
    pub on_gap: Option<OnGap>,
    /// Only with `on_gap` `mark`: the `next_stops` of the answer to `ask`.
    #[serde(default)]
    #[schema(max_items = 200)]
    pub next_stops: Option<Vec<StopVersion>>,
}

/// Why a list of stops is refused: empty, too long, or one stop twice.
pub(super) fn wrong_count(stops: &[StopVersion], max: usize) -> Option<&'static str> {
    let distinct: HashSet<Uuid> = stops.iter().map(|stop| stop.id).collect();
    if stops.is_empty() {
        Some("required")
    } else if stops.len() > max {
        Some("too_many")
    } else if distinct.len() < stops.len() {
        Some("duplicate")
    } else {
        None
    }
}

/// What `set_station` sets.
struct Station {
    name: String,
    pin: Option<(Decimal, Decimal)>,
    osm_id: Option<String>,
}

impl BatchFuelStops {
    /// The station (only with `set_station`), or every rejected field at once.
    fn check(&self) -> Result<Option<Station>, ApiError> {
        let mut errors = Errors::default();
        if let Some(code) = wrong_count(&self.stops, BATCH_MAX) {
            errors.push("stops", code);
        }

        let mut station = None;
        if self.action == BatchAction::SetStation {
            let name =
                parse_name(self.station_name.as_deref()).and_then(|name| name.ok_or("required"));
            let name = errors.take("station_name", name);
            let lat = self.station_lat.as_deref();
            let pin = parse_pin(&mut errors, lat, self.station_lon.as_deref());
            let osm_id = parse_osm_id(self.station_osm_id.as_deref(), true);
            let osm_id = errors.take("station_osm_id", osm_id).flatten();
            station = name.map(|name| Station { name, pin, osm_id });
        } else {
            for (field, sent) in [
                ("station_name", self.station_name.is_some()),
                ("station_lat", self.station_lat.is_some()),
                ("station_lon", self.station_lon.is_some()),
                ("station_osm_id", self.station_osm_id.is_some()),
            ] {
                if sent {
                    errors.push(field, "not_allowed");
                }
            }
        }

        if self.on_gap.is_some() && self.action != BatchAction::Delete {
            errors.push("on_gap", "not_allowed");
        }
        match (&self.next_stops, self.on_gap == Some(OnGap::Mark)) {
            (None, true) => errors.push("next_stops", "required"),
            (Some(_), false) => errors.push("next_stops", "not_allowed"),
            (Some(next), true) if next.len() > BATCH_MAX => errors.push("next_stops", "too_many"),
            _ => {}
        }
        errors.finish(station)
    }
}

/// What became of one stop of a batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BatchOutcome {
    Done,
    /// Nothing was done, because the stop is not as the client saw it.
    Skipped,
    /// The server said no, as it does for this stop alone.
    Refused,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BatchResult {
    pub id: Uuid,
    pub outcome: BatchOutcome,
    /// Only for `done`: the version now (for a deleted stop the one to restore it
    /// with).
    pub version: Option<i32>,
    /// Why not. `skipped`: `changed` or `gone` (deleted or purged; for `restore`: purged, or
    /// deleted again since). `refused`: the code of the request for this stop alone, e.g.
    /// `odometer_out_of_order`.
    pub code: Option<String>,
    /// Only for `changed`: the stop as it is now.
    pub current: Option<FuelStopResponse>,
    /// Only for `odometer_out_of_order`: the stops it does not fit between.
    pub neighbours: Option<OdometerNeighbours>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BatchResponse {
    /// One per stop, in the order of the request.
    pub results: Vec<BatchResult>,
}

/// What became of one stop, before the answer is put together.
#[derive(Debug)]
enum Fate {
    Done,
    Changed,
    Gone,
    Refused(&'static str, Option<OdometerNeighbours>),
}

impl Fate {
    /// A rule that refuses this stop alone leaves the others; any other error ends the batch.
    fn of(result: Result<(), ApiError>) -> Result<Self, ApiError> {
        match result {
            Ok(()) => Ok(Self::Done),
            Err(ApiError::OdometerOutOfOrder(neighbours)) => {
                Ok(Self::Refused("odometer_out_of_order", Some(*neighbours)))
            }
            Err(error) => Err(error),
        }
    }
}

/// Everything the stop has now, with another station.
fn with_station(stop: &FuelStop, station: &Station) -> StopFields {
    StopFields {
        occurred_at: stop.occurred_at,
        local_date: stop.local_date,
        utc_offset_minutes: stop.utc_offset_minutes,
        odometer_km: stop.odometer_km,
        trip_a_km: stop.trip_a_km,
        trip_b_km: stop.trip_b_km,
        is_full: stop.is_full,
        missed_previous: stop.missed_previous,
        volume_l: stop.volume_l,
        price_entry: PriceEntryKind::stored(&stop.price_entry).as_str(),
        pump_total: stop.pump_total,
        pump_price_per_l: stop.pump_price_per_l,
        coupon_per_l: stop.coupon_per_l,
        paid_entry: PaidEntryKind::stored(&stop.paid_entry).as_str(),
        paid_total: stop.paid_total,
        currency: stop.currency.clone(),
        fx_rate: stop.fx_rate,
        fx_source: fx_source(&stop.fx_source).as_str(),
        fx_rate_date: stop.fx_rate_date,
        paid_total_vehicle: stop.paid_total_vehicle,
        fuel_type: stop
            .fuel_type
            .as_deref()
            .map(|fuel| FuelType::parse(fuel).as_str()),
        fuel_type_other: stop.fuel_type_other.clone(),
        station_name: Some(station.name.clone()),
        station_lat: station.pin.map(|(lat, _)| lat),
        station_lon: station.pin.map(|(_, lon)| lon),
        station_osm_id: station.osm_id.clone(),
        tags: stop.tags.clone(),
        note: stop.note.clone(),
    }
}

/// A batch at work: one transaction that holds the vehicle's lock.
struct Batch<'a> {
    tx: Transaction<'a, Postgres>,
    access: &'a VehicleAccess<Write>,
    /// The vehicle's stops as they were when the lock was granted, then as they become.
    timeline: Vec<TimelineStop>,
}

impl Batch<'_> {
    /// The rows of the request that are not deleted.
    async fn present(
        &mut self,
        stops: &[StopVersion],
    ) -> Result<HashMap<Uuid, FuelStop>, ApiError> {
        let ids: Vec<Uuid> = stops.iter().map(|stop| stop.id).collect();
        let rows = db::fuel_stops::by_ids(&mut *self.tx, self.access, &ids).await?;
        Ok(rows.into_iter().map(|row| (row.id, row)).collect())
    }

    /// Deletes the stops that are as the client saw them. The question about the consumption is
    /// about exactly these, all gone together: a stop that is skipped stays where it is
    /// and can itself be the one to mark. A deletion is never refused, so this is known
    /// before the first one and asking writes nothing.
    async fn delete(&mut self, body: &BatchFuelStops) -> Result<Vec<Fate>, ApiError> {
        let rows = self.present(&body.stops).await?;
        let is_current =
            |stop: &StopVersion| rows.get(&stop.id).map(|row| row.version == stop.version);
        let deleted: Vec<Uuid> = body
            .stops
            .iter()
            .filter(|stop| is_current(stop) == Some(true))
            .map(|stop| stop.id)
            .collect();
        let next = if body.on_gap.is_some() {
            next_after_gaps(&mut self.tx, self.access, &self.timeline, &deleted).await?
        } else {
            Vec::new()
        };
        let agreed: HashSet<StopVersion> = body.next_stops.iter().flatten().copied().collect();
        let known = |next: &NextStop| {
            agreed.contains(&StopVersion {
                id: next.id,
                version: next.version,
            })
        };
        if !next.iter().all(known) {
            // Not asked yet, or not about the stops as they are now.
            return Err(ApiError::ConsumptionGaps(next));
        }
        let mut fates = Vec::with_capacity(body.stops.len());
        for stop in &body.stops {
            fates.push(match is_current(stop) {
                None => Fate::Gone,
                Some(false) => Fate::Changed,
                Some(true) => {
                    let mut point = self.tx.begin().await?;
                    if !delete_stop(&mut point, self.access, stop.id).await? {
                        return Err(ApiError::Internal(
                            "a stop vanished while its vehicle was locked".into(),
                        ));
                    }
                    point.commit().await?;
                    Fate::Done
                }
            });
        }
        for next in next {
            set_mark(&mut self.tx, self.access, next.id, true).await?;
        }
        Ok(fates)
    }

    /// Restores from the oldest stop to the newest. One that is there already is `done` as it
    /// is; one that was deleted again since stays deleted, that was another decision.
    async fn restore(&mut self, body: &BatchFuelStops) -> Result<Vec<Fate>, ApiError> {
        let present = self.present(&body.stops).await?;
        let ids: Vec<Uuid> = body.stops.iter().map(|stop| stop.id).collect();
        let mut deleted = db::fuel_stops::deleted(&mut *self.tx, self.access, &ids).await?;
        deleted.retain(|row| {
            body.stops
                .iter()
                .any(|stop| stop.id == row.stop.id && stop.version == row.version)
        });
        deleted.sort_by(|a, b| stop_order(&a.stop, &b.stop));
        let mut tried = HashMap::new();
        let mut restored = Vec::new();
        for row in deleted {
            let mut point = self.tx.begin().await?;
            let result = restore_stop(&mut point, self.access, &self.timeline, &row.stop).await;
            let fate = Fate::of(result)?;
            if matches!(fate, Fate::Done) {
                point.commit().await?;
                self.timeline.push(row.stop.clone());
                restored.push(row.clone());
            } else {
                point.rollback().await?;
            }
            tried.insert(row.stop.id, fate);
        }
        settle_marks(&mut self.tx, self.access, &mut self.timeline, &restored).await?;
        Ok(ids
            .iter()
            .map(|id| match tried.remove(id) {
                Some(fate) => fate,
                None if present.contains_key(id) => Fate::Done,
                None => Fate::Gone,
            })
            .collect())
    }

    /// A stop that has the station already is `done`, also in another version: there is nothing
    /// to overwrite, and a repeat after a lost answer says what is true.
    async fn set_station(
        &mut self,
        body: &BatchFuelStops,
        station: &Station,
    ) -> Result<Vec<Fate>, ApiError> {
        let rows = self.present(&body.stops).await?;
        let mut fates = Vec::with_capacity(body.stops.len());
        for stop in &body.stops {
            let Some(before) = rows.get(&stop.id) else {
                fates.push(Fate::Gone);
                continue;
            };
            let fields = with_station(before, station);
            if before.version != stop.version && !changed_fields(before, &fields).is_empty() {
                fates.push(Fate::Changed);
                continue;
            }
            let mut point = self.tx.begin().await?;
            let result = save(&mut point, self.access, &self.timeline, before, &fields).await;
            let fate = Fate::of(result.map(drop))?;
            if matches!(fate, Fate::Done) {
                point.commit().await?;
            } else {
                point.rollback().await?;
            }
            fates.push(fate);
        }
        Ok(fates)
    }

    /// The answer: versions and changed stops as they are at the end, marks included.
    async fn results(
        &mut self,
        stops: &[StopVersion],
        fates: Vec<Fate>,
    ) -> Result<Vec<BatchResult>, ApiError> {
        let ids: Vec<Uuid> = stops.iter().map(|stop| stop.id).collect();
        let versions: HashMap<Uuid, i32> =
            db::fuel_stops::versions(&mut *self.tx, self.access, &ids)
                .await?
                .into_iter()
                .collect();
        let changed: Vec<StopVersion> = stops
            .iter()
            .zip(&fates)
            .filter(|(_, fate)| matches!(fate, Fate::Changed))
            .map(|(stop, _)| *stop)
            .collect();
        let mut current = HashMap::new();
        if !changed.is_empty() {
            let timeline = db::fuel_stops::timeline(&mut *self.tx, self.access).await?;
            let purchase = db::vehicles::full_at_purchase(&mut *self.tx, self.access).await?;
            let mut consumptions = consumptions(&timeline, purchase);
            for (id, row) in self.present(&changed).await? {
                let consumption = consumptions.remove(&id).unwrap_or(StopConsumption::None);
                current.insert(id, FuelStopResponse::new(row, consumption));
            }
        }
        Ok(ids
            .into_iter()
            .zip(fates)
            .map(|(id, fate)| {
                let (outcome, code, neighbours) = match fate {
                    Fate::Done => (BatchOutcome::Done, None, None),
                    Fate::Changed => (BatchOutcome::Skipped, Some("changed"), None),
                    Fate::Gone => (BatchOutcome::Skipped, Some("gone"), None),
                    Fate::Refused(code, neighbours) => {
                        (BatchOutcome::Refused, Some(code), neighbours)
                    }
                };
                BatchResult {
                    id,
                    outcome,
                    version: (outcome == BatchOutcome::Done)
                        .then(|| versions.get(&id).copied())
                        .flatten(),
                    code: code.map(str::to_owned),
                    current: current.remove(&id),
                    neighbours,
                }
            })
            .collect())
    }
}

/// Deletes, restores or sets the station of up to 200 stops (members and the owner).
///
/// Every stop has its own result: `done`, `skipped` (it is not as the client saw it) or
/// `refused` (a rule says no, as for this stop alone); one that is skipped or refused does
/// not hold up the others. All in one transaction: after an error nothing was done.
/// A repeat is harmless: stops that the first request deleted are `skipped` with `gone`,
/// stops it restored or gave the station are `done`.
///
/// `on_gap` is about the consumption without all of the deleted stops together, as for one
/// stop: `ask` answers `409 consumption_gap` with every stop to mark in `next_stops`
/// and deletes nothing, `mark` deletes and marks them. Restoring takes the marks back
/// where no stop of the same deletion is missing any more, unless a marked stop was changed
/// since.
#[utoipa::path(
    post,
    path = "/vehicles/{vehicle_id}/fuel-stops/batch",
    operation_id = "change_fuel_stops",
    tag = "fuel-stops",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    request_body = BatchFuelStops,
    responses(
        (status = 200, description = "One result per stop, in the order of the request", body = BatchResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: read-only members change no stops", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`consumption_gap`: nothing is deleted; `next_stops` are the stops to mark. With `on_gap` `mark`: they are not all among those sent, or not in that version", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`stops`: `required`, `too_many`, `duplicate`; `station_name`: `required`, `too_long`, `invalid`; `station_lat`, `station_lon`, `station_osm_id`: as at creation; `next_stops`: `required`, `too_many`; `not_allowed`: the field belongs to another action or `on_gap`; `body`: `invalid` (also an unknown action)", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn batch(
    State(state): State<AppState>,
    access: VehicleAccess<Write>,
    ApiJson(body): ApiJson<BatchFuelStops>,
) -> Result<Json<BatchResponse>, ApiError> {
    let station = body.check()?;
    let mut tx = state.pool.begin().await?;
    lock_for_write(&mut tx, &access).await?;
    let timeline = db::fuel_stops::timeline(&mut *tx, &access).await?;
    let mut batch = Batch {
        tx,
        access: &access,
        timeline,
    };
    let fates = match (body.action, &station) {
        (BatchAction::Delete, _) => batch.delete(&body).await?,
        (BatchAction::Restore, _) => batch.restore(&body).await?,
        (BatchAction::SetStation, Some(station)) => batch.set_station(&body, station).await?,
        // Already refused by the check.
        (BatchAction::SetStation, None) => return Err(ApiError::field("station_name", "required")),
    };
    let results = batch.results(&body.stops, fates).await?;
    batch.tx.commit().await?;
    Ok(Json(BatchResponse { results }))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct GapQuestion {
    /// 1 to 5000 stops as the client saw them, each once.
    #[schema(min_items = 1, max_items = 5000)]
    pub stops: Vec<StopVersion>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GapAnswer {
    /// The stops to mark when all of these are deleted, oldest first. Empty: the consumption stays
    /// right without them.
    pub next_stops: Vec<NextStop>,
}

/// Would the consumption look too low without all of these stops together? Changes nothing.
///
/// For a selection that takes several `batch` requests to delete: the question is asked once,
/// before the first one. Stops that are not as the client saw them count as staying, as in
/// `batch`.
#[utoipa::path(
    post,
    path = "/vehicles/{vehicle_id}/fuel-stops/gaps",
    operation_id = "find_gaps_without_fuel_stops",
    tag = "fuel-stops",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    request_body = GapQuestion,
    responses(
        (status = 200, description = "The stops to mark", body = GapAnswer),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: read-only members change no stops", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 413, description = "`payload_too_large`: more than 384 KiB", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`stops`: `required`, `too_many`, `duplicate`; `body`: `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn gaps(
    State(state): State<AppState>,
    access: VehicleAccess<Write>,
    ApiJson(body): ApiJson<GapQuestion>,
) -> Result<Json<GapAnswer>, ApiError> {
    if let Some(code) = wrong_count(&body.stops, GAPS_MAX) {
        return Err(ApiError::field("stops", code));
    }
    let mut tx = state
        .pool
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await?;
    let timeline = db::fuel_stops::timeline(&mut *tx, &access).await?;
    let ids: Vec<Uuid> = body.stops.iter().map(|stop| stop.id).collect();
    let versions: HashMap<Uuid, i32> = db::fuel_stops::by_ids(&mut *tx, &access, &ids)
        .await?
        .into_iter()
        .map(|row| (row.id, row.version))
        .collect();
    let deleted: Vec<Uuid> = body
        .stops
        .iter()
        .filter(|stop| versions.get(&stop.id) == Some(&stop.version))
        .map(|stop| stop.id)
        .collect();
    let next_stops = next_after_gaps(&mut tx, &access, &timeline, &deleted).await?;
    Ok(Json(GapAnswer { next_stops }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_plain_decimals() {
        assert_eq!(number("45"), Ok(Decimal::from(45)));
        assert_eq!(number("-1.50"), Ok(Decimal::new(-150, 2)));
        for bad in [
            "",
            "-",
            ".5",
            "5.",
            "+1",
            "1e3",
            " 5",
            "1,5",
            "1.2.3",
            "--1",
            "1234567890123",
            "0.1234567890123456",
        ] {
            assert_eq!(number(bad), Err("invalid"), "{bad:?}");
        }
    }

    #[test]
    fn numbers_of_a_query() {
        let limit = |typed| whole_number(typed, 1..=PAGE_MAX);
        assert_eq!(limit("1"), Ok(1));
        assert_eq!(limit("200"), Ok(200));
        for typed in ["0", "201", "99999999999999999999999"] {
            assert_eq!(limit(typed), Err("out_of_range"), "{typed}");
        }
        for typed in ["", "-1", "+1", " 1", "1.5", "ten"] {
            assert_eq!(limit(typed), Err("invalid"), "{typed}");
        }
    }

    #[test]
    fn instants_keep_their_offset_and_microseconds() {
        let now = OffsetDateTime::parse("2026-03-08T12:00:00Z", &Rfc3339).unwrap();
        let at = parse_occurred_at("2026-03-08T00:30:00.123456789+02:00", now).unwrap();
        assert_eq!(at.offset().whole_minutes(), 120);
        assert_eq!(date_text(at.date()), "2026-03-08");
        assert_eq!(at.nanosecond(), 123_456_000);
        // One day ahead is the limit, whatever the offset.
        assert!(parse_occurred_at("2026-03-09T12:00:00Z", now).is_ok());
        for (typed, code) in [
            ("2026-03-09T12:00:01Z", "out_of_range"),
            ("2026-03-09T13:00:00-01:00", "out_of_range"),
            ("1885-12-31T23:59:59Z", "out_of_range"),
            ("9999-12-31T23:59:59-12:00", "out_of_range"),
            ("2026-03-08T10:00:00", "invalid"),
            ("2026-03-08", "invalid"),
            ("2026-02-30T10:00:00Z", "invalid"),
            ("2026-03-08T10:00:00+14:01", "invalid"),
            ("2026-03-08T10:00:00-12:01", "invalid"),
        ] {
            assert_eq!(parse_occurred_at(typed, now), Err(code), "{typed}");
        }
    }

    #[test]
    fn texts_are_cleaned_and_limited() {
        assert_eq!(parse_name(Some("  ")), Ok(None));
        assert_eq!(
            parse_name(Some(" Main St ")),
            Ok(Some("Main St".to_owned()))
        );
        assert_eq!(parse_name(Some("a\nb")), Err("invalid"));
        assert_eq!(parse_name(Some(&"x".repeat(101))), Err("too_long"));
        assert_eq!(parse_note(Some("a\r\nb\n")), Ok(Some("a\nb".to_owned())));
        assert_eq!(parse_note(Some("a\u{202e}b")), Err("invalid"));
        assert_eq!(parse_note(Some(&"x".repeat(1001))), Err("too_long"));

        let tags =
            |typed: &[&str]| parse_tags(&typed.iter().map(|t| (*t).to_owned()).collect::<Vec<_>>());
        assert_eq!(
            tags(&[" road  trip ", "", "Road Trip", "winter"]),
            Ok(vec!["road trip".to_owned(), "winter".to_owned()])
        );
        assert_eq!(tags(&["\u{200b}x"]), Err("invalid"));
        assert_eq!(tags(&[&"x".repeat(31)]), Err("too_long"));
        let eleven: Vec<String> = (0..11).map(|n| n.to_string()).collect();
        assert_eq!(parse_tags(&eleven), Err("too_many"));
    }
}
