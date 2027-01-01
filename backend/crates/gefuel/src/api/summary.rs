//! `/vehicles/{vehicle_id}/summary`, `/vehicles/{vehicle_id}/years` and
//! `/vehicles/{vehicle_id}/fuel-stops/months`: the numbers of the dashboard, the statistics
//! per year and the month headers of the history.
//!
//! - Nothing is stored: every answer is calculated from the vehicle's stops as
//!   they are now (`gefuel-calc`).
//! - Periods are local dates, as entered on the stops. Only the client knows the
//!   user's date, so it sends `today`.

use std::collections::{BTreeMap, HashMap};

use axum::{
    Json,
    extract::{Query, State, rejection::QueryRejection},
};
use gefuel_calc::{
    StopConsumption, YearSummary, period_summary, sort_stops,
    tiles::{PRICE_POINTS, RECENT_DAYS},
    year_before, year_summaries,
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::{Date, Duration, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    access::vehicle::{Read, VehicleAccess},
    api::{
        fuel_stops::{Filter, FuelStopResponse, as_entered, consumptions, money},
        tiles::SummaryTiles,
        vehicles::{date_text, decimal_text, earliest_date, parse_date},
    },
    db::{self, fuel_stops::StopFacts},
    error::{ApiError, ProblemDoc},
    web::AppState,
};

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub struct SummaryQuery {
    /// The user's local date, `YYYY-MM-DD`; not after tomorrow (UTC).
    #[param(required = true, value_type = String, format = Date)]
    pub today: Option<String>,
    /// IDs of tiles, separated by commas: what the answer's `tiles` holds. An ID this server does not know is
    /// left out of the answer and is no error, so an app of another release always gets the rest.
    #[param(example = "consumption,fuel_month")]
    pub tiles: Option<String>,
}

/// The newest stop with a known odometer.
#[derive(Debug, Serialize, ToSchema)]
pub struct LastOdometer {
    pub odometer_km: String,
    /// With the offset it was entered in.
    #[serde(with = "time::serde::rfc3339")]
    pub occurred_at: OffsetDateTime,
    pub stop_id: Uuid,
}

/// Averages over the stretches between two full tanks that end in the period.
/// Stretches that cannot be measured are left out.
#[derive(Debug, Serialize, ToSchema)]
pub struct Averages {
    /// 12 months before `to`, or the date of the first stop when that is later.
    /// `null`: no stop up to `to`.
    #[schema(format = Date)]
    pub from: Option<String>,
    /// `today` as sent. Both dates are included.
    #[schema(format = Date)]
    pub to: String,
    /// `false`: the stops do not reach back 12 months.
    pub full_period: bool,
    /// Of the measured stretches.
    pub distance_km: String,
    /// Measured stretches in the period.
    pub segment_count: usize,
    /// 2 decimals; `null` without a measured stretch.
    pub l_per_100km: Option<String>,
    /// In the vehicle's currency, 2 decimals; `null` without a measured stretch.
    pub cost_per_100km: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RecentCost {
    /// Amount paid, in the vehicle's currency.
    pub paid_total: String,
    pub stop_count: usize,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RecentPrice {
    pub stop_id: Uuid,
    #[schema(format = Date)]
    pub local_date: String,
    /// The price at the pump, 3 decimals.
    pub price_per_l: String,
    pub currency: String,
}

/// A vehicle at a glance. Decimals are strings.
#[derive(Debug, Serialize, ToSchema)]
pub struct SummaryResponse {
    /// ISO 4217 code of the vehicle.
    pub currency: String,
    /// All stops.
    pub stop_count: usize,
    /// The newest stop by `occurred_at`.
    pub last_stop: Option<FuelStopResponse>,
    pub last_odometer: Option<LastOdometer>,
    /// The coupon of the newest stop that has one, in `last_coupon_currency`.
    pub last_coupon_per_l: Option<String>,
    pub last_coupon_currency: Option<String>,
    pub averages: Averages,
    /// The 30 days up to and including `today`.
    pub last_30_days: RecentCost,
    /// Up to 6 of the newest stops that were not free, in the currency of the last of them, oldest
    /// first.
    pub recent_prices: Vec<RecentPrice>,
    /// Only when the request has `tiles`: an entry for each ID asked for that this server knows.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub tiles: Option<SummaryTiles>,
}

/// The stops of one calendar month (dates as entered).
#[derive(Debug, Serialize, ToSchema)]
pub struct MonthResponse {
    /// `YYYY-MM`.
    #[schema(example = "2026-12")]
    pub month: String,
    pub stop_count: i64,
    /// Amount paid, in the vehicle's currency.
    pub paid_total: String,
}

/// The user's date, as every route takes it.
pub(super) fn parse_today(typed: Option<&str>, now: OffsetDateTime) -> Result<Date, &'static str> {
    let today = parse_date(typed.ok_or("required")?).ok_or("invalid")?;
    if today < earliest_date() || today > (now + Duration::DAY).date() {
        return Err("out_of_range");
    }
    Ok(today)
}

/// The dashboard's numbers for one vehicle.
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/summary",
    tag = "fuel-stops",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle"), SummaryQuery),
    responses(
        (status = 200, description = "The summary", body = SummaryResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`today`: `required`, `invalid` (also for an unknown or repeated parameter), `out_of_range`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn summary(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    query: Result<Query<SummaryQuery>, QueryRejection>,
) -> Result<Json<SummaryResponse>, ApiError> {
    let Query(query) = query.map_err(|_| ApiError::field("today", "invalid"))?;
    let today = parse_today(query.today.as_deref(), OffsetDateTime::now_utc())
        .map_err(|code| ApiError::field("today", code))?;
    load(&state, &access, query.tiles.as_deref(), today)
        .await
        .map(Json)
}

/// The summary on a day; `tiles`: the IDs asked for.
pub(super) async fn load(
    state: &AppState,
    access: &VehicleAccess<Read>,
    asked: Option<&str>,
    today: Date,
) -> Result<SummaryResponse, ApiError> {
    // One snapshot for all queries, so the parts of the answer belong together.
    let mut tx = state
        .pool
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await?;
    let currency = db::fuel_stops::vehicle_currency(&mut *tx, access)
        .await?
        .ok_or(ApiError::NotFound)?;
    let timeline = db::fuel_stops::timeline(&mut *tx, access).await?;
    let facts: HashMap<Uuid, StopFacts> = db::fuel_stops::facts(&mut *tx, access)
        .await?
        .into_iter()
        .map(|facts| (facts.id, facts))
        .collect();
    let mut newest_first = sort_stops(&timeline);
    newest_first.reverse();
    let last_stop = match newest_first.first() {
        Some(stop) => db::fuel_stops::get(&mut *tx, access, stop.id).await?,
        None => None,
    };
    let purchase = db::vehicles::full_at_purchase(&mut *tx, access).await?;
    let vehicle = (timeline.as_slice(), purchase, currency.as_str());
    let tiles = SummaryTiles::load(&mut tx, access, asked, vehicle, today).await?;
    tx.commit().await?;

    let last_odometer = newest_first.iter().find_map(|stop| {
        Some(LastOdometer {
            odometer_km: decimal_text(stop.odometer_km?),
            occurred_at: as_entered(stop.occurred_at, facts.get(&stop.id)?.utc_offset_minutes),
            stop_id: stop.id,
        })
    });
    let last_coupon = newest_first.iter().find_map(|stop| {
        let facts = facts.get(&stop.id)?;
        Some((facts.coupon_per_l?, facts.currency.clone()))
    });
    // Free fuel says nothing about prices.
    let priced: Vec<_> = newest_first
        .iter()
        .filter_map(|stop| Some((stop, facts.get(&stop.id)?)))
        .filter(|(_, facts)| !facts.pump_price_per_l.is_zero())
        .collect();
    let mut recent_prices: Vec<RecentPrice> = priced
        .iter()
        .filter(|(_, facts)| facts.currency == priced[0].1.currency)
        .take(PRICE_POINTS)
        .map(|(stop, facts)| RecentPrice {
            stop_id: stop.id,
            local_date: date_text(stop.local_date),
            price_per_l: facts.pump_price_per_l.to_string(),
            currency: facts.currency.clone(),
        })
        .collect();
    recent_prices.reverse();

    let year_ago = year_before(today);
    let first = timeline
        .iter()
        .map(|stop| stop.local_date)
        .min()
        .filter(|first| *first <= today);
    let averages = period_summary(&timeline, Some(year_ago), Some(today), purchase);
    let recent = period_summary(
        &timeline,
        Some(today.saturating_sub(Duration::days(RECENT_DAYS - 1))),
        Some(today),
        purchase,
    );
    let consumption = last_stop
        .as_ref()
        .and_then(|stop| consumptions(&timeline, purchase).remove(&stop.id))
        .unwrap_or(StopConsumption::None);

    Ok(SummaryResponse {
        stop_count: timeline.len(),
        last_stop: last_stop.map(|stop| FuelStopResponse::new(stop, consumption)),
        last_odometer,
        last_coupon_per_l: last_coupon
            .as_ref()
            .map(|(coupon, _)| decimal_text(*coupon)),
        last_coupon_currency: last_coupon.map(|(_, currency)| currency),
        averages: Averages {
            from: first.map(|first| date_text(first.max(year_ago))),
            to: date_text(today),
            full_period: first.is_some_and(|first| first <= year_ago),
            distance_km: decimal_text(averages.distance_km),
            segment_count: averages.segment_count,
            l_per_100km: averages.l_per_100km.map(|value| value.to_string()),
            cost_per_100km: averages.cost_per_100km.map(|value| value.to_string()),
        },
        last_30_days: RecentCost {
            paid_total: money(recent.cost_vehicle, &currency),
            stop_count: recent.stop_count,
        },
        recent_prices,
        tiles,
        currency,
    })
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub struct MonthsQuery {
    /// As for the list of stops.
    #[param(value_type = Option<u32>, minimum = 1886, maximum = 9999)]
    pub year: Option<String>,
    /// As for the list of stops.
    pub q: Option<String>,
}

/// Number of stops and amount paid of every month with a stop, newest first. With `year`
/// and `q` only the stops that the list then shows count, so a month never says more than the
/// rows below it.
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/fuel-stops/months",
    tag = "fuel-stops",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle"), MonthsQuery),
    responses(
        (status = 200, description = "The months", body = Vec<MonthResponse>),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`year`: `invalid`, `out_of_range`; `q`: `too_long`, `invalid` (also for an unknown parameter)", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn months(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    query: Result<Query<MonthsQuery>, QueryRejection>,
) -> Result<Json<Vec<MonthResponse>>, ApiError> {
    let Query(query) = query.map_err(|_| ApiError::field("q", "invalid"))?;
    let filter = Filter::parse(query.year.as_deref(), query.q.as_deref())?;
    let mut tx = state
        .pool
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await?;
    let currency = db::fuel_stops::vehicle_currency(&mut *tx, &access)
        .await?
        .ok_or(ApiError::NotFound)?;
    let timeline = db::fuel_stops::timeline(&mut *tx, &access).await?;
    let stops = filter.apply(&mut tx, &access, &timeline).await?;
    tx.commit().await?;
    let mut months: BTreeMap<(i32, u8), (i64, Decimal)> = BTreeMap::new();
    for stop in stops {
        let date = stop.local_date;
        let month = months
            .entry((date.year(), date.month().into()))
            .or_default();
        month.0 += 1;
        month.1 += stop.paid_total_vehicle;
    }
    Ok(Json(
        months
            .into_iter()
            .rev()
            .map(|((year, month), (stop_count, paid_total))| MonthResponse {
                month: format!("{year:04}-{month:02}"),
                stop_count,
                paid_total: money(paid_total, &currency),
            })
            .collect(),
    ))
}

/// One calendar year of a vehicle, by the dates as entered.
#[derive(Debug, Serialize, ToSchema)]
pub struct YearResponse {
    #[schema(example = 2026)]
    pub year: i32,
    pub stop_count: usize,
    /// Litres of all stops of the year.
    pub volume_l: String,
    /// Amount paid for them, in the vehicle's currency.
    pub paid_total: String,
    /// Kilometres by the odometer, a stop with "a stop before this one is missing" included. The
    /// way between two readings belongs to the year of the later one. The reading at purchase counts when the tank was full then. `null`: no two
    /// readings.
    pub driven_km: Option<String>,
    /// Over the measured stretches between two full tanks that end in the year: litres by
    /// kilometres, 2 decimals; `null` without one.
    pub l_per_100km: Option<String>,
    /// Over the same stretches, in the vehicle's currency, 2 decimals.
    pub cost_per_100km: Option<String>,
}

impl YearResponse {
    pub(super) fn new(found: &YearSummary, currency: &str) -> Self {
        Self {
            year: found.year,
            stop_count: found.summary.stop_count,
            volume_l: decimal_text(found.summary.volume_l),
            paid_total: money(found.summary.cost_vehicle, currency),
            driven_km: found.driven_km.map(decimal_text),
            l_per_100km: found.summary.l_per_100km.map(|value| value.to_string()),
            cost_per_100km: found.summary.cost_per_100km.map(|value| value.to_string()),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct YearsResponse {
    /// ISO 4217 code of the vehicle.
    pub currency: String,
    /// Every year with a stop, newest first.
    pub years: Vec<YearResponse>,
}

/// The vehicle's numbers per year. Decimals are strings.
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/years",
    tag = "fuel-stops",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    responses(
        (status = 200, description = "The years", body = YearsResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn years(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
) -> Result<Json<YearsResponse>, ApiError> {
    let mut tx = state
        .pool
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await?;
    let currency = db::fuel_stops::vehicle_currency(&mut *tx, &access)
        .await?
        .ok_or(ApiError::NotFound)?;
    let timeline = db::fuel_stops::timeline(&mut *tx, &access).await?;
    let purchase = db::vehicles::full_at_purchase(&mut *tx, &access).await?;
    tx.commit().await?;
    let years = year_summaries(&timeline, purchase)
        .into_iter()
        .map(|found| YearResponse::new(&found, &currency))
        .collect();
    Ok(Json(YearsResponse { currency, years }))
}

#[cfg(test)]
mod tests {
    use time::format_description::well_known::Rfc3339;

    use super::*;

    fn date(text: &str) -> Date {
        parse_date(text).unwrap()
    }

    #[test]
    fn a_year_before() {
        for (day, before) in [
            ("2026-12-22", "2025-12-22"),
            ("2028-02-29", "2027-02-28"),
            ("2029-02-28", "2028-02-28"),
        ] {
            assert_eq!(year_before(date(day)), date(before));
        }
    }

    #[test]
    fn today_is_a_date_until_tomorrow() {
        let now = OffsetDateTime::parse("2026-03-08T23:00:00Z", &Rfc3339).unwrap();
        let parse = |typed| parse_today(Some(typed), now);
        assert_eq!(parse_today(None, now), Err("required"));
        assert_eq!(parse("2026-03-09"), Ok(date("2026-03-09")));
        assert_eq!(parse("2026-03-10"), Err("out_of_range"));
        assert_eq!(parse("1885-12-31"), Err("out_of_range"));
        for typed in [
            "",
            "2026-3-8",
            "2026-02-30",
            "08.03.2026",
            "2026-03-08T00:00:00Z",
        ] {
            assert_eq!(parse(typed), Err("invalid"), "{typed}");
        }
    }
}
