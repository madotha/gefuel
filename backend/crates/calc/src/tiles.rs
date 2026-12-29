//! The tiles of the overview (`concept/statistics.md`, "The tiles each user chooses").
//!
//! | Rust                | TypeScript    | Does                                                        |
//! |---------------------|---------------|-------------------------------------------------------------|
//! | `mean_tile`         | (server only) | Consumption and fuel per 100 km of the last 12 months       |
//! | `since_tile`        | (server only) | Days since the last stop                                    |
//! | `recent_tile`       | (server only) | Paid for fuel in the last 30 days                           |
//! | `price_tile`        | (server only) | The newest prices at the pump                               |
//! | `fuel_month_tile`   | (server only) | Fuel per month: the mean and the months of the last 12      |
//! | `per_tank_tile`     | (server only) | Median of the kilometres from one stop to the next          |
//! | `year_compare_tile` | (server only) | Paid for fuel this year, and in the same span of the last   |
//! | `cost_tile`         | (server only) | Everything paid this year, and by its kilometres            |
//! | `distance_tile`     | (server only) | Kilometres of the last 12 months                            |
//! | `savings_tile`      | (server only) | Paid less than at the pump this year                        |
//!
//! A tile is the preview of a page, so nothing here calculates a number: each one is taken from the
//! function behind that page ([`crate::stats`], [`crate::costs`], [`crate::distance`],
//! [`crate::savings`]), for the span the page shows it for.
//! What is decided here is only what a tile says when a number is missing, and how many points it has.

use rust_decimal::Decimal;
use time::{Date, Duration, Month};

use crate::{
    consumption::{ConsumptionStop, FullAtPurchase, PeriodSummary, period_summary, sort_stops},
    costs::{CostPeriod, DatedCost, cost_years},
    distance::distance_stats,
    savings::{SavingStop, SavingSum, saving_stats},
    stats::{
        BucketState, BucketSummary, Clock, MEDIANS_FROM_STOPS, Period, PeriodRange, PricePoint,
        PriceStop, Span, fuel_cost_stats, price_stats, stop_dates, stop_stats, totals,
    },
};

/// Months in the bars of a tile.
pub const MONTH_POINTS: usize = 12;
/// Prices in the line of a tile.
pub const PRICE_POINTS: usize = 6;
/// The line needs this many prices.
pub const PRICES_FROM: usize = 2;
/// Days of the tile "last 30 days", today included.
pub const RECENT_DAYS: i64 = 30;

/// What a tile needs that is not there yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileMissing {
    /// A fuel stop.
    Stop,
    /// Two full tanks with a reading, the later one in the period, and no missing stop between.
    FullTanks,
    /// [`PRICES_FROM`] prices at the pump, in one currency and of one fuel.
    Prices,
    /// [`PER_MONTH_FROM_MONTHS`](crate::stats::PER_MONTH_FROM_MONTHS) months.
    Months,
    /// [`MEDIANS_FROM_STOPS`] stops in the period.
    Stops,
    /// Two stops in a row with a reading, or two readings for the kilometres of the year or of the last
    /// 12 months, the later one in them.
    Readings,
    /// A log that goes back to 1 January of last year.
    YearBefore,
    /// [`PER_KM_FROM_KM`](crate::costs::PER_KM_FROM_KM) kilometres in the year.
    Distance,
    /// A cost besides fuel. Not a matter of time: see [`TileMissing::is_for_another_vehicle`].
    Costs,
    /// A stop with a discount or another amount paid than calculated. As for the costs.
    Savings,
    /// A stop in the period that names its station.
    Station,
}

impl TileMissing {
    /// The tile says nothing about a vehicle like this one, however long it is logged: it is left out,
    /// not shown with a dash.
    #[must_use]
    pub fn is_for_another_vehicle(self) -> bool {
        matches!(self, Self::Costs | Self::Savings)
    }
}

/// The dates a tile's number is about, both included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TilePeriod {
    pub span: Span,
    /// The first entry, when the log began after the span's first day: the number is from there on.
    pub since: Option<Date>,
}

impl TilePeriod {
    fn new(span: Span, first: Option<Date>) -> Self {
        Self {
            span,
            since: first.filter(|first| *first > span.from),
        }
    }

    /// The dates of a period, since the first stop.
    #[must_use]
    pub fn of(range: &PeriodRange) -> Option<Self> {
        Some(Self::new(range.span?, range.stops.map(|stops| stops.from)))
    }
}

/// `missing`, unless there is no stop at all: then that is what is missing first.
fn unless_empty(stops: usize, missing: Option<TileMissing>) -> Option<TileMissing> {
    if stops == 0 {
        Some(TileMissing::Stop)
    } else {
        missing
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeanTile {
    pub period: Option<TilePeriod>,
    /// `l_per_100km` and `cost_per_100km` are the two numbers, with their base.
    pub summary: PeriodSummary,
    pub missing: Option<TileMissing>,
}

/// Consumption and fuel per 100 km: the last 12 months of [`totals`].
#[must_use]
pub fn mean_tile<Id: Ord + Clone>(
    stops: &[ConsumptionStop<Id>],
    purchase: Option<FullAtPurchase>,
    today: Date,
) -> MeanTile {
    let found = totals(stops, purchase, Period::Last12Months, today);
    let measured = found.summary.l_per_100km.is_some();
    MeanTile {
        period: TilePeriod::of(&found.range),
        missing: unless_empty(stops.len(), (!measured).then_some(TileMissing::FullTanks)),
        summary: found.summary,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SinceTile {
    /// From the last stop to today.
    pub period: Option<TilePeriod>,
    /// 0 also for a stop dated tomorrow (another time zone).
    pub days: Option<i64>,
    pub missing: Option<TileMissing>,
}

/// Days since the newest stop.
#[must_use]
pub fn since_tile<Id: Ord>(stops: &[ConsumptionStop<Id>], today: Date) -> SinceTile {
    let last = sort_stops(stops).last().map(|stop| stop.local_date);
    SinceTile {
        period: last.map(|last| {
            let span = Span {
                from: last,
                to: today.max(last),
            };
            TilePeriod::new(span, None)
        }),
        days: last.map(|last| (today - last).whole_days().max(0)),
        missing: unless_empty(stops.len(), None),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentTile {
    pub period: Option<TilePeriod>,
    /// `cost_vehicle` is the number.
    pub summary: PeriodSummary,
    pub missing: Option<TileMissing>,
}

/// Paid for fuel in the [`RECENT_DAYS`] days up to today.
#[must_use]
pub fn recent_tile<Id: Ord + Clone>(stops: &[ConsumptionStop<Id>], today: Date) -> RecentTile {
    let span = Span {
        from: today.saturating_sub(Duration::days(RECENT_DAYS - 1)),
        to: today,
    };
    RecentTile {
        period: Some(TilePeriod::new(
            span,
            stop_dates(stops).map(|dates| dates.from),
        )),
        // Money and stops only: the purchase matters for stretches.
        summary: period_summary(stops, Some(span.from), Some(span.to), None),
        missing: unless_empty(stops.len(), None),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceTile<Id, Currency> {
    /// From the first point to the last.
    pub period: Option<TilePeriod>,
    /// That of the points, not always the vehicle's.
    pub currency: Option<Currency>,
    /// The newest ones, at most [`PRICE_POINTS`], oldest first; the last one is the number. A single one
    /// is there, too: it is a price, but no line.
    pub points: Vec<PricePoint<Id>>,
    pub missing: Option<TileMissing>,
}

/// The end of the line of [`price_stats`], however old its points are.
#[must_use]
pub fn price_tile<Id: Ord + Clone, Currency: Eq + Clone, Fuel: Eq + Clone>(
    stops: &[PriceStop<Id, Currency, Fuel>],
    today: Date,
) -> PriceTile<Id, Currency> {
    let found = price_stats(stops, Period::All, today);
    let mut points = found.points;
    points.drain(..points.len().saturating_sub(PRICE_POINTS));
    let missing = (points.len() < PRICES_FROM).then_some(TileMissing::Prices);
    PriceTile {
        period: points.first().zip(points.last()).map(|(first, last)| {
            let span = Span {
                from: first.local_date,
                to: last.local_date,
            };
            TilePeriod::new(span, None)
        }),
        currency: found.currency,
        points,
        missing: unless_empty(stops.len(), missing),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuelMonthTile {
    /// The last 12 months: what the mean is about.
    pub period: Option<TilePeriod>,
    pub per_month: Option<Decimal>,
    /// The months the mean is taken over.
    pub months: u32,
    /// The bars of the page, oldest first, from the month of the first stop on and at most
    /// [`MONTH_POINTS`]. The last 12 months touch 13 calendar months; the oldest, of which only the last
    /// days belong to them, has no bar here.
    pub points: Vec<BucketSummary>,
    pub missing: Option<TileMissing>,
}

/// Fuel per month: the last 12 months of [`fuel_cost_stats`].
#[must_use]
pub fn fuel_month_tile<Id: Ord + Clone>(
    stops: &[ConsumptionStop<Id>],
    purchase: Option<FullAtPurchase>,
    clock: impl Into<Clock>,
    currency_decimals: u32,
) -> FuelMonthTile {
    let found = fuel_cost_stats(
        stops,
        purchase,
        Period::Last12Months,
        clock,
        currency_decimals,
    );
    let mut points = found.totals.buckets;
    points.drain(..points.len().saturating_sub(MONTH_POINTS));
    points.retain(|point| {
        !matches!(
            point.bucket.state,
            BucketState::BeforeFirst | BucketState::AfterArchive
        )
    });
    FuelMonthTile {
        period: TilePeriod::of(&found.totals.range),
        per_month: found.per_month,
        months: found.months,
        points,
        missing: unless_empty(
            stops.len(),
            found.per_month.is_none().then_some(TileMissing::Months),
        ),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerTankTile {
    pub period: Option<TilePeriod>,
    pub km: Option<Decimal>,
    /// How many ways between two stops the median is taken over.
    pub count: usize,
    pub missing: Option<TileMissing>,
}

/// The median of the kilometres from one stop to the next: the last 12 months of [`stop_stats`].
#[must_use]
pub fn per_tank_tile<Id: Ord + Clone>(
    stops: &[ConsumptionStop<Id>],
    purchase: Option<FullAtPurchase>,
    today: Date,
) -> PerTankTile {
    let found = stop_stats(stops, purchase, Period::Last12Months, today);
    let missing = if found.totals.summary.stop_count < MEDIANS_FROM_STOPS {
        Some(TileMissing::Stops)
    } else {
        found
            .km_per_tank
            .value
            .is_none()
            .then_some(TileMissing::Readings)
    };
    PerTankTile {
        period: TilePeriod::of(&found.totals.range),
        km: found.km_per_tank.value,
        count: found.km_per_tank.count,
        missing: unless_empty(stops.len(), missing),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YearCompareTile {
    /// The year that holds today, for an archived vehicle its last one; 1 January to 31 December.
    pub period: Option<TilePeriod>,
    /// `cost_vehicle` is the number. It stands also while there is nothing to compare it with.
    pub summary: PeriodSummary,
    /// The year before up to the same day. `None` when the log began after its 1 January: a sum that
    /// misses something is no comparison.
    pub compared: Option<(Span, PeriodSummary)>,
    pub missing: Option<TileMissing>,
}

/// Paid for fuel this year and in the same span of the year before: the running year of [`totals`], as
/// [`fuel_cost_stats`] has it, and by its rule never with a verdict.
#[must_use]
pub fn year_compare_tile<Id: Ord + Clone>(
    stops: &[ConsumptionStop<Id>],
    purchase: Option<FullAtPurchase>,
    clock: impl Into<Clock>,
) -> YearCompareTile {
    let clock = clock.into();
    let found = totals(
        stops,
        purchase,
        Period::Year(clock.last_day().year()),
        clock,
    );
    let range = found.range;
    let compared = range
        .compare
        .filter(|before| range.covers(*before))
        .zip(found.compared);
    YearCompareTile {
        period: TilePeriod::of(&range),
        summary: found.summary,
        missing: unless_empty(
            stops.len(),
            compared.is_none().then_some(TileMissing::YearBefore),
        ),
        compared,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DistanceTile {
    /// `since`: the first reading, when it is later than the first day and its day is known.
    pub period: Option<TilePeriod>,
    pub km: Option<Decimal>,
    /// How many ways from reading to reading it is made of.
    pub way_count: usize,
    pub missing: Option<TileMissing>,
}

/// The kilometres driven: the last 12 months of [`distance_stats`].
#[must_use]
pub fn distance_tile<Id: Ord + Clone>(
    stops: &[ConsumptionStop<Id>],
    purchase: Option<FullAtPurchase>,
    clock: impl Into<Clock>,
) -> DistanceTile {
    let found = distance_stats(stops, purchase, Period::Last12Months, clock);
    let missing = found.driven.km.is_none().then_some(TileMissing::Readings);
    DistanceTile {
        period: found
            .range
            .span
            .map(|span| TilePeriod::new(span, found.first_reading)),
        km: found.driven.km,
        way_count: found.driven.way_count,
        missing: unless_empty(stops.len(), missing),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavingsTile {
    /// The year that holds today, 1 January to 31 December.
    pub period: Option<TilePeriod>,
    /// [`SavingSum::saved`] is the number; 0 in a year without any.
    pub sum: SavingSum,
    /// Only ever [`TileMissing::Savings`]: also without a stop.
    pub missing: Option<TileMissing>,
}

/// Paid less than at the pump this year: the year of [`saving_stats`]. Only for a vehicle that ever had a discount
/// or another amount paid than calculated.
#[must_use]
pub fn savings_tile<Id: Ord + Clone>(
    stops: &[SavingStop<Id>],
    clock: impl Into<Clock>,
) -> SavingsTile {
    let clock = clock.into();
    let found = saving_stats(stops, Period::Year(clock.today.year()), clock);
    SavingsTile {
        period: TilePeriod::of(&found.range),
        sum: found.sum,
        missing: (!found.any).then_some(TileMissing::Savings),
    }
}

/// The two tiles about all costs of the year that holds today.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostTile<Category> {
    pub year: i32,
    /// 1 January to 31 December; `since` counts stops and costs.
    pub period: Option<TilePeriod>,
    /// Nothing but zeros in a year without an entry yet.
    pub sums: CostPeriod<Category>,
    pub driven_km: Option<Decimal>,
    pub per_km: Option<Decimal>,
    /// Of the sum: only ever [`TileMissing::Costs`].
    pub missing: Option<TileMissing>,
    /// Of the cost per km.
    pub per_km_missing: Option<TileMissing>,
}

/// Everything paid this year, and by its kilometres: the year of [`cost_years`]. Only for a vehicle that
/// has a cost besides fuel, in whichever year (one without an amount is one, too): for any other the
/// year is what fuel cost, and the tiles about fuel say that.
#[must_use]
pub fn cost_tile<Id: Ord + Clone, Category: Ord + Copy>(
    stops: &[ConsumptionStop<Id>],
    costs: &[DatedCost<Category>],
    purchase: Option<FullAtPurchase>,
    clock: impl Into<Clock>,
) -> CostTile<Category> {
    let year = clock.into().last_day().year();
    let found = cost_years(stops, costs, purchase)
        .into_iter()
        .find(|found| found.year == year);
    let (sums, driven_km, per_km) = found.map_or_else(
        || (CostPeriod::default(), None, None),
        |found| {
            let driven_km = found.fuel.and_then(|fuel| fuel.driven_km);
            (found.period, driven_km, found.cost_per_km)
        },
    );
    let missing = costs.is_empty().then_some(TileMissing::Costs);
    let first = stops
        .iter()
        .map(|stop| stop.local_date)
        .chain(costs.iter().map(|cost| cost.local_date))
        .min();
    let day = |month, day| Date::from_calendar_date(year, month, day).ok();
    CostTile {
        year,
        period: day(Month::January, 1)
            .zip(day(Month::December, 31))
            .map(|(from, to)| TilePeriod::new(Span { from, to }, first)),
        sums,
        per_km,
        missing,
        per_km_missing: missing.or(match (per_km, driven_km) {
            (Some(_), _) => None,
            (None, None) => Some(TileMissing::Readings),
            (None, Some(_)) => Some(TileMissing::Distance),
        }),
        driven_km,
    }
}
