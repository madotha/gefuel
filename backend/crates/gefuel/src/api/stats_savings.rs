//! `/vehicles/{vehicle_id}/stats/savings`: what was paid less than at the pump (rules: `concept/statistics.md`,
//! "Savings"). Periods, dates and errors are those of [`super::stats`].

use axum::{
    Json,
    extract::{Query, State, rejection::QueryRejection},
};
use gefuel_calc::{SavingBucket, SavingStop, SavingSum, saving_stats, savings, savings_in};
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    access::vehicle::{Read, VehicleAccess},
    api::{
        fuel_stops::{money, money_decimals},
        stats::{StatBucketState, StatPeriod, StatQuery, begin, bucket_key, clock, parse_query},
        vehicles::date_text,
    },
    db::{self, fuel_stops::PaidStop},
    error::{ApiError, ProblemDoc},
    web::AppState,
};

/// What was paid less than at the pump. Amounts are in the vehicle's currency, and
/// `pump_total` = `paid_total` + `discount_total` + `rest_total`, exactly.
#[derive(Debug, Serialize, ToSchema)]
pub struct StatSavings {
    /// `discount_total` + `rest_total`; negative when more was paid than at the pump.
    pub saved_total: String,
    /// By a discount per litre.
    pub discount_total: String,
    /// Stops with a discount per litre.
    pub discount_stop_count: usize,
    /// By rounding, a voucher or anything else that made the amount paid another one than calculated; negative when more
    /// was paid.
    pub rest_total: String,
    /// Stops with such a difference.
    pub rest_stop_count: usize,
    /// Of `rest_total`: stops that nothing was paid for though the fuel had a price (a voucher for the whole amount).
    pub voucher_total: String,
    pub paid_total: String,
    /// What the fuel cost at the pump.
    pub pump_total: String,
    /// `saved_total` in percent of `pump_total`, 1 decimal; `null` when that is 0.
    pub saved_percent: Option<String>,
    /// Every stop, also those without any savings.
    pub stop_count: usize,
}

impl StatSavings {
    fn new(sum: &SavingSum, currency: &str) -> Self {
        let text = |value| money(value, currency);
        Self {
            saved_total: text(sum.saved()),
            discount_total: text(sum.discount),
            discount_stop_count: sum.discount_stop_count,
            rest_total: text(sum.rest),
            rest_stop_count: sum.rest_stop_count,
            voucher_total: text(sum.voucher),
            paid_total: text(sum.paid),
            pump_total: text(sum.at_pump()),
            saved_percent: sum.share().map(|value| value.to_string()),
            stop_count: sum.stop_count,
        }
    }
}

/// A month or a year of the period.
#[derive(Debug, Serialize, ToSchema)]
pub struct StatSavingsBucket {
    /// `YYYY-MM` or `YYYY`, as `period.grain` says.
    #[schema(example = "2026-12")]
    pub key: String,
    /// The dates of it that lie in the period.
    #[schema(format = Date)]
    pub from: String,
    #[schema(format = Date)]
    pub to: String,
    pub state: StatBucketState,
    #[serde(flatten)]
    pub savings: StatSavings,
}

impl StatSavingsBucket {
    fn new(found: &SavingBucket, currency: &str) -> Self {
        Self {
            key: bucket_key(found.bucket.key),
            from: date_text(found.bucket.from),
            to: date_text(found.bucket.to),
            state: found.bucket.state.into(),
            savings: StatSavings::new(&found.sum, currency),
        }
    }
}

/// A stop of a period that is shown by entries, in the vehicle's currency.
#[derive(Debug, Serialize, ToSchema)]
pub struct StatSavingStop {
    pub stop_id: Uuid,
    #[schema(format = Date)]
    pub local_date: String,
    pub discount: String,
    /// Negative: more was paid.
    pub rest: String,
    pub paid_total: String,
}

/// What discounts and roundings brought. Decimals are strings.
#[derive(Debug, Serialize, ToSchema)]
pub struct SavingsStatResponse {
    /// ISO 4217 code of the vehicle; every amount is in it.
    pub currency: String,
    /// `false`: no stop of the vehicle, in whichever period, had a discount or another amount paid than calculated. Then the
    /// statistic says nothing about this vehicle and is not offered.
    pub possible: bool,
    pub period: StatPeriod,
    /// `saved_total` is the number of the page. `null`: the period ends before the first stop, or there is none.
    pub totals: Option<StatSavings>,
    /// The same over `period.compared`. `null` also when the first stop is after its first day: the sum would miss some. No
    /// verdict.
    pub compared: Option<StatSavings>,
    /// Oldest first; empty when the period is shown by entries.
    pub buckets: Vec<StatSavingsBucket>,
    /// Every stop, oldest first, when the period is shown by entries; empty otherwise.
    pub entries: Vec<StatSavingStop>,
}

pub(super) fn saving_stop(stop: &PaidStop, vehicle_currency: &str) -> SavingStop<Uuid> {
    let found = savings(
        stop.pump_total,
        stop.volume_l,
        stop.coupon_per_l,
        stop.paid_total,
        money_decimals(&stop.currency),
    );
    SavingStop {
        id: stop.id,
        occurred_at: stop.occurred_at,
        local_date: stop.local_date,
        odometer_km: stop.odometer_km,
        paid_vehicle: stop.paid_total_vehicle,
        has_discount: stop.coupon_per_l.is_some(),
        savings: savings_in(
            found,
            stop.paid_total,
            stop.paid_total_vehicle,
            stop.fx_rate,
            money_decimals(vehicle_currency),
        ),
    }
}

/// What was paid less than at the pump in a period, by discounts and by the rest.
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/stats/savings",
    operation_id = "savings_stats",
    tag = "stats",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle"), StatQuery),
    responses(
        (status = 200, description = "The statistic", body = SavingsStatResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "As for `stats/consumption`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn savings_of(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    query: Result<Query<StatQuery>, QueryRejection>,
) -> Result<Json<SavingsStatResponse>, ApiError> {
    let (today, period) = parse_query(query, OffsetDateTime::now_utc())?;
    let (mut tx, vehicle) = begin(&state, &access).await?;
    let stops = db::fuel_stops::paid(&mut *tx, &access).await?;
    tx.commit().await?;

    let currency = vehicle.currency.as_str();
    let stops: Vec<_> = stops
        .iter()
        .map(|stop| saving_stop(stop, currency))
        .collect();
    let found = saving_stats(&stops, period, clock(today, &vehicle));
    let logged = found
        .range
        .span
        .is_some_and(|span| found.range.is_logged(span));
    Ok(Json(SavingsStatResponse {
        possible: found.any,
        period: StatPeriod::new(&found.range, stops.iter().map(|stop| stop.local_date)),
        totals: logged.then(|| StatSavings::new(&found.sum, currency)),
        compared: found
            .compared
            .as_ref()
            .map(|sum| StatSavings::new(sum, currency)),
        buckets: found
            .buckets
            .iter()
            .map(|bucket| StatSavingsBucket::new(bucket, currency))
            .collect(),
        entries: found
            .entries
            .iter()
            .map(|stop| StatSavingStop {
                stop_id: stop.id,
                local_date: date_text(stop.local_date),
                discount: money(stop.savings.discount, currency),
                rest: money(stop.savings.rest, currency),
                paid_total: money(stop.paid_vehicle, currency),
            })
            .collect(),
        currency: currency.to_owned(),
    }))
}
