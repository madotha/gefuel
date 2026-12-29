//! `/vehicles/{vehicle_id}/stats/...`: the history behind each number of the overview, one route per
//! statistic (rules: `concept/statistics.md`, "The history behind each number").
//!
//! - Every rule is a function of `gefuel_calc::stats`. Here is only the query, the reading of the
//!   stops and the shape of the answer; nothing is stored.
//! - Periods are local dates, as entered on the stops. Only the client knows the user's date, so it
//!   sends `today`, as for the summary.
//! - About fuel only: the admin's switch for costs changes nothing here.
//! - No text for people: what may be said is a code, the page words it.

use std::collections::{BTreeSet, HashMap};

use axum::{
    Json,
    extract::{Query, State, rejection::QueryRejection},
};
use gefuel_calc::{
    BucketKey, BucketState, BucketSummary, Clock, Comparison, FullAtPurchase, Grain, HalfYear,
    Median, NotMeasured, Period, PeriodRange, PeriodSummary, PricePoint, PriceStop, Span,
    StopEntry, StretchPoint, Totals, consumption_stats, fuel_cost_stats, price_stats, stop_stats,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{Postgres, Transaction};
use time::{Date, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    access::vehicle::{Read, VehicleAccess},
    api::{
        fuel_stops::{Errors, money, money_decimals, whole_number},
        summary::parse_today,
        vehicles::{FuelType, date_text, decimal_text},
    },
    db::{
        self,
        fuel_stops::{PricedStop, TimelineStop},
        vehicles::Vehicle,
    },
    error::{ApiError, ProblemDoc},
    web::AppState,
};

/// A period that is no calendar year.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub enum StatPeriodName {
    /// From the same day three months ago to `today`.
    #[serde(rename = "3m")]
    Last3Months,
    /// From the same day a year ago to `today`: the span of the summary's averages.
    #[serde(rename = "12m")]
    Last12Months,
    /// From the first stop on.
    #[serde(rename = "all")]
    All,
}

/// Neither `period` nor `year`: the last 12 months.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub struct StatQuery {
    /// The user's local date, `YYYY-MM-DD`; not after tomorrow (UTC).
    #[param(required = true, value_type = String, format = Date)]
    pub today: Option<String>,
    /// Not together with `year`.
    #[param(value_type = Option<StatPeriodName>)]
    pub period: Option<String>,
    /// A calendar year (dates as entered).
    #[param(value_type = Option<u32>, minimum = 1886, maximum = 9999)]
    pub year: Option<String>,
}

pub(super) fn parse_query(
    query: Result<Query<StatQuery>, QueryRejection>,
    now: OffsetDateTime,
) -> Result<(Date, Period), ApiError> {
    let Query(query) = query.map_err(|_| ApiError::field("today", "invalid"))?;
    let mut errors = Errors::default();
    let today = errors.take("today", parse_today(query.today.as_deref(), now));
    let year = query
        .year
        .as_deref()
        .and_then(|typed| errors.take("year", whole_number(typed, 1886..=9999)))
        .and_then(|year| i32::try_from(year).ok());
    let named = match query.period.as_deref() {
        None => Ok(None),
        Some("3m") => Ok(Some(Period::Last3Months)),
        Some("12m") => Ok(Some(Period::Last12Months)),
        Some("all") => Ok(Some(Period::All)),
        Some(_) => Err("invalid"),
    };
    let named = errors.take("period", named).flatten();
    if named.is_some() && query.year.is_some() {
        errors.push("period", "not_allowed");
    }
    let period = year.map(Period::Year).or(named);
    let today = errors.finish(today)?;
    Ok((
        // A date that was refused has been reported above.
        today.ok_or_else(|| ApiError::field("today", "invalid"))?,
        period.unwrap_or(Period::Last12Months),
    ))
}

/// Local dates, both included.
#[derive(Debug, Serialize, ToSchema)]
pub struct StatSpan {
    #[schema(format = Date)]
    pub from: String,
    #[schema(format = Date)]
    pub to: String,
}

impl From<Span> for StatSpan {
    fn from(span: Span) -> Self {
        Self {
            from: date_text(span.from),
            to: date_text(span.to),
        }
    }
}

/// How the period is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum StatGrain {
    /// Each stop, each stretch by itself; no buckets.
    Entries,
    Months,
    /// Only for `stats/distance`.
    Quarters,
    Years,
}

/// The period of an answer.
#[derive(Debug, Serialize, ToSchema)]
pub struct StatPeriod {
    /// As asked for; `null`: a calendar year, then `year` is set.
    pub name: Option<StatPeriodName>,
    #[schema(example = 2026)]
    pub year: Option<i32>,
    /// As sent.
    #[schema(format = Date)]
    pub today: String,
    /// `null`: "all" without a stop.
    pub span: Option<StatSpan>,
    /// The span to compare with; `null`: none ("all", and every period of the prices).
    pub compared: Option<StatSpan>,
    /// The calendar year that holds `today`: its numbers are "so far", and `compared` ends on the same
    /// day of the year before. Never for an archived vehicle: its last year is over.
    pub running: bool,
    pub grain: StatGrain,
    /// The dates of the vehicle's first and last stop; `null` without a stop.
    pub stops: Option<StatSpan>,
    /// Every year with a stop, newest first: what `year` can be asked for.
    #[schema(example = json!([2026, 2025]))]
    pub years: Vec<i32>,
}

impl StatPeriod {
    pub(super) fn new(range: &PeriodRange, dates: impl Iterator<Item = Date>) -> Self {
        let years: BTreeSet<i32> = dates.map(Date::year).collect();
        let (name, year) = match range.period {
            Period::Last3Months => (Some(StatPeriodName::Last3Months), None),
            Period::Last12Months => (Some(StatPeriodName::Last12Months), None),
            Period::All => (Some(StatPeriodName::All), None),
            Period::Year(year) => (None, Some(year)),
        };
        Self {
            name,
            year,
            today: date_text(range.clock.today),
            span: range.span.map(StatSpan::from),
            compared: range.compare.map(StatSpan::from),
            running: range.running,
            grain: match range.grain {
                Grain::Entries => StatGrain::Entries,
                Grain::Months => StatGrain::Months,
                Grain::Quarters => StatGrain::Quarters,
                Grain::Years => StatGrain::Years,
            },
            stops: range.stops.map(StatSpan::from),
            years: years.into_iter().rev().collect(),
        }
    }
}

/// The numbers of some dates, by the rules of `/summary` and `/years`. A stop counts on its date, a
/// measured stretch between two full tanks where it ends.
#[derive(Debug, Serialize, ToSchema)]
pub struct StatTotals {
    pub stop_count: usize,
    pub volume_l: String,
    /// In the vehicle's currency.
    pub paid_total: String,
    /// The mean price paid per litre, in the vehicle's currency, 3 decimals: `paid_total` by the litres
    /// it was paid for. `null`: nothing was paid.
    pub paid_price_per_l: Option<String>,
    /// Stops that nothing was paid for (free fuel, a voucher): not in `paid_price_per_l`.
    pub unpaid_stop_count: usize,
    /// Measured stretches: with `distance_km` the base of the two values per 100 km.
    pub segment_count: usize,
    /// Of the measured stretches.
    pub distance_km: String,
    /// 2 decimals; `null` without a measured stretch: a gap in a line, not zero.
    pub l_per_100km: Option<String>,
    /// In the vehicle's currency, 2 decimals; `null` without a measured stretch.
    pub cost_per_100km: Option<String>,
}

impl StatTotals {
    fn new(summary: &PeriodSummary, currency: &str) -> Self {
        Self {
            stop_count: summary.stop_count,
            volume_l: decimal_text(summary.volume_l),
            paid_total: money(summary.cost_vehicle, currency),
            paid_price_per_l: summary.paid_price_per_l().map(|value| value.to_string()),
            unpaid_stop_count: summary.unpaid_stop_count,
            segment_count: summary.segment_count,
            distance_km: decimal_text(summary.distance_km),
            l_per_100km: summary.l_per_100km.map(|value| value.to_string()),
            cost_per_100km: summary.cost_per_100km.map(|value| value.to_string()),
        }
    }
}

/// Where a bucket lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum StatBucketState {
    /// Before the vehicle's first stop: nothing was logged, which is not "nothing paid".
    BeforeFirst,
    /// It begins after the day the vehicle was archived, or after the last stop when that is later.
    AfterArchive,
    /// It begins after `today` and has no stop.
    Ahead,
    /// It holds `today` and does not end with it: "so far"; also one after `today` that has a stop already.
    Running,
    Over,
}

impl From<BucketState> for StatBucketState {
    fn from(found: BucketState) -> Self {
        match found {
            BucketState::BeforeFirst => Self::BeforeFirst,
            BucketState::AfterArchive => Self::AfterArchive,
            BucketState::Ahead => Self::Ahead,
            BucketState::Running => Self::Running,
            BucketState::Over => Self::Over,
        }
    }
}

/// `2026-12`, `2026-Q4` or `2026`.
pub(super) fn bucket_key(key: BucketKey) -> String {
    match key {
        BucketKey::Month { year, month } => format!("{year:04}-{:02}", u8::from(month)),
        BucketKey::Quarter { year, quarter } => format!("{year:04}-Q{quarter}"),
        BucketKey::Year(year) => format!("{year:04}"),
    }
}

/// A month or a year of the period.
#[derive(Debug, Serialize, ToSchema)]
pub struct StatBucket {
    /// `YYYY-MM` or `YYYY`, as `period.grain` says.
    #[schema(example = "2026-12")]
    pub key: String,
    /// The dates of it that lie in the period: the first and the last month of the last 12 months are cut.
    #[schema(format = Date)]
    pub from: String,
    #[schema(format = Date)]
    pub to: String,
    pub state: StatBucketState,
    #[serde(flatten)]
    pub totals: StatTotals,
}

impl StatBucket {
    fn new(found: &BucketSummary, currency: &str) -> Self {
        let bucket = &found.bucket;
        Self {
            key: bucket_key(bucket.key),
            from: date_text(bucket.from),
            to: date_text(bucket.to),
            state: bucket.state.into(),
            totals: StatTotals::new(&found.summary, currency),
        }
    }
}

/// What may be said about two means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum StatVerdict {
    /// Fewer than 3 stretches or 1000 km on a side: both numbers, nothing said.
    TooLittle,
    /// They differ by less than 3 %: both numbers, nothing said.
    Same,
    /// Less than in the span before.
    Less,
    /// More.
    More,
}

impl From<Comparison> for StatVerdict {
    fn from(found: Comparison) -> Self {
        match found {
            Comparison::TooLittle => Self::TooLittle,
            Comparison::Same => Self::Same,
            Comparison::Less => Self::Less,
            Comparison::More => Self::More,
        }
    }
}

/// The parts that three of the four answers begin with.
struct Shared {
    period: StatPeriod,
    totals: Option<StatTotals>,
    compared: Option<StatTotals>,
    buckets: Vec<StatBucket>,
}

impl Shared {
    fn new(totals: &Totals, loaded: &Loaded) -> Self {
        let range = &totals.range;
        // A span from before the first stop has its dates and no number.
        let numbers = |span: Option<Span>, summary: &PeriodSummary| {
            span.filter(|span| range.is_logged(*span))
                .map(|_| StatTotals::new(summary, &loaded.currency))
        };
        Self {
            period: StatPeriod::new(range, loaded.timeline.iter().map(|stop| stop.local_date)),
            totals: numbers(range.span, &totals.summary),
            compared: totals
                .compared
                .as_ref()
                .and_then(|summary| numbers(range.compare, summary)),
            buckets: totals
                .buckets
                .iter()
                .map(|bucket| StatBucket::new(bucket, &loaded.currency))
                .collect(),
        }
    }

    /// Without a number to compare with there is nothing to say.
    fn verdict(&self, found: Option<Comparison>) -> Option<StatVerdict> {
        self.compared.as_ref().and(found).map(StatVerdict::from)
    }
}

/// A snapshot for all queries of an answer, and the vehicle in it.
pub(super) async fn begin(
    state: &AppState,
    access: &VehicleAccess<Read>,
) -> Result<(Transaction<'static, Postgres>, Vehicle), ApiError> {
    let mut tx = state
        .pool
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await?;
    let vehicle = db::vehicles::get(&mut *tx, access)
        .await?
        .ok_or(ApiError::NotFound)?;
    Ok((tx, vehicle))
}

pub(super) fn clock(today: Date, vehicle: &Vehicle) -> Clock {
    Clock {
        today,
        archived_on: vehicle.archived_on,
    }
}

/// What the statistics about stops and stretches are calculated from.
struct Loaded {
    currency: String,
    clock: Clock,
    timeline: Vec<TimelineStop>,
    purchase: Option<FullAtPurchase>,
}

async fn load(
    state: &AppState,
    access: &VehicleAccess<Read>,
    today: Date,
) -> Result<Loaded, ApiError> {
    let (mut tx, vehicle) = begin(state, access).await?;
    let timeline = db::fuel_stops::timeline(&mut *tx, access).await?;
    let purchase = db::vehicles::full_at_purchase(&mut *tx, access).await?;
    tx.commit().await?;
    Ok(Loaded {
        clock: clock(today, &vehicle),
        currency: vehicle.currency,
        timeline,
        purchase,
    })
}

/// A measured stretch between two full tanks.
#[derive(Debug, Serialize, ToSchema)]
pub struct StatStretch {
    /// The stop that ends it.
    pub stop_id: Uuid,
    /// The full tank it starts with; `null`: the purchase with a full tank.
    pub start_stop_id: Option<Uuid>,
    /// The date of the stop that ends it.
    #[schema(format = Date)]
    pub local_date: String,
    pub distance_km: String,
    pub volume_l: String,
    /// 2 decimals.
    pub l_per_100km: String,
    /// The line: this stretch and the two measured ones before it together, also those from before the
    /// period. `null` for the vehicle's first two.
    pub line_l_per_100km: Option<String>,
}

impl From<&StretchPoint<Uuid>> for StatStretch {
    fn from(point: &StretchPoint<Uuid>) -> Self {
        Self {
            stop_id: point.end_id,
            start_stop_id: point.start_id,
            local_date: date_text(point.end_local_date),
            distance_km: decimal_text(point.distance_km),
            volume_l: decimal_text(point.volume_l),
            l_per_100km: point.l_per_100km.to_string(),
            line_l_per_100km: point.line_l_per_100km.map(|value| value.to_string()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum StatNotMeasured {
    /// A stop in it says that a stop before it is missing: not all its litres are known.
    MissedStop,
    /// Nothing was driven by the two readings.
    NoDistance,
}

/// A stretch that ends in the period and does not count for the consumption.
#[derive(Debug, Serialize, ToSchema)]
pub struct StatVoidStretch {
    /// The stop that ends it.
    pub stop_id: Uuid,
    #[schema(format = Date)]
    pub local_date: String,
    pub distance_km: String,
    pub reason: StatNotMeasured,
}

/// The stretches of the period that end in one half of the year.
#[derive(Debug, Serialize, ToSchema)]
pub struct StatHalfYear {
    pub segment_count: usize,
    pub distance_km: String,
    /// 2 decimals; `null` below 3 stretches.
    pub l_per_100km: Option<String>,
}

impl From<&HalfYear> for StatHalfYear {
    fn from(half: &HalfYear) -> Self {
        Self {
            segment_count: half.segment_count,
            distance_km: decimal_text(half.distance_km),
            l_per_100km: half.l_per_100km.map(|value| value.to_string()),
        }
    }
}

/// What the vehicle uses. Decimals are strings.
#[derive(Debug, Serialize, ToSchema)]
pub struct ConsumptionStatResponse {
    /// ISO 4217 code of the vehicle.
    pub currency: String,
    pub period: StatPeriod,
    /// `l_per_100km` is the number of the page. `null`: the period ends before the first stop, or there
    /// is none.
    pub totals: Option<StatTotals>,
    /// The same over `period.compared`; `null` also when that ends before the first stop.
    pub compared: Option<StatTotals>,
    /// The consumption against `compared`; `null` without it.
    pub verdict: Option<StatVerdict>,
    /// Oldest first; empty when the period is shown by entries.
    pub buckets: Vec<StatBucket>,
    /// Every measured stretch that ends in the period, oldest first, whatever the grain.
    pub stretches: Vec<StatStretch>,
    /// By the exact value, of equal ones the newest; `null` below 2 stretches.
    pub lowest: Option<StatStretch>,
    pub highest: Option<StatStretch>,
    /// Ending from April to September.
    pub summer: StatHalfYear,
    /// Ending from October to March.
    pub winter: StatHalfYear,
    /// The stretches of the period that do not count, oldest first.
    pub not_measured: Vec<StatVoidStretch>,
    /// Stops of the period up to and including the first full tank with a reading: nothing to measure from.
    pub stops_before_first: usize,
    /// Stops of the period after the last full tank with a reading: the next one closes their stretch.
    pub stops_open: usize,
}

/// The consumption of a period: the stretches, a line through them, and what does not count.
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/stats/consumption",
    operation_id = "consumption_stats",
    tag = "stats",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle"), StatQuery),
    responses(
        (status = 200, description = "The statistic", body = ConsumptionStatResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`today`: `required`, `invalid` (also for an unknown or repeated parameter), `out_of_range`; `period`: `invalid`, `not_allowed` (together with `year`); `year`: `invalid`, `out_of_range`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn consumption(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    query: Result<Query<StatQuery>, QueryRejection>,
) -> Result<Json<ConsumptionStatResponse>, ApiError> {
    let (today, period) = parse_query(query, OffsetDateTime::now_utc())?;
    let loaded = load(&state, &access, today).await?;
    let found = consumption_stats(&loaded.timeline, loaded.purchase, period, loaded.clock);
    let shared = Shared::new(&found.totals, &loaded);
    let point = |at: Option<usize>| found.points.get(at?).map(StatStretch::from);
    Ok(Json(ConsumptionStatResponse {
        verdict: shared.verdict(found.comparison),
        period: shared.period,
        totals: shared.totals,
        compared: shared.compared,
        buckets: shared.buckets,
        stretches: found.points.iter().map(StatStretch::from).collect(),
        lowest: point(found.lowest),
        highest: point(found.highest),
        summer: (&found.summer).into(),
        winter: (&found.winter).into(),
        not_measured: found
            .void
            .iter()
            .map(|stretch| StatVoidStretch {
                stop_id: stretch.end_id,
                local_date: date_text(stretch.end_local_date),
                distance_km: decimal_text(stretch.distance_km),
                reason: match stretch.why {
                    NotMeasured::MissedStop => StatNotMeasured::MissedStop,
                    NotMeasured::NoDistance => StatNotMeasured::NoDistance,
                },
            })
            .collect(),
        stops_before_first: found.before_first,
        stops_open: found.open,
        currency: loaded.currency,
    }))
}

/// A stop of a period that is shown by entries.
#[derive(Debug, Serialize, ToSchema)]
pub struct StatStop {
    pub stop_id: Uuid,
    #[schema(format = Date)]
    pub local_date: String,
    pub volume_l: String,
    /// Amount paid, in the vehicle's currency.
    pub paid_total: String,
}

fn stat_stops(entries: &[StopEntry<Uuid>], currency: &str) -> Vec<StatStop> {
    entries
        .iter()
        .map(|entry| StatStop {
            stop_id: entry.id,
            local_date: date_text(entry.local_date),
            volume_l: decimal_text(entry.volume_l),
            paid_total: money(entry.paid_vehicle, currency),
        })
        .collect()
}

/// What fuel cost. Decimals are strings.
#[derive(Debug, Serialize, ToSchema)]
pub struct FuelCostStatResponse {
    /// ISO 4217 code of the vehicle; every amount is in it.
    pub currency: String,
    pub period: StatPeriod,
    /// `paid_total` is the number of the page. `null`: the period ends before the first stop, or there is
    /// none.
    pub totals: Option<StatTotals>,
    /// The same over `period.compared`; `null` also when that ends before the first stop.
    pub compared: Option<StatTotals>,
    /// `cost_per_100km` against `compared`; `null` without it. There is none about `paid_total`.
    pub cost_per_100km_verdict: Option<StatVerdict>,
    /// The calendar months `per_month` is taken over: from the first stop on, months without a stop
    /// and the running one included; for an archived vehicle up to the archive.
    pub month_count: u32,
    /// `paid_total` by `month_count`; `null` below 3 months.
    pub per_month: Option<String>,
    /// Oldest first; empty when the period is shown by entries.
    pub buckets: Vec<StatBucket>,
    /// The stops, oldest first, when the period is shown by entries; empty otherwise.
    pub entries: Vec<StatStop>,
}

/// What was paid for fuel in a period, the mean per month and per litre, and the fuel per 100 km.
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/stats/fuel-costs",
    operation_id = "fuel_cost_stats",
    tag = "stats",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle"), StatQuery),
    responses(
        (status = 200, description = "The statistic", body = FuelCostStatResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "As for `stats/consumption`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn fuel_costs(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    query: Result<Query<StatQuery>, QueryRejection>,
) -> Result<Json<FuelCostStatResponse>, ApiError> {
    let (today, period) = parse_query(query, OffsetDateTime::now_utc())?;
    let loaded = load(&state, &access, today).await?;
    let found = fuel_cost_stats(
        &loaded.timeline,
        loaded.purchase,
        period,
        loaded.clock,
        money_decimals(&loaded.currency),
    );
    let shared = Shared::new(&found.totals, &loaded);
    Ok(Json(FuelCostStatResponse {
        cost_per_100km_verdict: shared.verdict(found.per_100km),
        period: shared.period,
        totals: shared.totals,
        compared: shared.compared,
        month_count: found.months,
        per_month: found.per_month.map(|value| money(value, &loaded.currency)),
        buckets: shared.buckets,
        entries: stat_stops(&found.entries, &loaded.currency),
        currency: loaded.currency,
    }))
}

/// The middle of some values.
#[derive(Debug, Serialize, ToSchema)]
pub struct StatMedian {
    /// The middle value, or the half between the two in the middle (not rounded). `null` without a value
    /// and below 3 stops in the period.
    pub value: Option<String>,
    /// How many values there are.
    pub count: usize,
}

impl From<&Median> for StatMedian {
    fn from(median: &Median) -> Self {
        Self {
            value: median.value.map(decimal_text),
            count: median.count,
        }
    }
}

/// How often the vehicle is fuelled. Decimals are strings.
#[derive(Debug, Serialize, ToSchema)]
pub struct StopStatResponse {
    /// ISO 4217 code of the vehicle.
    pub currency: String,
    pub period: StatPeriod,
    /// `stop_count` is the number of the page. `null`: the period ends before the first stop, or there is
    /// none.
    pub totals: Option<StatTotals>,
    /// The same over `period.compared`; `null` also when that ends before the first stop. Two counts
    /// have no verdict.
    pub compared: Option<StatTotals>,
    /// From one stop to the next, by their dates.
    pub days_between: StatMedian,
    /// Partial fills too.
    pub litres_per_stop: StatMedian,
    /// From one stop to the next where both have a reading: how the person fills up, not how far a tank
    /// reaches.
    pub km_per_tank: StatMedian,
    /// Stops of the period marked "a stop before this one is missing": the way to them is in neither
    /// `days_between` nor `km_per_tank`.
    pub stops_after_missing: usize,
    /// Oldest first; empty when the period is shown by entries.
    pub buckets: Vec<StatBucket>,
    /// The stops, oldest first, when the period is shown by entries; empty otherwise.
    pub entries: Vec<StatStop>,
}

/// How often the vehicle was fuelled in a period, and the usual days, litres and kilometres between.
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/stats/stops",
    operation_id = "stop_stats",
    tag = "stats",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle"), StatQuery),
    responses(
        (status = 200, description = "The statistic", body = StopStatResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "As for `stats/consumption`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn stops(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    query: Result<Query<StatQuery>, QueryRejection>,
) -> Result<Json<StopStatResponse>, ApiError> {
    let (today, period) = parse_query(query, OffsetDateTime::now_utc())?;
    let loaded = load(&state, &access, today).await?;
    let found = stop_stats(&loaded.timeline, loaded.purchase, period, loaded.clock);
    let shared = Shared::new(&found.totals, &loaded);
    Ok(Json(StopStatResponse {
        period: shared.period,
        totals: shared.totals,
        compared: shared.compared,
        days_between: (&found.days_between).into(),
        litres_per_stop: (&found.litres_per_stop).into(),
        km_per_tank: (&found.km_per_tank).into(),
        stops_after_missing: found.after_missing,
        buckets: shared.buckets,
        entries: stat_stops(&found.entries, &loaded.currency),
        currency: loaded.currency,
    }))
}

/// A stop in the two lines of the prices.
#[derive(Debug, Serialize, ToSchema)]
pub struct StatPrice {
    pub stop_id: Uuid,
    #[schema(format = Date)]
    pub local_date: String,
    /// 3 decimals.
    pub pump_price_per_l: String,
    /// What the stop shows as its price paid, 3 decimals. `null`: nothing was paid (a voucher), a gap in this
    /// line.
    pub paid_price_per_l: Option<String>,
}

impl From<&PricePoint<Uuid>> for StatPrice {
    fn from(point: &PricePoint<Uuid>) -> Self {
        Self {
            stop_id: point.id,
            local_date: date_text(point.local_date),
            pump_price_per_l: point.pump_price_per_l.to_string(),
            paid_price_per_l: point.paid_price_per_l.map(|value| value.to_string()),
        }
    }
}

/// The lowest or the highest price of a line, and where it was.
#[derive(Debug, Serialize, ToSchema)]
pub struct StatPriceMark {
    pub stop_id: Uuid,
    #[schema(format = Date)]
    pub local_date: String,
    /// 3 decimals.
    pub price_per_l: String,
    pub station_name: Option<String>,
}

/// Of equal prices the newest; both `null` below 2 prices of the line.
#[derive(Debug, Serialize, ToSchema)]
pub struct StatPriceMarks {
    pub lowest: Option<StatPriceMark>,
    pub highest: Option<StatPriceMark>,
}

/// Stops of the period that are not in the lines, each counted once, by the first reason that fits.
#[derive(Debug, Serialize, ToSchema)]
pub struct StatPricesLeftOut {
    pub free: usize,
    pub other_currency: usize,
    pub other_fuel: usize,
}

/// The price per litre, stop by stop in every period. Decimals are strings.
#[derive(Debug, Serialize, ToSchema)]
pub struct PriceStatResponse {
    /// The currency of the lines: that of the period's last stop that was not free, not always the
    /// vehicle's. `null`: there is none.
    pub currency: Option<String>,
    /// The fuel of the lines, that of the same stop: the vehicle's when the stop names none. `null`: as for
    /// `currency`.
    pub fuel_type: Option<FuelType>,
    /// Only with `fuel_type` `other`.
    pub fuel_type_other: Option<String>,
    /// `grain` is always `entries`, and there is no `compared`.
    pub period: StatPeriod,
    /// The number of the page: the newest of `prices`.
    pub last: Option<StatPrice>,
    /// Oldest first.
    pub prices: Vec<StatPrice>,
    pub pump: StatPriceMarks,
    pub paid: StatPriceMarks,
    pub left_out: StatPricesLeftOut,
    /// How many of `prices` have no price paid.
    pub unpaid_stop_count: usize,
}

/// The fuel of a stop and its name as typed (`E85`). A stop says its fuel only when it is not the vehicle's.
fn fuel_of<'a>(stop: &'a PricedStop, vehicle: &'a Vehicle) -> (&'a str, Option<&'a str>) {
    match &stop.fuel_type {
        Some(fuel) => (fuel, stop.fuel_type_other.as_deref()),
        None => (&vehicle.fuel_type, vehicle.fuel_type_other.as_deref()),
    }
}

/// A fuel to compare: a name typed as `E85` and as `e85` is one.
pub(super) type FuelKey<'a> = (&'a str, Option<String>);

pub(super) fn price_stop<'a>(
    stop: &'a PricedStop,
    vehicle: &'a Vehicle,
) -> PriceStop<Uuid, &'a str, FuelKey<'a>> {
    let (fuel, name) = fuel_of(stop, vehicle);
    PriceStop {
        id: stop.id,
        occurred_at: stop.occurred_at,
        local_date: stop.local_date,
        odometer_km: stop.odometer_km,
        currency: &stop.currency,
        fuel: (fuel, name.map(str::to_lowercase)),
        pump_price_per_l: stop.pump_price_per_l,
        paid_total: stop.paid_total,
        volume_l: stop.volume_l,
    }
}

/// The price at the pump and the price paid per litre in a period.
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/stats/price",
    operation_id = "price_stats",
    tag = "stats",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle"), StatQuery),
    responses(
        (status = 200, description = "The statistic", body = PriceStatResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "As for `stats/consumption`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn price(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    query: Result<Query<StatQuery>, QueryRejection>,
) -> Result<Json<PriceStatResponse>, ApiError> {
    let (today, period) = parse_query(query, OffsetDateTime::now_utc())?;
    let (mut tx, vehicle) = begin(&state, &access).await?;
    let stops = db::fuel_stops::priced(&mut *tx, &access).await?;
    tx.commit().await?;

    let prices: Vec<_> = stops
        .iter()
        .map(|stop| price_stop(stop, &vehicle))
        .collect();
    let found = price_stats(&prices, period, clock(today, &vehicle));
    let by_id: HashMap<Uuid, &PricedStop> = stops.iter().map(|stop| (stop.id, stop)).collect();
    let mark = |at: Option<usize>, price: fn(&PricePoint<Uuid>) -> Option<Decimal>| {
        let point = found.points.get(at?)?;
        Some(StatPriceMark {
            stop_id: point.id,
            local_date: date_text(point.local_date),
            price_per_l: price(point)?.to_string(),
            station_name: by_id.get(&point.id)?.station_name.clone(),
        })
    };
    let pump = |at| mark(at, |point| Some(point.pump_price_per_l));
    let paid = |at| mark(at, |point| point.paid_price_per_l);
    // The stop that decides the currency and the fuel is always the last one of the lines.
    let last = found.points.last();
    let fuel = last
        .and_then(|point| by_id.get(&point.id))
        .map(|stop| fuel_of(stop, &vehicle));
    Ok(Json(PriceStatResponse {
        currency: found.currency.map(str::to_owned),
        fuel_type: fuel.map(|(fuel, _)| FuelType::parse(fuel)),
        fuel_type_other: fuel.and_then(|(_, name)| name.map(str::to_owned)),
        period: StatPeriod {
            grain: StatGrain::Entries,
            compared: None,
            ..StatPeriod::new(&found.range, stops.iter().map(|stop| stop.local_date))
        },
        last: last.map(StatPrice::from),
        prices: found.points.iter().map(StatPrice::from).collect(),
        pump: StatPriceMarks {
            lowest: pump(found.lowest_pump),
            highest: pump(found.highest_pump),
        },
        paid: StatPriceMarks {
            lowest: paid(found.lowest_paid),
            highest: paid(found.highest_paid),
        },
        left_out: StatPricesLeftOut {
            free: found.left_out.free,
            other_currency: found.left_out.other_currency,
            other_fuel: found.left_out.other_fuel,
        },
        unpaid_stop_count: found
            .points
            .iter()
            .filter(|point| point.paid_price_per_l.is_none())
            .count(),
    }))
}
