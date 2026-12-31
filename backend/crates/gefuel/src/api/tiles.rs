//! The object `tiles` of a vehicle's summary: one entry for each tile the page asks for (IDs:
//! [`crate::board`], rules: `concept/statistics.md`, "The tiles each user chooses").
//!
//! - Every number is that of the page the tile opens: `gefuel_calc::tiles` takes it from the functions
//!   behind `/stats/...` and `/costs/years`. Here is only the shape.
//! - No text for people: what is missing is a code, the page words it.
//! - The admin's switch for costs and the personal one change nothing here, as for `/costs/years`.

use std::collections::BTreeSet;

use gefuel_calc::{
    BucketState, Clock, FullAtPurchase, Period, TileMissing as Missing, cost_tile, distance_tile,
    fuel_month_tile, mean_tile, per_tank_tile, price_tile, recent_tile, savings_tile, since_tile,
    year_compare_tile,
};
use rust_decimal::Decimal;
use serde::Serialize;
use sqlx::PgConnection;
use time::Date;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    access::vehicle::{Read, VehicleAccess},
    api::{
        costs::dated,
        fuel_stops::{money, money_decimals},
        stations::StationResponse,
        stats::{StatSpan, bucket_key, clock, price_stop},
        stats_savings::saving_stop,
        stats_stations::stations_of,
        vehicles::{date_text, decimal_text},
    },
    board::TileId,
    db::{self, fuel_stops::TimelineStop},
    error::ApiError,
};

/// The tiles a request asks for.
struct Wanted(BTreeSet<TileId>);

impl Wanted {
    /// IDs separated by commas. One that is not known is left out: *a page of a newer release must not
    /// lose its whole overview because this server lacks one tile, and the page sees by the missing
    /// entry which one that is.*
    fn parse(typed: &str) -> Self {
        Self(typed.split(',').filter_map(TileId::parse).collect())
    }

    fn has(&self, tile: TileId) -> bool {
        self.0.contains(&tile)
    }
}

/// Whether a tile has its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TileState {
    /// It has.
    Ok,
    /// Not enough logged yet; `missing` says what. Show a dash and that.
    TooLittle,
    /// The tile says nothing about a vehicle like this one: leave it out.
    NotPossible,
}

/// What a tile needs that is not there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TileMissing {
    /// A fuel stop: there is none at all.
    Stop,
    /// Two full tanks with a reading, the later one in the period, and no missing stop between.
    FullTanks,
    /// Two prices at the pump, in one currency and of one fuel.
    Prices,
    /// Three months since the first stop.
    Months,
    /// Three stops in the period.
    Stops,
    /// Two readings of the odometer.
    Readings,
    /// A log that goes back to 1 January of last year.
    YearBefore,
    /// 1000 km in the year.
    Distance,
    /// A cost besides fuel; this one and `savings` come with `not_possible`.
    Costs,
    /// A stop with a discount or another amount paid than calculated.
    Savings,
    /// A stop in the period that names its station.
    Station,
}

impl From<Missing> for TileMissing {
    fn from(missing: Missing) -> Self {
        match missing {
            Missing::Stop => Self::Stop,
            Missing::FullTanks => Self::FullTanks,
            Missing::Prices => Self::Prices,
            Missing::Months => Self::Months,
            Missing::Stops => Self::Stops,
            Missing::Readings => Self::Readings,
            Missing::YearBefore => Self::YearBefore,
            Missing::Distance => Self::Distance,
            Missing::Costs => Self::Costs,
            Missing::Savings => Self::Savings,
            Missing::Station => Self::Station,
        }
    }
}

/// The dates a tile's number is about, both included.
#[derive(Debug, Serialize, ToSchema)]
pub struct TilePeriod {
    #[serde(flatten)]
    pub span: StatSpan,
    /// The date of the first entry, when the log began after `from`: the number is from there on.
    /// `null`: the log covers the whole period.
    #[schema(format = Date)]
    pub since: Option<String>,
}

/// What every entry begins with.
#[derive(Debug, Serialize, ToSchema)]
pub struct TileHead {
    pub state: TileState,
    /// `null` exactly when `state` is `ok`.
    pub missing: Option<TileMissing>,
    /// `null`: there is no stop to take it from.
    pub period: Option<TilePeriod>,
}

impl TileHead {
    fn new(missing: Option<Missing>, period: Option<gefuel_calc::TilePeriod>) -> Self {
        Self {
            state: match missing {
                None => TileState::Ok,
                Some(missing) if missing.is_for_another_vehicle() => TileState::NotPossible,
                Some(_) => TileState::TooLittle,
            },
            missing: missing.map(TileMissing::from),
            period: period.map(|period| TilePeriod {
                span: period.span.into(),
                since: period.since.map(date_text),
            }),
        }
    }
}

/// A mean over the measured stretches that end in the last 12 months, as `/stats/consumption` and
/// `/stats/fuel-costs` have it.
#[derive(Debug, Serialize, ToSchema)]
pub struct MeanTile {
    #[serde(flatten)]
    pub head: TileHead,
    /// Per 100 km, 2 decimals: litres, or money in the vehicle's currency.
    pub value: Option<String>,
    /// Measured stretches: with `distance_km` the base of the number.
    pub segment_count: usize,
    pub distance_km: String,
}

/// Days since the last stop; `period` runs from it to today.
#[derive(Debug, Serialize, ToSchema)]
pub struct SinceTile {
    #[serde(flatten)]
    pub head: TileHead,
    /// 0: today.
    pub value: Option<i64>,
}

/// Paid for fuel in the 30 days up to today.
#[derive(Debug, Serialize, ToSchema)]
pub struct RecentTile {
    #[serde(flatten)]
    pub head: TileHead,
    /// In the vehicle's currency.
    pub value: Option<String>,
    pub stop_count: usize,
}

/// A price of the line.
#[derive(Debug, Serialize, ToSchema)]
pub struct TilePrice {
    pub stop_id: Uuid,
    #[schema(format = Date)]
    pub local_date: String,
    /// At the pump, 3 decimals.
    pub price_per_l: String,
}

/// The end of the line of `/stats/price`: one currency and one fuel, those of the last stop that was not
/// free, however old its points are.
#[derive(Debug, Serialize, ToSchema)]
pub struct PriceTile {
    #[serde(flatten)]
    pub head: TileHead,
    /// The newest price at the pump, 3 decimals. There also with `too_little`, when it is the only one.
    pub value: Option<String>,
    /// Of the prices, not always the vehicle's.
    pub currency: Option<String>,
    /// The newest ones, oldest first; the last one is `value`.
    #[schema(max_items = 6)]
    pub points: Vec<TilePrice>,
}

/// What was paid for fuel in a month, as `/stats/fuel-costs` has it.
#[derive(Debug, Serialize, ToSchema)]
pub struct TileMonth {
    /// `YYYY-MM`.
    #[schema(example = "2026-12")]
    pub month: String,
    pub paid_total: String,
    /// It holds today and does not end with it: "so far".
    pub running: bool,
}

/// Fuel per month in the last 12 months.
#[derive(Debug, Serialize, ToSchema)]
pub struct FuelMonthTile {
    #[serde(flatten)]
    pub head: TileHead,
    /// The mean per month, in the vehicle's currency.
    pub value: Option<String>,
    /// The months the mean is taken over.
    pub month_count: u32,
    /// Oldest first, from the month of the first stop on, also with `too_little`. The 12 calendar months up
    /// to this one: the mean also holds the last days of the month before them.
    #[schema(max_items = 12)]
    pub points: Vec<TileMonth>,
}

/// The way from one stop to the next in the last 12 months, as `/stats/stops` has it.
#[derive(Debug, Serialize, ToSchema)]
pub struct PerTankTile {
    #[serde(flatten)]
    pub head: TileHead,
    /// The median in kilometres, not rounded.
    pub value: Option<String>,
    /// How many ways it is taken over.
    pub count: usize,
}

/// The same span of the year before.
#[derive(Debug, Serialize, ToSchema)]
pub struct TileYearBefore {
    #[serde(flatten)]
    pub span: StatSpan,
    pub paid_total: String,
    pub stop_count: usize,
}

/// Paid for fuel in the year that holds today, as `/stats/fuel-costs` has it. Two amounts, never a verdict.
#[derive(Debug, Serialize, ToSchema)]
pub struct YearCompareTile {
    #[serde(flatten)]
    pub head: TileHead,
    /// Paid this year so far, in the vehicle's currency. There also with `too_little`, unless there is no stop at all.
    pub value: Option<String>,
    pub stop_count: usize,
    /// Up to the same day. `null`: the log began after the first day of last year, so its sum would miss
    /// something.
    pub compared: Option<TileYearBefore>,
}

/// Everything paid in the year that holds today, as `/costs/years` has it.
#[derive(Debug, Serialize, ToSchema)]
pub struct CostsYearTile {
    #[serde(flatten)]
    pub head: TileHead,
    /// Fuel and other costs, in the vehicle's currency.
    pub value: Option<String>,
    #[schema(example = 2026)]
    pub year: i32,
    pub fuel_total: String,
    pub other_total: String,
}

/// The same by the kilometres of the year, as `/costs/years` has it.
#[derive(Debug, Serialize, ToSchema)]
pub struct CostPerKmTile {
    #[serde(flatten)]
    pub head: TileHead,
    /// In the vehicle's currency, 2 decimals.
    pub value: Option<String>,
    #[schema(example = 2026)]
    pub year: i32,
    /// `null`: no two readings.
    pub driven_km: Option<String>,
}

/// The kilometres of the last 12 months, as `/stats/distance` has them.
#[derive(Debug, Serialize, ToSchema)]
pub struct DistanceTile {
    #[serde(flatten)]
    pub head: TileHead,
    /// In kilometres. `period.since` is the date of the first reading here.
    pub value: Option<String>,
    /// How many ways from one reading to the next it is made of.
    pub way_count: usize,
}

/// Paid less than at the pump in the year that holds today, as `/stats/savings` has it, in the vehicle's currency.
#[derive(Debug, Serialize, ToSchema)]
pub struct SavingsTile {
    #[serde(flatten)]
    pub head: TileHead,
    /// `discount_total` + `rest_total`; negative when more was paid than at the pump.
    pub value: Option<String>,
    /// By a discount per litre.
    pub discount_total: String,
    /// By rounding, a voucher or another difference.
    pub rest_total: String,
    /// `value` in percent of what the fuel cost at the pump, 1 decimal; `null` when that is 0.
    pub saved_percent: Option<String>,
}

/// The most visited station of the last 12 months, the first of `/stats/stations`.
#[derive(Debug, Serialize, ToSchema)]
pub struct StationsTile {
    #[serde(flatten)]
    pub head: TileHead,
    /// Its name.
    pub value: Option<String>,
    /// The station with its visits and its last price of these 12 months; show the price with its date only.
    pub station: Option<StationResponse>,
    /// How many stations were visited.
    pub station_count: usize,
}

/// One entry for each tile asked for, by its ID; one that was not asked for is not there. Decimals are
/// strings.
#[derive(Debug, Default, Serialize, ToSchema)]
pub struct SummaryTiles {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub consumption: Option<MeanTile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub fuel_per_100: Option<MeanTile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub since_last: Option<SinceTile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub last_30_days: Option<RecentTile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub price: Option<PriceTile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub fuel_month: Option<FuelMonthTile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub per_tank: Option<PerTankTile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub year_compare: Option<YearCompareTile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub costs_year: Option<CostsYearTile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub cost_per_km: Option<CostPerKmTile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub distance: Option<DistanceTile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub savings: Option<SavingsTile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub stations: Option<StationsTile>,
}

impl SummaryTiles {
    /// `asked`: `tiles` of the query; without it there is no object. `vehicle`: its stops, its purchase with a full tank and its currency. `conn`: the snapshot they were
    /// read in; prices and costs are read only when a tile needs them.
    pub(super) async fn load(
        conn: &mut PgConnection,
        access: &VehicleAccess<Read>,
        asked: Option<&str>,
        vehicle: (&[TimelineStop], Option<FullAtPurchase>, &str),
        today: Date,
    ) -> Result<Option<Self>, ApiError> {
        let Some(wanted) = asked.map(Wanted::parse) else {
            return Ok(None);
        };
        let row = db::vehicles::get(&mut *conn, access)
            .await?
            .ok_or(ApiError::NotFound)?;
        let mut tiles = Self::default();
        let clock = clock(today, &row);
        tiles.fuel(&wanted, vehicle, clock);
        if wanted.has(TileId::Price) {
            let stops = db::fuel_stops::priced(&mut *conn, access).await?;
            let prices: Vec<_> = stops.iter().map(|stop| price_stop(stop, &row)).collect();
            let found = price_tile(&prices, today);
            tiles.price = Some(PriceTile {
                head: TileHead::new(found.missing, found.period),
                value: found
                    .points
                    .last()
                    .map(|point| point.pump_price_per_l.to_string()),
                currency: found.currency.map(str::to_owned),
                points: found
                    .points
                    .iter()
                    .map(|point| TilePrice {
                        stop_id: point.id,
                        local_date: date_text(point.local_date),
                        price_per_l: point.pump_price_per_l.to_string(),
                    })
                    .collect(),
            });
        }
        if wanted.has(TileId::Savings) {
            let currency = vehicle.2;
            let stops: Vec<_> = db::fuel_stops::paid(&mut *conn, access)
                .await?
                .iter()
                .map(|stop| saving_stop(stop, currency))
                .collect();
            let found = savings_tile(&stops, clock);
            tiles.savings = Some(SavingsTile {
                value: found
                    .missing
                    .is_none()
                    .then(|| money(found.sum.saved(), currency)),
                head: TileHead::new(found.missing, found.period),
                discount_total: money(found.sum.discount, currency),
                rest_total: money(found.sum.rest, currency),
                saved_percent: found.sum.share().map(|value| value.to_string()),
            });
        }
        if wanted.has(TileId::Stations) {
            let timeline = vehicle.0;
            let stops = db::fuel_stops::station_stops(&mut *conn, access, None).await?;
            let (range, found, _) = stations_of(stops, timeline, Period::Last12Months, clock);
            let missing = match found.first() {
                Some(_) => None,
                None if timeline.is_empty() => Some(Missing::Stop),
                None => Some(Missing::Station),
            };
            tiles.stations = Some(StationsTile {
                head: TileHead::new(missing, gefuel_calc::TilePeriod::of(&range)),
                value: found.first().map(|station| station.name.clone()),
                station: found.first().map(StationResponse::from),
                station_count: found.len(),
            });
        }
        if wanted.has(TileId::CostsYear) || wanted.has(TileId::CostPerKm) {
            let costs = db::costs::entries(&mut *conn, access).await?;
            let costs: Vec<_> = costs.iter().map(dated).collect();
            let (timeline, purchase, currency) = vehicle;
            let found = cost_tile(timeline, &costs, purchase, clock);
            tiles.costs_year = wanted.has(TileId::CostsYear).then(|| CostsYearTile {
                head: TileHead::new(found.missing, found.period),
                value: found
                    .missing
                    .is_none()
                    .then(|| money(found.sums.total(), currency)),
                year: found.year,
                fuel_total: money(found.sums.fuel, currency),
                other_total: money(found.sums.other, currency),
            });
            tiles.cost_per_km = wanted.has(TileId::CostPerKm).then(|| CostPerKmTile {
                head: TileHead::new(found.per_km_missing, found.period),
                value: found
                    .per_km
                    .filter(|_| found.per_km_missing.is_none())
                    .map(|value| value.to_string()),
                year: found.year,
                driven_km: found.driven_km.map(decimal_text),
            });
        }
        Ok(Some(tiles))
    }

    /// The tiles that need nothing but the stops.
    fn fuel(
        &mut self,
        wanted: &Wanted,
        (stops, purchase, currency): (&[TimelineStop], Option<FullAtPurchase>, &str),
        clock: Clock,
    ) {
        let today = clock.today;
        if wanted.has(TileId::Consumption) || wanted.has(TileId::FuelPer100) {
            let found = mean_tile(stops, purchase, today);
            let mean = |tile, value: Option<Decimal>| {
                wanted.has(tile).then(|| MeanTile {
                    head: TileHead::new(found.missing, found.period),
                    value: value.map(|value| value.to_string()),
                    segment_count: found.summary.segment_count,
                    distance_km: decimal_text(found.summary.distance_km),
                })
            };
            self.consumption = mean(TileId::Consumption, found.summary.l_per_100km);
            self.fuel_per_100 = mean(TileId::FuelPer100, found.summary.cost_per_100km);
        }
        if wanted.has(TileId::SinceLast) {
            let found = since_tile(stops, today);
            self.since_last = Some(SinceTile {
                head: TileHead::new(found.missing, found.period),
                value: found.days,
            });
        }
        if wanted.has(TileId::Last30Days) {
            let found = recent_tile(stops, today);
            self.last_30_days = Some(RecentTile {
                value: found
                    .missing
                    .is_none()
                    .then(|| money(found.summary.cost_vehicle, currency)),
                head: TileHead::new(found.missing, found.period),
                stop_count: found.summary.stop_count,
            });
        }
        if wanted.has(TileId::FuelMonth) {
            let found = fuel_month_tile(stops, purchase, clock, money_decimals(currency));
            self.fuel_month = Some(FuelMonthTile {
                head: TileHead::new(found.missing, found.period),
                value: found.per_month.map(|value| money(value, currency)),
                month_count: found.months,
                points: found
                    .points
                    .iter()
                    .map(|point| TileMonth {
                        month: bucket_key(point.bucket.key),
                        paid_total: money(point.summary.cost_vehicle, currency),
                        running: point.bucket.state == BucketState::Running,
                    })
                    .collect(),
            });
        }
        if wanted.has(TileId::PerTank) {
            let found = per_tank_tile(stops, purchase, today);
            self.per_tank = Some(PerTankTile {
                head: TileHead::new(found.missing, found.period),
                value: found.km.map(decimal_text),
                count: found.count,
            });
        }
        if wanted.has(TileId::Distance) {
            let found = distance_tile(stops, purchase, clock);
            self.distance = Some(DistanceTile {
                head: TileHead::new(found.missing, found.period),
                value: found.km.map(decimal_text),
                way_count: found.way_count,
            });
        }
        if wanted.has(TileId::YearCompare) {
            let found = year_compare_tile(stops, purchase, clock);
            self.year_compare = Some(YearCompareTile {
                head: TileHead::new(found.missing, found.period),
                value: (!stops.is_empty()).then(|| money(found.summary.cost_vehicle, currency)),
                stop_count: found.summary.stop_count,
                compared: found.compared.map(|(span, summary)| TileYearBefore {
                    span: span.into(),
                    paid_total: money(summary.cost_vehicle, currency),
                    stop_count: summary.stop_count,
                }),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_known_is_left_out() {
        for (typed, wanted) in [
            ("", vec![]),
            (
                "price,from_the_future,consumption,price,",
                vec![TileId::Consumption, TileId::Price],
            ),
            ("Price, price", vec![]),
        ] {
            let found: Vec<_> = Wanted::parse(typed).0.into_iter().collect();
            assert_eq!(found, wanted, "{typed}");
        }
    }
}
