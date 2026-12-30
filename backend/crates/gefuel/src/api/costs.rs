//! `/vehicles/{vehicle_id}/costs`: what a vehicle cost besides fuel (service, repairs, parts,
//! insurance, tax, tolls ...). The list with the fuel stops is in [`super::history`].
//!
//! - The same rules as for fuel stops (see [`super::fuel_stops`]): who may do what, the client's ID
//!   that makes a create repeatable, the version of an edit, the vehicle's lock before every write,
//!   the exchange rate, audit entries without contents.
//! - The odometer is compared with fuel stops of other days when it is typed. Fuel stops never look
//!   at costs, so a later one can contradict it: then `odometer_fits` is false, and nothing uses
//!   the reading.
//! - A cost can complete a plan ([`super::plans`]): then deleting, restoring and correcting it moves the
//!   plan, too. What a plan for the owner only has to do with a cost is told to the owner alone.
//! - The instance's switch (`costs_enabled`) only stops new costs: those that are there can still
//!   be read, changed, deleted, restored and exported, and count.

use std::collections::{HashMap, HashSet};

use axum::{Json, extract::State, http::StatusCode};
use gefuel_calc::{
    CostPeriod, CostYear, DatedCost, EurRate, Fx, FxSource, OdometerStop, check_odometer_order,
    cost_years,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use time::{Date, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    access::vehicle::{Read, Requirement, VehicleAccess, Write},
    api::{
        extract::{ApiJson, ApiPath},
        fuel_stops::{
            BATCH_MAX, BatchOutcome, Errors, FxSourceKind, Payment, StopVersion, TOTAL_LIMIT,
            as_entered, check_decimals, check_order, ensure_rates, fx_source, hash_of,
            is_client_id, lock_for_write, money, number, parse_fx_rate, parse_name, parse_note,
            parse_occurred_at, parse_odometer, parse_tags, wrong_count,
        },
        plans::{self, CompletesPlan},
        summary::YearResponse,
        vehicles::{date_text, decimal_text, earliest_date, parse_date},
    },
    currency,
    db::{
        self,
        audit::Action,
        costs::{Cost, CostEntry, CostFields, Paid},
        fuel_stops::{Existing, TimelineStop},
        limits::{self, Adding, EntryKind},
    },
    error::{ApiError, ProblemDoc},
    web::AppState,
};

/// What a cost was for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CostCategory {
    Service,
    Repair,
    Tyres,
    Part,
    Inspection,
    Wash,
    Insurance,
    Tax,
    /// Loan or lease.
    Finance,
    Membership,
    Toll,
    Parking,
    Fine,
    Other,
}

/// The parts of a year besides fuel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CostGroup {
    /// `service`, `repair`, `tyres`, `part`, `inspection`, `wash`.
    Upkeep,
    /// `insurance`, `tax`, `finance`, `membership`.
    Fixed,
    /// `toll`, `parking`, `fine`.
    OnTheRoad,
    /// `other`.
    Other,
}

impl CostCategory {
    const ALL: [Self; 14] = [
        Self::Service,
        Self::Repair,
        Self::Tyres,
        Self::Part,
        Self::Inspection,
        Self::Wash,
        Self::Insurance,
        Self::Tax,
        Self::Finance,
        Self::Membership,
        Self::Toll,
        Self::Parking,
        Self::Fine,
        Self::Other,
    ];

    /// As stored (the `CHECK` of `costs.category`) and sent by the API.
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Service => "service",
            Self::Repair => "repair",
            Self::Tyres => "tyres",
            Self::Part => "part",
            Self::Inspection => "inspection",
            Self::Wash => "wash",
            Self::Insurance => "insurance",
            Self::Tax => "tax",
            Self::Finance => "finance",
            Self::Membership => "membership",
            Self::Toll => "toll",
            Self::Parking => "parking",
            Self::Fine => "fine",
            Self::Other => "other",
        }
    }

    /// One that this release does not know (written by a later one) is `other`.
    pub(super) fn stored(value: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|category| category.as_str() == value)
            .unwrap_or(Self::Other)
    }

    fn group(self) -> CostGroup {
        match self {
            Self::Service
            | Self::Repair
            | Self::Tyres
            | Self::Part
            | Self::Inspection
            | Self::Wash => CostGroup::Upkeep,
            Self::Insurance | Self::Tax | Self::Finance | Self::Membership => CostGroup::Fixed,
            Self::Toll | Self::Parking | Self::Fine => CostGroup::OnTheRoad,
            Self::Other => CostGroup::Other,
        }
    }
}

/// The plan a cost completed.
#[derive(Debug, Serialize, ToSchema)]
pub struct CostPlan {
    pub id: Uuid,
    pub category: CostCategory,
    pub title: Option<String>,
}

/// A cost. Decimals are strings: money with its currency's decimals, everything else without
/// trailing zeros.
#[derive(Debug, Serialize, ToSchema)]
pub struct CostResponse {
    pub id: Uuid,
    /// With the offset it was entered in.
    #[serde(with = "time::serde::rfc3339")]
    pub occurred_at: OffsetDateTime,
    /// The date as entered, `YYYY-MM-DD`; years and months use it.
    #[schema(format = Date)]
    pub local_date: String,
    pub category: CostCategory,
    pub title: Option<String>,
    /// Workshop, shop, insurer ...
    pub vendor: Option<String>,
    /// In `currency`. `null`: done, no amount recorded; then the next five are `null` too.
    pub amount: Option<String>,
    /// ISO 4217 code of the cost.
    pub currency: Option<String>,
    /// Units of the vehicle's currency for 1 unit of `currency`, fixed when the cost was saved.
    pub fx_rate: Option<String>,
    pub fx_source: Option<FxSourceKind>,
    /// Publication date of the rate; only for `ecb`.
    #[schema(format = Date)]
    pub fx_rate_date: Option<String>,
    /// The amount in the vehicle's currency; the sums use it.
    pub amount_vehicle: Option<String>,
    pub odometer_km: Option<String>,
    /// `false`: a fuel stop saved since contradicts the odometer. `null` without one.
    pub odometer_fits: Option<bool>,
    /// What the payment covers; the sums count it on `local_date`.
    #[schema(format = Date)]
    pub period_from: Option<String>,
    #[schema(format = Date)]
    pub period_until: Option<String>,
    /// The last day of the warranty.
    #[schema(format = Date)]
    pub warranty_until: Option<String>,
    /// The reading of the odometer up to which the warranty lasts.
    pub warranty_km: Option<String>,
    pub tags: Vec<String>,
    pub note: Option<String>,
    /// The app entered it by itself on the due date of a plan.
    pub automatic: bool,
    /// The plan it completed; `null` without one, when that is deleted, and when it is for the owner only
    /// (`automatic` is then `false`, too).
    pub plan: Option<CostPlan>,
    /// Send it back with an edit.
    pub version: i32,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

impl CostResponse {
    /// `timeline`: the vehicle's fuel stops.
    pub(super) fn new(cost: Cost, timeline: &[TimelineStop]) -> Self {
        let money = |value: Option<Decimal>, code: Option<&str>| Some(money(value?, code?));
        Self {
            id: cost.id,
            occurred_at: as_entered(cost.occurred_at, cost.utc_offset_minutes),
            local_date: date_text(cost.local_date),
            category: CostCategory::stored(&cost.category),
            title: cost.title,
            vendor: cost.vendor,
            amount: money(cost.amount, cost.currency.as_deref()),
            fx_rate: cost.fx_rate.map(decimal_text),
            fx_source: cost
                .fx_source
                .as_deref()
                .map(|stored| fx_source(stored).into()),
            fx_rate_date: cost.fx_rate_date.map(date_text),
            amount_vehicle: money(cost.amount_vehicle, Some(&cost.vehicle_currency)),
            currency: cost.currency,
            odometer_km: cost.odometer_km.map(decimal_text),
            odometer_fits: cost.odometer_km.map(|km| {
                odometer_fits(
                    &on_other_days(timeline, cost.local_date),
                    cost.occurred_at,
                    km,
                )
            }),
            period_from: cost.period_from.map(date_text),
            period_until: cost.period_until.map(date_text),
            warranty_until: cost.warranty_until.map(date_text),
            warranty_km: cost.warranty_km.map(decimal_text),
            tags: cost.tags,
            note: cost.note,
            automatic: cost.automatic,
            plan: cost.plan_id.map(|id| CostPlan {
                id,
                category: CostCategory::stored(cost.plan_category.as_deref().unwrap_or_default()),
                title: cost.plan_title,
            }),
            version: cost.version,
            created_at: cost.created_at,
            updated_at: cost.updated_at,
        }
    }
}

/// The fuel stops a cost's odometer is compared with: those with a reading of other days. *Why: the
/// form asks for a cost's date only, so on its own day nobody knows whether it was before or after
/// a fuel stop.*
fn on_other_days(timeline: &[TimelineStop], day: Date) -> Vec<&TimelineStop> {
    timeline
        .iter()
        .filter(|stop| stop.odometer_km.is_some() && stop.local_date != day)
        .collect()
}

fn odometer_fits(stops: &[&TimelineStop], occurred_at: OffsetDateTime, km: Decimal) -> bool {
    let of = |stop: &TimelineStop| OdometerStop {
        id: Some(stop.id),
        occurred_at: stop.occurred_at,
        odometer_km: stop.odometer_km,
    };
    let stops: Vec<_> = stops.iter().map(|stop| of(stop)).collect();
    // No ID: a cost is none of the stops, whatever its own ID is.
    let cost = OdometerStop {
        id: None,
        occurred_at,
        odometer_km: Some(km),
    };
    check_odometer_order(&stops, &cost).is_ok()
}

/// Tells a field that was left out (`None`) from `null` (`Some(None)`).
#[allow(clippy::option_option)]
fn present<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(deserializer).map(Some)
}

/// A new cost, as typed. Numbers are decimal strings with a point.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[allow(clippy::option_option)]
pub struct CreateCost {
    /// A `UUIDv7` made by the client, so a repeated request creates the cost once. Left out: made
    /// by the server.
    #[serde(default)]
    pub id: Option<Uuid>,
    /// RFC 3339 with the offset of the place, e.g. `2026-03-08T14:30:00+01:00`: the day of the cost
    /// with the time of entry. From 1886 to one day from now.
    #[schema(format = DateTime)]
    pub occurred_at: String,
    pub category: CostCategory,
    /// Up to 100 characters; empty means none (the app then shows the category).
    #[serde(default)]
    pub title: Option<String>,
    /// Workshop, shop, insurer ...: up to 100 characters; empty means none.
    #[serde(default)]
    pub vendor: Option<String>,
    /// 0 or more, below 1 000 000 000, up to the currency's decimals. `null`: done, no amount
    /// recorded (must be said; leaving it out is `required`); then `currency` and `fx_rate`
    /// are not kept.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, required = true)]
    pub amount: Option<Option<String>>,
    /// ISO 4217 code in capitals. Left out: the vehicle's currency.
    #[serde(default)]
    pub currency: Option<String>,
    /// Units of the vehicle's currency for 1 unit of `currency`, up to 8 decimals. Ignored when
    /// both are the same. Left out: the ECB rate of the date (see `/exchange-rates`), if there is
    /// one.
    #[serde(default)]
    pub fx_rate: Option<String>,
    /// Kilometres, 0 or more, below 10 000 000, up to 1 decimal. Between the readings of the
    /// nearest fuel stops of earlier and later days.
    #[serde(default)]
    pub odometer_km: Option<String>,
    /// `YYYY-MM-DD`: the first day the payment covers.
    #[serde(default)]
    #[schema(format = Date)]
    pub period_from: Option<String>,
    /// `YYYY-MM-DD`: the last day the payment covers, not before `period_from`.
    #[serde(default)]
    #[schema(format = Date)]
    pub period_until: Option<String>,
    /// `YYYY-MM-DD`: the last day of the warranty, not before the cost's.
    #[serde(default)]
    #[schema(format = Date)]
    pub warranty_until: Option<String>,
    /// The reading of the odometer up to which the warranty lasts, not a distance: above `odometer_km`.
    #[serde(default)]
    pub warranty_km: Option<String>,
    /// Up to 10, each up to 30 characters; empty ones and repeated ones (ignoring case) are
    /// dropped.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Up to 1000 characters, line breaks allowed; empty means none.
    #[serde(default)]
    pub note: Option<String>,
    /// The cost completes this plan, which moves on in the same step: "done". With `amount` `null` it is
    /// done without a cost. An edit of the cost does not change which plan it completed.
    #[serde(default)]
    pub completes: Option<CompletesPlan>,
}

/// All fields of a cost, and the version they replace. Same rules as at creation; an optional field
/// left out is emptied, except `fx_rate`.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[allow(clippy::option_option)]
pub struct UpdateCost {
    /// The `version` of the cost as read.
    pub version: i32,
    /// Gives up the stored rate, also a typed one, for the ECB rate of the date. Not together with
    /// `fx_rate`. Left out: `false`.
    #[serde(default)]
    pub refresh_fx_rate: bool,
    #[schema(format = DateTime)]
    pub occurred_at: String,
    pub category: CostCategory,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub vendor: Option<String>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>, required = true)]
    pub amount: Option<Option<String>>,
    #[serde(default)]
    pub currency: Option<String>,
    /// Left out while `currency` stays the same: the cost keeps its rate and where it came from, one of
    /// the ECB only while the date stays too.
    #[serde(default)]
    pub fx_rate: Option<String>,
    #[serde(default)]
    pub odometer_km: Option<String>,
    #[serde(default)]
    #[schema(format = Date)]
    pub period_from: Option<String>,
    #[serde(default)]
    #[schema(format = Date)]
    pub period_until: Option<String>,
    #[serde(default)]
    #[schema(format = Date)]
    pub warranty_until: Option<String>,
    #[serde(default)]
    pub warranty_km: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// The fields of a create or an edit as typed, before they are checked.
#[allow(clippy::option_option)]
struct Typed {
    occurred_at: String,
    category: CostCategory,
    title: Option<String>,
    vendor: Option<String>,
    amount: Option<Option<String>>,
    currency: Option<String>,
    fx_rate: Option<String>,
    odometer_km: Option<String>,
    period_from: Option<String>,
    period_until: Option<String>,
    warranty_until: Option<String>,
    warranty_km: Option<String>,
    tags: Vec<String>,
    note: Option<String>,
}

impl From<CreateCost> for Typed {
    fn from(body: CreateCost) -> Self {
        Self {
            occurred_at: body.occurred_at,
            category: body.category,
            title: body.title,
            vendor: body.vendor,
            amount: body.amount,
            currency: body.currency,
            fx_rate: body.fx_rate,
            odometer_km: body.odometer_km,
            period_from: body.period_from,
            period_until: body.period_until,
            warranty_until: body.warranty_until,
            warranty_km: body.warranty_km,
            tags: body.tags,
            note: body.note,
        }
    }
}

impl From<UpdateCost> for Typed {
    fn from(body: UpdateCost) -> Self {
        Self {
            occurred_at: body.occurred_at,
            category: body.category,
            title: body.title,
            vendor: body.vendor,
            amount: body.amount,
            currency: body.currency,
            fx_rate: body.fx_rate,
            odometer_km: body.odometer_km,
            period_from: body.period_from,
            period_until: body.period_until,
            warranty_until: body.warranty_until,
            warranty_km: body.warranty_km,
            tags: body.tags,
            note: body.note,
        }
    }
}

/// An amount as typed and checked; its rate may need stored ones.
#[derive(Debug)]
struct Amount {
    value: Decimal,
    currency: String,
    typed_rate: Option<Decimal>,
}

/// A checked cost without its exchange rate.
#[derive(Debug)]
struct Draft {
    occurred_at: OffsetDateTime,
    category: CostCategory,
    title: Option<String>,
    vendor: Option<String>,
    paid: Option<Amount>,
    odometer_km: Option<Decimal>,
    period_from: Option<Date>,
    period_until: Option<Date>,
    warranty_until: Option<Date>,
    warranty_km: Option<Decimal>,
    tags: Vec<String>,
    note: Option<String>,
}

pub(super) fn parse_amount(typed: &str, decimals: u32) -> Result<Decimal, &'static str> {
    let amount = number(typed)?;
    if amount < Decimal::ZERO {
        return Err("out_of_range");
    }
    if amount >= TOTAL_LIMIT {
        return Err("too_large");
    }
    check_decimals(amount, decimals)
}

pub(super) fn parse_day(typed: &str) -> Result<Date, &'static str> {
    let day = parse_date(typed).ok_or("invalid")?;
    if day < earliest_date() {
        return Err("out_of_range");
    }
    Ok(day)
}

impl Typed {
    /// Checks everything that does not depend on other rows; every rejected field is reported at
    /// once.
    fn check(self, vehicle_currency: &str, now: OffsetDateTime) -> Result<Draft, ApiError> {
        let mut errors = Errors::default();
        let occurred_at = errors.take("occurred_at", parse_occurred_at(&self.occurred_at, now));
        let paid = self.amount(&mut errors, vehicle_currency);
        let title = errors.take("title", parse_name(self.title.as_deref()));
        let vendor = errors.take("vendor", parse_name(self.vendor.as_deref()));
        let mut km = |field: &str, typed: Option<&str>| {
            typed.and_then(|typed| errors.take(field, parse_odometer(typed)))
        };
        let odometer_km = km("odometer_km", self.odometer_km.as_deref());
        let warranty_km = km("warranty_km", self.warranty_km.as_deref());
        let mut day = |field: &str, typed: Option<&str>| {
            typed.and_then(|typed| errors.take(field, parse_day(typed)))
        };
        let period_from = day("period_from", self.period_from.as_deref());
        let period_until = day("period_until", self.period_until.as_deref());
        let warranty_until = day("warranty_until", self.warranty_until.as_deref());
        if let (Some(from), Some(until)) = (period_from, period_until)
            && until < from
        {
            errors.push("period_until", "out_of_range");
        }
        // A distance typed in place of the reading at which it ends.
        if let (Some(now), Some(end)) = (odometer_km, warranty_km)
            && end <= now
        {
            errors.push("warranty_km", "not_above_odometer");
        }
        if let (Some(at), Some(until)) = (occurred_at, warranty_until)
            && until < at.date()
        {
            errors.push("warranty_until", "before_date");
        }
        let tags = errors.take("tags", parse_tags(&self.tags));
        let note = errors.take("note", parse_note(self.note.as_deref()));
        // Nothing here is used when a field was rejected.
        errors.finish(Draft {
            occurred_at: occurred_at.unwrap_or(now),
            category: self.category,
            title: title.flatten(),
            vendor: vendor.flatten(),
            paid,
            odometer_km,
            period_from,
            period_until,
            warranty_until,
            warranty_km,
            tags: tags.unwrap_or_default(),
            note: note.flatten(),
        })
    }

    fn amount(&self, errors: &mut Errors, vehicle_currency: &str) -> Option<Amount> {
        let typed = match &self.amount {
            None => {
                errors.push("amount", "required");
                None
            }
            Some(typed) => typed.as_deref(),
        };
        let currency = self.currency.as_deref().unwrap_or(vehicle_currency);
        let decimals = currency::decimals(currency);
        if decimals.is_none() {
            errors.push("currency", "unknown_currency");
        }
        let foreign = currency != vehicle_currency;
        let typed_rate = self
            .fx_rate
            .as_deref()
            .and_then(|rate| errors.take("fx_rate", parse_fx_rate(rate, foreign)));
        // An unknown currency is reported by itself; the amount may have what any may have.
        let decimals = decimals.unwrap_or(gefuel_calc::pricing::MAX_CURRENCY_DECIMALS);
        let value = errors.take("amount", parse_amount(typed?, decimals))?;
        Some(Amount {
            value,
            currency: currency.to_owned(),
            typed_rate,
        })
    }
}

impl Draft {
    /// What the user typed, in one form, for recognising a repeated create: as for a fuel stop,
    /// without the server's own values and without empty fields. Do not rename or reorder what is
    /// here.
    fn hash(&self, completes: Option<CompletesPlan>) -> [u8; 32] {
        let mut parts: Vec<(&str, String)> = vec![
            (
                "occurred_at",
                self.occurred_at.unix_timestamp_nanos().to_string(),
            ),
            (
                "utc_offset",
                self.occurred_at.offset().whole_minutes().to_string(),
            ),
            ("category", self.category.as_str().to_owned()),
        ];
        let mut add = |name, value: Option<String>| {
            if let Some(value) = value {
                parts.push((name, value));
            }
        };
        add("title", self.title.clone());
        add("vendor", self.vendor.clone());
        if let Some(paid) = &self.paid {
            add("amount", Some(decimal_text(paid.value)));
            add("currency", Some(paid.currency.clone()));
            add("fx_rate", paid.typed_rate.map(decimal_text));
        }
        add("odometer_km", self.odometer_km.map(decimal_text));
        add("period_from", self.period_from.map(date_text));
        add("period_until", self.period_until.map(date_text));
        add("warranty_until", self.warranty_until.map(date_text));
        add("warranty_km", self.warranty_km.map(decimal_text));
        for tag in &self.tags {
            add("tag", Some(tag.clone()));
        }
        add("note", self.note.clone());
        add("completes", completes.map(|plan| plan.plan_id.to_string()));
        hash_of(&parts)
    }

    /// The ECB rates stored for the amount's currency and date.
    async fn rates(
        &self,
        state: &AppState,
        conn: &mut PgConnection,
        vehicle_currency: &str,
    ) -> Result<Vec<EurRate>, ApiError> {
        let Some(paid) = &self.paid else {
            return Ok(Vec::new());
        };
        let currencies = [paid.currency.as_str(), vehicle_currency];
        let date = self.occurred_at.date();
        Ok(state.rates.stored(conn, currencies, date).await?)
    }

    /// Adds the exchange rate: `kept` (an edit that leaves the rate alone), else a new one.
    fn finish(
        self,
        vehicle_currency: &str,
        kept: Option<Fx>,
        rates: &[EurRate],
    ) -> Result<CostFields, ApiError> {
        let local_date = self.occurred_at.date();
        let paid = match self.paid {
            None => None,
            Some(paid) => {
                let payment = Payment {
                    amount: paid.value,
                    currency: &paid.currency,
                    date: local_date,
                    typed_rate: paid.typed_rate,
                };
                let (fx, amount_vehicle) = payment.exchange(vehicle_currency, kept, rates)?;
                Some(Paid {
                    amount: paid.value,
                    currency: paid.currency,
                    fx,
                    amount_vehicle,
                })
            }
        };
        Ok(CostFields {
            occurred_at: self.occurred_at,
            local_date,
            utc_offset_minutes: self.occurred_at.offset().whole_minutes(),
            category: self.category.as_str().to_owned(),
            title: self.title,
            vendor: self.vendor,
            paid,
            odometer_km: self.odometer_km,
            period_from: self.period_from,
            period_until: self.period_until,
            warranty_until: self.warranty_until,
            warranty_km: self.warranty_km,
            tags: self.tags,
            note: self.note,
        })
    }
}

/// The stored rate; `None` without an amount.
fn stored_fx(cost: &Cost) -> Option<Fx> {
    Some(Fx {
        rate: cost.fx_rate?,
        source: fx_source(cost.fx_source.as_deref()?),
        rate_date: cost.fx_rate_date,
    })
}

/// The names of the fields that differ (for the audit log; never values).
fn changed_fields(before: &Cost, after: &CostFields) -> Vec<&'static str> {
    let paid = after.paid.as_ref();
    [
        (
            "occurred_at",
            before.occurred_at != after.occurred_at
                || before.utc_offset_minutes != after.utc_offset_minutes,
        ),
        ("category", before.category != after.category),
        ("title", before.title != after.title),
        ("vendor", before.vendor != after.vendor),
        ("amount", before.amount != paid.map(|paid| paid.amount)),
        (
            "currency",
            before.currency.as_deref() != paid.map(|paid| paid.currency.as_str()),
        ),
        ("fx_rate", stored_fx(before) != paid.map(|paid| paid.fx)),
        ("odometer_km", before.odometer_km != after.odometer_km),
        (
            "period",
            before.period_from != after.period_from || before.period_until != after.period_until,
        ),
        (
            "warranty",
            before.warranty_until != after.warranty_until
                || before.warranty_km != after.warranty_km,
        ),
        ("tags", before.tags != after.tags),
        ("note", before.note != after.note),
    ]
    .into_iter()
    .filter_map(|(name, differs)| differs.then_some(name))
    .collect()
}

/// What a create finds under its ID: a repeat (`Ok`), or the defined answer. Only the user's own
/// cost of this vehicle is told apart.
fn check_repeat(existing: &Existing, hash: &[u8]) -> Result<(), ApiError> {
    if !existing.own {
        return Err(ApiError::Conflict("id_taken"));
    }
    if existing.deleted {
        return Err(ApiError::Conflict("cost_deleted"));
    }
    if existing.create_hash.as_deref() != Some(hash) {
        return Err(ApiError::Conflict("cost_exists"));
    }
    Ok(())
}

/// Refuses an odometer that a fuel stop of another day contradicts.
async fn check_odometer(
    conn: &mut PgConnection,
    access: &VehicleAccess<Write>,
    fields: &CostFields,
) -> Result<(), ApiError> {
    if fields.odometer_km.is_none() {
        return Ok(());
    }
    let mut timeline = db::fuel_stops::timeline(&mut *conn, access).await?;
    timeline.retain(|stop| stop.local_date != fields.local_date);
    // The nil ID is no stop's.
    let (id, at) = (Uuid::nil(), fields.occurred_at);
    check_order(conn, access, &timeline, id, at, fields.odometer_km).await
}

/// The cost as it is now.
async fn load<R: Requirement>(
    conn: &mut PgConnection,
    access: &VehicleAccess<R>,
    cost_id: Uuid,
) -> Result<CostResponse, ApiError> {
    let cost = db::costs::get(&mut *conn, access, cost_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let timeline = db::fuel_stops::timeline(&mut *conn, access).await?;
    Ok(CostResponse::new(cost, &timeline))
}

async fn audit(
    conn: &mut PgConnection,
    access: &VehicleAccess<Write>,
    action: Action,
    cost_id: Uuid,
    fields: Option<&[&str]>,
) -> Result<(), ApiError> {
    let mut detail = json!({ "vehicle_id": access.vehicle_id() });
    if let Some(fields) = fields {
        detail["fields"] = json!(fields);
    }
    let target = Some(("cost", cost_id));
    db::audit::record(conn, Some(access.user_id()), action, target, detail).await?;
    Ok(())
}

/// Logs a cost (members and the owner).
///
/// With a client-made `id` the request can be repeated safely: the same request again answers 200
/// with the cost as it is now and changes nothing. The same ID otherwise answers 409:
/// `cost_exists` (the user's own cost of this vehicle, sent with other values: read it and edit it),
/// `cost_deleted` (the user's own cost of this vehicle, deleted since), `id_taken` (any other cost;
/// nothing about it is told: use a new ID).
#[utoipa::path(
    post,
    path = "/vehicles/{vehicle_id}/costs",
    operation_id = "create_cost",
    tag = "costs",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    request_body = CreateCost,
    responses(
        (status = 200, description = "A repeat: the cost exists already", body = CostResponse),
        (status = 201, description = "Created", body = CostResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: read-only members add no costs; `costs_off`: an admin has switched costs off", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`cost_exists`, `cost_deleted`, `id_taken`: see above; `odometer_out_of_order`: the odometer does not lie between the fuel stops in `neighbours`; `too_many_costs`: the vehicle has 20 000, or all vehicles of its owner 100 000 (deleted ones count for 30 days); `plan_changed`: the plan in `completes` is not as the client saw it, read it again; `nothing_due`: it has ended or nothing is left to do", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`id`: `invalid` (no `UUIDv7`); `occurred_at`: `invalid`, `out_of_range`; `amount`: `required`, `invalid`, `out_of_range` (below 0), `too_many_decimals`, `too_large`; `currency`: `unknown_currency`; `fx_rate`: `invalid`, `not_positive`, `too_many_decimals`, `too_large`, `fx_rate_required` (told once the other fields are right); `odometer_km`, `warranty_km`: `invalid`, `too_many_decimals`, `out_of_range`; `period_from`, `period_until`, `warranty_until`: `invalid`, `out_of_range` (before 1886, or `period_until` before `period_from`); `warranty_km`: `not_above_odometer` (it is the reading at which the warranty ends, not a distance); `warranty_until`: `before_date` (of the cost); `title`, `vendor`, `note`: `too_long`, `invalid`; `tags`: `too_many`, `too_long`, `invalid`; `completes`: `unknown` (no such plan for this user); `body`: `invalid` (also an unknown category)", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    access: VehicleAccess<Write>,
    ApiJson(body): ApiJson<CreateCost>,
) -> Result<(StatusCode, Json<CostResponse>), ApiError> {
    let cost_id = match body.id {
        None => Uuid::now_v7(),
        Some(id) if is_client_id(id) => id,
        Some(_) => return Err(ApiError::field("id", "invalid")),
    };
    let completes = body.completes;
    let input = Typed::from(body);
    if let (Some(Some(_)), None, Some(currency)) = (&input.amount, &input.fx_rate, &input.currency)
    {
        ensure_rates(&state, &access, currency, &input.occurred_at).await?;
    }
    let mut tx = state.pool.begin().await?;
    let vehicle_currency = lock_for_write(&mut tx, &access).await?;
    let draft = input.check(&vehicle_currency, OffsetDateTime::now_utc())?;
    let hash = draft.hash(completes);
    // Before everything that depends on other rows and settings: a repeat must succeed whatever
    // changed since.
    if let Some(existing) = db::costs::existing(&mut *tx, &access, cost_id).await? {
        check_repeat(&existing, &hash)?;
        let cost = load(&mut tx, &access, cost_id).await?;
        return Ok((StatusCode::OK, Json(cost)));
    }
    if !db::instance::costs_enabled(&mut *tx).await? {
        return Err(ApiError::CostsOff);
    }
    let adding = Adding {
        vehicle_id: access.vehicle_id(),
        new_of: None,
        entries: 1,
    };
    if !limits::entries_fit(&mut tx, EntryKind::Cost, &[adding], true).await? {
        return Err(ApiError::Conflict("too_many_costs"));
    }
    let plan = match completes {
        None => None,
        Some(completes) => Some(plans::completable(&mut tx, &access, completes).await?),
    };
    let rates = draft.rates(&state, &mut tx, &vehicle_currency).await?;
    let fields = draft.finish(&vehicle_currency, None, &rates)?;
    check_odometer(&mut tx, &access, &fields).await?;
    if !db::costs::create(&mut *tx, &access, cost_id, &hash, &fields).await? {
        // Taken in the meantime, by a cost of another vehicle: this one is locked.
        return Err(ApiError::Conflict("id_taken"));
    }
    audit(&mut tx, &access, Action::CostCreated, cost_id, None).await?;
    if let Some(plan) = plan {
        let (date, km) = (fields.local_date, fields.odometer_km);
        plans::complete(&mut tx, &access, &plan, cost_id, date, km).await?;
    }
    let cost = load(&mut tx, &access, cost_id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(cost)))
}

#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/costs/{cost_id}",
    operation_id = "show_cost",
    tag = "costs",
    params(
        ("vehicle_id" = Uuid, Path, description = "The vehicle"),
        ("cost_id" = Uuid, Path, description = "The cost"),
    ),
    responses(
        (status = 200, description = "The cost", body = CostResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such cost on this vehicle, or deleted", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn show(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    ApiPath((_, cost_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<Json<CostResponse>, ApiError> {
    let mut connection = state.pool.acquire().await?;
    Ok(Json(load(&mut connection, &access, cost_id).await?))
}

/// Replaces the cost's fields (members and the owner, also costs others logged). The `version` must
/// be the current one, else `409 version_conflict` with the current cost in `current`. The exchange
/// rate stays as it is, unless another one is typed, `refresh_fx_rate` is set or the currency
/// changes. A rate of the ECB belongs to its date: when that changes, the cost gets the rate of the
/// new one (a fuel stop keeps its rate). The odometer is compared with the fuel stops only when it or
/// the time changes.
#[utoipa::path(
    put,
    path = "/vehicles/{vehicle_id}/costs/{cost_id}",
    operation_id = "update_cost",
    tag = "costs",
    params(
        ("vehicle_id" = Uuid, Path, description = "The vehicle"),
        ("cost_id" = Uuid, Path, description = "The cost"),
    ),
    request_body = UpdateCost,
    responses(
        (status = 200, description = "The cost as it is now (new `version` if anything changed)", body = CostResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: read-only members edit no costs", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such cost on this vehicle, or deleted", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`version_conflict`: changed in the meantime (`current` holds the cost as it is now); `odometer_out_of_order`: the odometer does not lie between the fuel stops in `neighbours`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "As at creation; `refresh_fx_rate`: `not_allowed` (together with `fx_rate`)", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn update(
    State(state): State<AppState>,
    access: VehicleAccess<Write>,
    ApiPath((_, cost_id)): ApiPath<(Uuid, Uuid)>,
    ApiJson(body): ApiJson<UpdateCost>,
) -> Result<Json<CostResponse>, ApiError> {
    let (version, refresh) = (body.version, body.refresh_fx_rate);
    let input = Typed::from(body);
    if refresh && input.fx_rate.is_some() {
        return Err(ApiError::field("refresh_fx_rate", "not_allowed"));
    }
    if let (Some(Some(_)), None, Some(currency)) = (&input.amount, &input.fx_rate, &input.currency)
    {
        let stored = db::costs::get(&state.pool, &access, cost_id).await?;
        let moved = |cost: &Cost| {
            cost.fx_source.as_deref() == Some("ecb")
                && input.occurred_at.get(..10) != Some(date_text(cost.local_date).as_str())
        };
        if stored
            .is_some_and(|cost| refresh || cost.currency.as_ref() != Some(currency) || moved(&cost))
        {
            ensure_rates(&state, &access, currency, &input.occurred_at).await?;
        }
    }
    let mut tx = state.pool.begin().await?;
    let vehicle_currency = lock_for_write(&mut tx, &access).await?;
    let before = db::costs::get(&mut *tx, &access, cost_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let draft = input.check(&vehicle_currency, OffsetDateTime::now_utc())?;
    if before.version != version {
        let current = load(&mut tx, &access, cost_id).await?;
        let current = serde_json::to_value(current).map_err(ApiError::internal)?;
        return Err(ApiError::VersionConflict(Box::new(current)));
    }
    let leaves_rate = draft.paid.as_ref().is_some_and(|paid| {
        paid.typed_rate.is_none() && before.currency.as_ref() == Some(&paid.currency)
    });
    // An ECB rate belongs to its date: often an old invoice is entered under today's first.
    let moved = before.local_date != draft.occurred_at.date();
    let kept = stored_fx(&before)
        .filter(|fx| leaves_rate && !refresh && !(moved && fx.source == FxSource::Ecb));
    let rates = draft.rates(&state, &mut tx, &vehicle_currency).await?;
    let fields = draft.finish(&vehicle_currency, kept, &rates)?;
    let changed = changed_fields(&before, &fields);
    // A fuel stop saved since may contradict the stored reading: that must not stop another edit.
    if changed.contains(&"odometer_km") || changed.contains(&"occurred_at") {
        check_odometer(&mut tx, &access, &fields).await?;
    }
    if !changed.is_empty() {
        db::costs::update(&mut *tx, &access, cost_id, &fields).await?;
        let action = Action::CostUpdated;
        audit(&mut tx, &access, action, cost_id, Some(&changed)).await?;
        if changed.contains(&"odometer_km") || before.local_date != fields.local_date {
            plans::follow_cost(&mut tx, &access, cost_id, true).await?;
        }
    }
    let cost = load(&mut tx, &access, cost_id).await?;
    tx.commit().await?;
    Ok(Json(cost))
}

/// Deletes one cost. False when it is not there (any more).
async fn delete_cost(
    conn: &mut PgConnection,
    access: &VehicleAccess<Write>,
    cost_id: Uuid,
) -> Result<bool, ApiError> {
    let done = db::costs::soft_delete(&mut *conn, access, cost_id).await?;
    if done {
        audit(&mut *conn, access, Action::CostDeleted, cost_id, None).await?;
        plans::follow_cost(conn, access, cost_id, false).await?;
    }
    Ok(done)
}

/// Brings one cost back. False when it is not deleted (any more).
async fn restore_cost(
    conn: &mut PgConnection,
    access: &VehicleAccess<Write>,
    cost_id: Uuid,
) -> Result<bool, ApiError> {
    let done = db::costs::restore(&mut *conn, access, cost_id).await?;
    if done {
        audit(&mut *conn, access, Action::CostRestored, cost_id, None).await?;
        plans::follow_cost(conn, access, cost_id, false).await?;
    }
    Ok(done)
}

/// Deletes the cost (members and the owner, also costs others logged). It can be restored until it
/// is purged after 30 days. A plan it completed moves back, unless it was completed again or edited since; a
/// cost the app entered by itself moves nothing (it would enter it again).
#[utoipa::path(
    delete,
    path = "/vehicles/{vehicle_id}/costs/{cost_id}",
    operation_id = "remove_cost",
    tag = "costs",
    params(
        ("vehicle_id" = Uuid, Path, description = "The vehicle"),
        ("cost_id" = Uuid, Path, description = "The cost"),
    ),
    responses(
        (status = 204, description = "Deleted"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: read-only members delete no costs", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such cost on this vehicle, or deleted already", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn remove(
    State(state): State<AppState>,
    access: VehicleAccess<Write>,
    ApiPath((_, cost_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.pool.begin().await?;
    lock_for_write(&mut tx, &access).await?;
    if !delete_cost(&mut tx, &access, cost_id).await? {
        return Err(ApiError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Brings a deleted cost back (undo; members and the owner). A cost that is not deleted is answered
/// as it is, so a repeat is safe. Never refused because of fuel stops saved since: `odometer_fits`
/// tells.
#[utoipa::path(
    post,
    path = "/vehicles/{vehicle_id}/costs/{cost_id}/restore",
    operation_id = "restore_cost",
    tag = "costs",
    params(
        ("vehicle_id" = Uuid, Path, description = "The vehicle"),
        ("cost_id" = Uuid, Path, description = "The cost"),
    ),
    responses(
        (status = 200, description = "The cost, not deleted any more", body = CostResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: read-only members restore no costs", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such cost on this vehicle, or purged", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn restore(
    State(state): State<AppState>,
    access: VehicleAccess<Write>,
    ApiPath((_, cost_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<Json<CostResponse>, ApiError> {
    let mut tx = state.pool.begin().await?;
    lock_for_write(&mut tx, &access).await?;
    restore_cost(&mut tx, &access, cost_id).await?;
    let cost = load(&mut tx, &access, cost_id).await?;
    tx.commit().await?;
    Ok(Json(cost))
}

/// What a batch does with its costs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum CostBatchAction {
    /// Like `DELETE` of each cost.
    Delete,
    /// Like `restore` of each cost.
    Restore,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BatchCosts {
    pub action: CostBatchAction,
    /// 1 to 200 costs, each once. For `restore` the versions that the deletion answered.
    #[schema(min_items = 1, max_items = 200)]
    pub costs: Vec<StopVersion>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CostBatchResult {
    pub id: Uuid,
    /// `done` or `skipped`; no rule refuses a single cost.
    pub outcome: BatchOutcome,
    /// Only for `done`: the version now (for a deleted cost the one to restore it with).
    pub version: Option<i32>,
    /// Only for `skipped`: `changed` or `gone` (deleted or purged; for `restore`: purged, or deleted
    /// again since).
    pub code: Option<String>,
    /// Only for `changed`: the cost as it is now.
    pub current: Option<CostResponse>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CostBatchResponse {
    /// One per cost, in the order of the request.
    pub results: Vec<CostBatchResult>,
}

/// Deletes or restores up to 200 costs (members and the owner).
///
/// The same shape as the batch of fuel stops: every cost has its own result, one that is skipped
/// does not hold up the others, all in one transaction, and a repeat is harmless.
#[utoipa::path(
    post,
    path = "/vehicles/{vehicle_id}/costs/batch",
    operation_id = "change_costs",
    tag = "costs",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    request_body = BatchCosts,
    responses(
        (status = 200, description = "One result per cost, in the order of the request", body = CostBatchResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: read-only members change no costs", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`costs`: `required`, `too_many`, `duplicate`; `body`: `invalid` (also an unknown action)", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn batch(
    State(state): State<AppState>,
    access: VehicleAccess<Write>,
    ApiJson(body): ApiJson<BatchCosts>,
) -> Result<Json<CostBatchResponse>, ApiError> {
    if let Some(code) = wrong_count(&body.costs, BATCH_MAX) {
        return Err(ApiError::field("costs", code));
    }
    let mut tx = state.pool.begin().await?;
    lock_for_write(&mut tx, &access).await?;
    let ids: Vec<Uuid> = body.costs.iter().map(|cost| cost.id).collect();
    let states: HashMap<Uuid, _> = db::costs::states(&mut *tx, &access, &ids)
        .await?
        .into_iter()
        .map(|state| (state.id, state))
        .collect();
    let mut results = Vec::with_capacity(ids.len());
    for asked in &body.costs {
        let found = states.get(&asked.id);
        let as_seen = found.is_some_and(|cost| cost.version == asked.version);
        let deleted = found.is_none_or(|cost| cost.deleted);
        let (code, moved) = match (body.action, deleted, as_seen) {
            (CostBatchAction::Delete, true, _) | (CostBatchAction::Restore, true, false) => {
                (Some("gone"), false)
            }
            (CostBatchAction::Delete, false, false) => (Some("changed"), false),
            (CostBatchAction::Delete, false, true) => {
                (None, delete_cost(&mut tx, &access, asked.id).await?)
            }
            (CostBatchAction::Restore, true, true) => {
                (None, restore_cost(&mut tx, &access, asked.id).await?)
            }
            // There already: a repeat, or someone else was faster.
            (CostBatchAction::Restore, false, _) => (None, false),
        };
        let now = found.map(|cost| cost.version + i32::from(moved));
        results.push(CostBatchResult {
            id: asked.id,
            outcome: if code.is_none() {
                BatchOutcome::Done
            } else {
                BatchOutcome::Skipped
            },
            version: now.filter(|_| code.is_none()),
            code: code.map(str::to_owned),
            current: None,
        });
    }
    let changed: HashSet<Uuid> = results
        .iter()
        .filter(|result| result.code.as_deref() == Some("changed"))
        .map(|result| result.id)
        .collect();
    if !changed.is_empty() {
        let timeline = db::fuel_stops::timeline(&mut *tx, &access).await?;
        let changed: Vec<Uuid> = changed.into_iter().collect();
        for cost in db::costs::by_ids(&mut *tx, &access, &changed).await? {
            if let Some(result) = results.iter_mut().find(|result| result.id == cost.id) {
                result.current = Some(CostResponse::new(cost, &timeline));
            }
        }
    }
    tx.commit().await?;
    Ok(Json(CostBatchResponse { results }))
}

/// Costs of one category in a year.
#[derive(Debug, Serialize, ToSchema)]
pub struct CategoryResponse {
    pub category: CostCategory,
    /// Those without an amount included.
    pub cost_count: usize,
    pub total: String,
}

/// Costs of one group in a year.
#[derive(Debug, Serialize, ToSchema)]
pub struct GroupResponse {
    pub group: CostGroup,
    pub cost_count: usize,
    pub total: String,
    /// Only those with a cost, in the order of the list of categories.
    pub categories: Vec<CategoryResponse>,
}

/// Counts and sums of a month or a year, both by the same rule. Money in the vehicle's currency.
#[derive(Debug, Serialize, ToSchema)]
pub struct CostPeriodResponse {
    /// `fuel_total` and `other_total` together.
    pub total: String,
    /// Paid for fuel.
    pub fuel_total: String,
    /// The costs besides fuel.
    pub other_total: String,
    /// Fuel stops.
    pub stop_count: usize,
    /// Litres of all stops.
    pub volume_l: String,
    /// Costs besides fuel, those without an amount included.
    pub cost_count: usize,
    /// Only groups with a cost: upkeep, fixed, on the road, other.
    pub groups: Vec<GroupResponse>,
}

/// One month of a year.
#[derive(Debug, Serialize, ToSchema)]
pub struct YearMonthResponse {
    /// `YYYY-MM`.
    #[schema(example = "2026-12")]
    pub month: String,
    #[serde(flatten)]
    pub period: CostPeriodResponse,
}

/// Everything paid in one calendar year, by the dates as entered.
#[derive(Debug, Serialize, ToSchema)]
pub struct CostYearResponse {
    #[schema(example = 2026)]
    pub year: i32,
    #[serde(flatten)]
    pub period: CostPeriodResponse,
    /// `total` by the kilometres of the year (`fuel.driven_km`), 2 decimals; `null` without them or below
    /// 1000 km.
    pub cost_per_km: Option<String>,
    /// January to December, also those without anything.
    pub months: Vec<YearMonthResponse>,
    /// The year as `/years` has it; `null` without a fuel stop.
    pub fuel: Option<YearResponse>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CostYearsResponse {
    /// ISO 4217 code of the vehicle.
    pub currency: String,
    /// Every year with a fuel stop or a cost, newest first.
    pub years: Vec<CostYearResponse>,
}

impl CostPeriodResponse {
    fn new(found: &CostPeriod<CostCategory>, currency: &str) -> Self {
        let money = |value| money(value, currency);
        let mut groups: Vec<(CostGroup, usize, Decimal, Vec<CategoryResponse>)> = Vec::new();
        // The categories come in the order of the enum, group by group.
        for (category, sum) in &found.categories {
            let group = category.group();
            if groups.last().is_none_or(|(last, ..)| *last != group) {
                groups.push((group, 0, Decimal::ZERO, Vec::new()));
            }
            if let Some((_, count, total, categories)) = groups.last_mut() {
                *count += sum.count;
                *total += sum.amount;
                categories.push(CategoryResponse {
                    category: *category,
                    cost_count: sum.count,
                    total: money(sum.amount),
                });
            }
        }
        Self {
            total: money(found.total()),
            fuel_total: money(found.fuel),
            other_total: money(found.other),
            stop_count: found.stop_count,
            volume_l: decimal_text(found.volume_l),
            cost_count: found.cost_count,
            groups: groups
                .into_iter()
                .map(|(group, cost_count, total, categories)| GroupResponse {
                    group,
                    cost_count,
                    total: money(total),
                    categories,
                })
                .collect(),
        }
    }
}

impl CostYearResponse {
    fn new(found: &CostYear<CostCategory>, currency: &str) -> Self {
        let period = |period| CostPeriodResponse::new(period, currency);
        Self {
            year: found.year,
            period: period(&found.period),
            cost_per_km: found.cost_per_km.map(|value| value.to_string()),
            months: (1..)
                .zip(&found.months)
                .map(|(month, sums)| YearMonthResponse {
                    month: format!("{:04}-{month:02}", found.year),
                    period: period(sums),
                })
                .collect(),
            fuel: found
                .fuel
                .as_ref()
                .map(|fuel| YearResponse::new(fuel, currency)),
        }
    }
}

/// What the sums need of a stored cost.
pub(super) fn dated(cost: &CostEntry) -> DatedCost<CostCategory> {
    DatedCost {
        local_date: cost.local_date,
        category: CostCategory::stored(&cost.category),
        amount_vehicle: cost.amount_vehicle,
    }
}

/// Everything paid for the vehicle per year, with months and cost per km: the one place that puts
/// these numbers together, for every answer that needs them. `conn`: a transaction with one
/// snapshot, so that its parts belong together.
pub(super) async fn load_years<R: Requirement>(
    conn: &mut PgConnection,
    access: &VehicleAccess<R>,
) -> Result<Vec<CostYear<CostCategory>>, ApiError> {
    let timeline = db::fuel_stops::timeline(&mut *conn, access).await?;
    let purchase = db::vehicles::full_at_purchase(&mut *conn, access).await?;
    let costs = db::costs::entries(&mut *conn, access).await?;
    let costs: Vec<_> = costs.iter().map(dated).collect();
    Ok(cost_years(&timeline, &costs, purchase))
}

/// Everything paid for the vehicle per year: fuel apart from the rest, by group and category, per
/// month and per km. The numbers about fuel are those of `/years`.
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/costs/years",
    operation_id = "list_cost_years",
    tag = "costs",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    responses(
        (status = 200, description = "The years", body = CostYearsResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn years(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
) -> Result<Json<CostYearsResponse>, ApiError> {
    let mut tx = state
        .pool
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await?;
    let currency = db::fuel_stops::vehicle_currency(&mut *tx, &access)
        .await?
        .ok_or(ApiError::NotFound)?;
    let years = load_years(&mut tx, &access).await?;
    tx.commit().await?;
    let years = years
        .iter()
        .map(|year| CostYearResponse::new(year, &currency))
        .collect();
    Ok(Json(CostYearsResponse { currency, years }))
}
