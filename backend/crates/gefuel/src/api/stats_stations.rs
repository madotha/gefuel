//! `/vehicles/{vehicle_id}/stats/stations`: where the vehicle was fuelled (rules: `concept/statistics.md`,
//! "Stations"). What is one station is decided in [`crate::stations`], as for `/stations`; periods, dates
//! and errors are those of [`super::stats`].

use axum::{
    Json,
    extract::{Query, State, rejection::QueryRejection},
};
use gefuel_calc::{Clock, Period, stop_dates};
use rust_decimal::Decimal;
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::{
    access::vehicle::{Read, VehicleAccess},
    api::{
        fuel_stops::money,
        stations::StationResponse,
        stats::{StatGrain, StatPeriod, StatQuery, begin, clock, parse_query},
        vehicles::decimal_text,
    },
    db::{self, fuel_stops::TimelineStop},
    error::{ApiError, ProblemDoc},
    stations::{Station, StationStop, stations_in},
    web::AppState,
};

/// The most stations of an answer, as for `/stations`.
const MOST: usize = 100;

/// A station with its stops of the period. Name, place and `osm_id` are those of the station whatever the period; the visits and
/// the last price are of the period. The price always comes with its date: *it says what it cost then, not where it is cheap.*
#[derive(Debug, Serialize, ToSchema)]
pub struct StatStation {
    #[serde(flatten)]
    pub station: StationResponse,
    pub volume_l: String,
    /// Amount paid, in the vehicle's currency (`last_price_per_l` is in `last_currency`).
    pub paid_total: String,
}

/// Several stations together.
#[derive(Debug, Serialize, ToSchema)]
pub struct StatStationsSum {
    pub station_count: usize,
    pub visits: usize,
    pub volume_l: String,
    /// In the vehicle's currency.
    pub paid_total: String,
}

impl StatStationsSum {
    fn new(stations: &[Station], currency: &str) -> Self {
        let sum = |of: fn(&Station) -> Decimal| stations.iter().map(of).sum::<Decimal>();
        Self {
            station_count: stations.len(),
            visits: stations.iter().map(|station| station.visits).sum(),
            volume_l: decimal_text(sum(|station| station.volume_l)),
            paid_total: money(sum(|station| station.paid_vehicle), currency),
        }
    }
}

/// Where the vehicle was fuelled. Decimals are strings. No order by price and no "cheapest": prices move, so a station
/// visited in a cheap month would look cheap.
#[derive(Debug, Serialize, ToSchema)]
pub struct StationStatResponse {
    /// ISO 4217 code of the vehicle: of every `paid_total`.
    pub currency: String,
    /// `grain` is always `entries`, and there is no `compared`.
    pub period: StatPeriod,
    /// The most visited first, of equal ones the one visited last.
    #[schema(max_items = 100)]
    pub stations: Vec<StatStation>,
    /// Every station of the period, also those left out of `stations`.
    pub totals: StatStationsSum,
    /// Those after the first 100; all 0 when `stations` has every one.
    pub left_out: StatStationsSum,
    /// Stops of the period that name no station: in no number here.
    pub stops_without_station: usize,
}

/// The stations of a period, and how many of its stops name none.
pub(super) fn stations_of(
    stops: Vec<StationStop>,
    timeline: &[TimelineStop],
    period: Period,
    clock: Clock,
) -> (gefuel_calc::PeriodRange, Vec<Station>, usize) {
    let range = period.range(clock, stop_dates(timeline));
    let inside = range.span.map_or(0, |span| {
        timeline
            .iter()
            .filter(|stop| span.contains(stop.local_date))
            .count()
    });
    let stations = range.span.map_or_default(|span| stations_in(stops, span));
    let named: usize = stations.iter().map(|station| station.visits).sum();
    (range, stations, inside.saturating_sub(named))
}

/// The stations the vehicle was fuelled at in a period, with visits, litres, amount paid and the last price at the pump.
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/stats/stations",
    operation_id = "station_stats",
    tag = "stats",
    params(("vehicle_id" = uuid::Uuid, Path, description = "The vehicle"), StatQuery),
    responses(
        (status = 200, description = "The statistic", body = StationStatResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "As for `stats/consumption`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn stations(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    query: Result<Query<StatQuery>, QueryRejection>,
) -> Result<Json<StationStatResponse>, ApiError> {
    let (today, period) = parse_query(query, OffsetDateTime::now_utc())?;
    let (mut tx, vehicle) = begin(&state, &access).await?;
    let timeline = db::fuel_stops::timeline(&mut *tx, &access).await?;
    let stops = db::fuel_stops::station_stops(&mut *tx, &access, None).await?;
    tx.commit().await?;

    let currency = vehicle.currency.as_str();
    let (range, found, without) = stations_of(stops, &timeline, period, clock(today, &vehicle));
    let (shown, left_out) = found.split_at(found.len().min(MOST));
    Ok(Json(StationStatResponse {
        period: StatPeriod {
            grain: StatGrain::Entries,
            compared: None,
            ..StatPeriod::new(&range, timeline.iter().map(|stop| stop.local_date))
        },
        stations: shown
            .iter()
            .map(|station| StatStation {
                station: station.into(),
                volume_l: decimal_text(station.volume_l),
                paid_total: money(station.paid_vehicle, currency),
            })
            .collect(),
        totals: StatStationsSum::new(&found, currency),
        left_out: StatStationsSum::new(left_out, currency),
        stops_without_station: without,
        currency: currency.to_owned(),
    }))
}
