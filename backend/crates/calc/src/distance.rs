//! The kilometres of a vehicle over a period (architecture section 5, "Statistics").
//!
//! | Rust             | TypeScript    | Does                                                       |
//! |------------------|---------------|------------------------------------------------------------|
//! | `distance_stats` | (server only) | Kilometres per quarter or year, per day, those before them |
//!
//! From reading to reading ([`Way`]), by the same function as the kilometres of
//! [`year_summaries`](crate::year_summaries): the readings of fuel stops, and that of a purchase with a full
//! tank. A way belongs to the period and the bucket in which it ends. So a bucket is a quarter or a year and
//! never a month: *a way over the end of a month lies wholly in the later one, and with two or three
//! stops a month the bars would show when somebody filled up, not how far they drove.*

use rust_decimal::Decimal;
use time::Date;

use crate::{
    consumption::{ConsumptionStop, FullAtPurchase, Way, ways},
    plans::RATE_MIN_DAYS,
    pricing::round_half_away,
    stats::{Bucket, BucketState, Clock, Grain, Period, PeriodRange, Span, stop_dates},
};

/// Decimals of the kilometres per day.
pub const KM_PER_DAY_DECIMALS: u32 = 1;

/// The ways that end in some dates.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Driven {
    pub way_count: usize,
    /// `None` without a way: how far the vehicle went is not known then, which is not "not at all". Its
    /// kilometres are in the way that ends later.
    pub km: Option<Decimal>,
}

impl Driven {
    fn add<Id>(&mut self, way: &Way<'_, Id>) {
        self.way_count += 1;
        self.km = Some(self.km.unwrap_or_default() + way.distance_km);
    }
}

/// A quarter or a year of a period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrivenBucket {
    pub bucket: Bucket,
    pub driven: Driven,
}

/// A way as an entry of a period that is shown way by way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WayEntry<Id> {
    /// `None`: the purchase with a full tank.
    pub start_id: Option<Id>,
    pub end_id: Id,
    pub end_local_date: Date,
    pub distance_km: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DistanceStats<Id> {
    /// The dates of every statistic; cut into quarters where the others have months.
    pub range: PeriodRange,
    pub driven: Driven,
    /// The date of the reading the first way of the period starts from, often before the period. `None`: no
    /// way, or a purchase without a date.
    pub from: Option<Date>,
    /// The date of the reading the last one ends with.
    pub to: Option<Date>,
    /// The kilometres by the days from reading to reading, not by those of the period; `None` below
    /// [`RATE_MIN_DAYS`] days.
    pub km_per_day: Option<Decimal>,
    /// The span to compare with; `None` also when the readings do not go back to its first day, because
    /// its kilometres would miss some.
    pub compared: Option<Driven>,
    pub buckets: Vec<DrivenBucket>,
    /// The ways, oldest first, for a period shown by entries.
    pub entries: Vec<WayEntry<Id>>,
    /// Stops of the period without a reading: their kilometres are in the next way.
    pub without_reading: usize,
    /// The date of the first reading: the kilometres are known from there on. `None` also when that is the reading of a
    /// purchase without a date: they are known from a day nobody entered.
    pub first_reading: Option<Date>,
}

/// How far the vehicle was driven in a period.
#[must_use]
pub fn distance_stats<Id: Ord + Clone>(
    stops: &[ConsumptionStop<Id>],
    purchase: Option<FullAtPurchase>,
    period: Period,
    clock: impl Into<Clock>,
) -> DistanceStats<Id> {
    let range = period.range(clock, stop_dates(stops)).in_quarters();
    let ways = ways(stops, purchase);
    let start_date = |way: &Way<'_, Id>| match way.start {
        Some(stop) => Some(stop.local_date),
        None => purchase.and_then(|purchase| purchase.date),
    };
    // As far as it is dated.
    let dated_from = ways
        .first()
        .and_then(start_date)
        .into_iter()
        .chain(
            stops
                .iter()
                .filter(|stop| stop.odometer_km.is_some())
                .map(|stop| stop.local_date),
        )
        .min();

    let inside = |span: Option<Span>, date: Date| span.is_some_and(|span| span.contains(date));
    let mut driven = Driven::default();
    let mut compared = Driven::default();
    let mut buckets: Vec<DrivenBucket> = range
        .buckets()
        .into_iter()
        .map(|bucket| DrivenBucket {
            bucket,
            driven: Driven::default(),
        })
        .collect();
    let mut entries = Vec::new();
    let (mut from, mut to) = (None, None);
    // The ways of which both days are known, for the kilometres per day.
    let (mut days, mut dated_km) = (0, Decimal::ZERO);
    for way in &ways {
        let end = way.end.local_date;
        if inside(range.compare, end) {
            compared.add(way);
        }
        if !inside(range.span, end) {
            continue;
        }
        let start = start_date(way);
        if driven.way_count == 0 {
            from = start;
        }
        to = Some(end);
        driven.add(way);
        if let Some(start) = start {
            days += (end - start).whole_days();
            dated_km += way.distance_km;
        }
        if let Some(found) = range.bucket_of(end).and_then(|at| buckets.get_mut(at)) {
            found.driven.add(way);
            if found.bucket.state == BucketState::Ahead {
                found.bucket.state = BucketState::Running;
            }
        }
        if range.grain == Grain::Entries {
            entries.push(WayEntry {
                start_id: way.start.map(|stop| stop.id.clone()),
                end_id: way.end.id.clone(),
                end_local_date: end,
                distance_km: way.distance_km,
            });
        }
    }
    DistanceStats {
        driven,
        from,
        to,
        km_per_day: (days >= RATE_MIN_DAYS)
            .then(|| round_half_away(dated_km / Decimal::from(days), KM_PER_DAY_DECIMALS)),
        compared: range
            .compare
            .filter(|before| dated_from.is_some_and(|first| first <= before.from))
            .map(|_| compared)
            .filter(|compared| compared.km.is_some()),
        buckets,
        entries,
        without_reading: stops
            .iter()
            .filter(|stop| stop.odometer_km.is_none() && inside(range.span, stop.local_date))
            .count(),
        first_reading: dated_from
            .filter(|_| ways.first().is_none_or(|way| start_date(way).is_some())),
        range,
    }
}
