//! The history behind each number of the overview (architecture section 5, "Statistics").
//!
//! | Rust                | TypeScript    | Does                                                           |
//! |---------------------|---------------|----------------------------------------------------------------|
//! | `Period::range`     | (server only) | The dates of a period, the span to compare with, its buckets   |
//! | `totals`            | (server only) | The period, the span before and every bucket as a summary      |
//! | `consumption_stats` | (server only) | Stretches as points, the line through three, halves of a year  |
//! | `fuel_cost_stats`   | (server only) | Paid per bucket, the mean per month, fuel per 100 km           |
//! | `price_stats`       | (server only) | Pump and paid price per stop, lowest and highest, what is left out |
//! | `stop_stats`        | (server only) | Stops per bucket, medians of days, litres and km per tank      |
//! | `compare`           | (server only) | Whether two means may be compared in words, and how            |
//!
//! Nothing here adds a rule for a number that exists: totals and means are those of
//! [`period_summary`](crate::period_summary), summed by the same code, for the span and for each
//! bucket. The day comes in as a [`Clock`]: the user's local date, and when the vehicle was archived. Stops
//! come in any order. Every function sorts at most a few times and then walks the stops once: n log n.
//!
//! Sums are exact; values per 100 km and prices are rounded once, as elsewhere in the crate. A
//! median is exact (a value, or the half between two).

use std::cmp::Ordering;

use rust_decimal::Decimal;
use time::{Date, Month, OffsetDateTime};

use crate::{
    consumption::{
        ConsumptionStop, FullAtPurchase, PeriodSummary, Segment, order_of, per_100_km, segments,
        sort_stops, start_reading, summary_in,
    },
    plans::add_months,
    pricing::{PRICE_PER_L_DECIMALS, price_per_l, round_half_away},
};

/// A comparison in words needs this many measured stretches on each side ...
pub const COMPARE_FROM_SEGMENTS: usize = 3;
/// ... this many kilometres on each side ...
pub const COMPARE_FROM_KM: Decimal = Decimal::ONE_THOUSAND;
/// ... and a difference of at least this many percent of the earlier value.
pub const COMPARE_FROM_PERCENT: Decimal = Decimal::from_parts(3, 0, 0, false, 0);
/// The line of a chart is the mean of this many stretches. *Why: the pump's cut-off differs by 1 to 2
/// litres, which is 1 L/100 km on a short stretch.*
pub const LINE_SEGMENTS: usize = 3;
/// The mean of a half of the year needs this many stretches.
pub const HALF_YEAR_FROM_SEGMENTS: usize = 3;
/// The lowest and the highest of something need this many values: one alone is both.
pub const EXTREMES_FROM: usize = 2;
/// The mean per month needs this many months.
pub const PER_MONTH_FROM_MONTHS: u32 = 3;
/// The medians of the stops need this many stops in the period.
pub const MEDIANS_FROM_STOPS: usize = 3;
/// "All" shows years from this many calendar years on, months before.
pub const YEARS_FROM_YEARS: i32 = 3;

/// The day a statistic is asked on. A plain date is that of a vehicle in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    /// The user's local date.
    pub today: Date,
    /// The day the vehicle was sold or scrapped; `None`: in use.
    pub archived_on: Option<Date>,
}

impl From<Date> for Clock {
    fn from(today: Date) -> Self {
        Self {
            today,
            archived_on: None,
        }
    }
}

impl Clock {
    /// The last day that belongs to the vehicle's log: today, for an archived vehicle the day of the
    /// archive; the last stop when that is dated later.
    fn log_end(self, stops: Option<Span>) -> Date {
        let end = self.last_day();
        stops.map_or(end, |stops| stops.to.max(end))
    }

    /// Today, for an archived vehicle the day of the archive.
    #[must_use]
    pub fn last_day(self) -> Date {
        self.archived_on.map_or(self.today, |on| on.min(self.today))
    }
}

/// What a statistic can be asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    /// From the same day three months ago to today.
    Last3Months,
    /// From the same day a year ago to today: the span of the overview's averages.
    Last12Months,
    /// A calendar year, 1 January to 31 December.
    Year(i32),
    /// From the first stop on.
    All,
}

/// Local dates, both included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub from: Date,
    pub to: Date,
}

impl Span {
    #[must_use]
    pub fn contains(self, date: Date) -> bool {
        self.from <= date && date <= self.to
    }
}

/// How a period is cut into parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grain {
    /// No buckets: each stop, each stretch is shown by itself.
    Entries,
    Months,
    /// Only [`PeriodRange::in_quarters`].
    Quarters,
    Years,
}

/// A period on a given day, for a vehicle whose stops lie in `stops`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeriodRange {
    pub period: Period,
    pub clock: Clock,
    /// The dates of the vehicle's first and last stop; `None` without a stop.
    pub stops: Option<Span>,
    /// `None`: "all" without a stop, or a year that no date has.
    pub span: Option<Span>,
    /// The span to compare with: the 12 months before, the same span a year earlier, or none.
    pub compare: Option<Span>,
    /// The calendar year that holds `today`: its numbers are "so far", and `compare` ends on the
    /// same day of the year before. A period that ends today by its meaning is not running, nor is the
    /// year of an archived vehicle: nothing more comes.
    pub running: bool,
    pub grain: Grain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BucketKey {
    Month {
        year: i32,
        month: Month,
    },
    /// 1 to 4.
    Quarter {
        year: i32,
        quarter: u8,
    },
    Year(i32),
}

/// Where a bucket lies. Decided in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BucketState {
    /// The whole month or year is before the vehicle's first stop (or there is none): nothing was
    /// logged then, which is not the same as nothing paid.
    BeforeFirst,
    /// It begins after the day the vehicle was archived (or after the last stop, when that is later).
    AfterArchive,
    /// It begins after `today` and has no stop.
    Ahead,
    /// It holds `today` and does not end with it: "so far". Also one that begins after `today` and has a
    /// stop already (dated ahead, or the device's clock is behind): its numbers are in the total.
    Running,
    Over,
}

/// A month, a quarter or a year of a period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bucket {
    pub key: BucketKey,
    /// The dates of it that lie in the period. The first month of the last 12 months is cut at the
    /// period's first day, the last one at today.
    pub from: Date,
    pub to: Date,
    pub state: BucketState,
}

/// The day `months` before `date`, or the last day of that month when it is shorter (31 May: 28 or
/// 29 February; 29 February: 28 February a year before).
fn months_before(date: Date, months: i32) -> Date {
    add_months(date, -months, date.day()).unwrap_or(date)
}

/// The same day a year earlier; 28 February for a leap day.
#[must_use]
pub fn year_before(date: Date) -> Date {
    months_before(date, 12)
}

/// From the same day `months` earlier up to `to`, both included: the one rule for "the last
/// 12 months" and "the last 3 months".
#[must_use]
pub fn months_until(to: Date, months: i32) -> Span {
    Span {
        from: months_before(to, months),
        to,
    }
}

fn year_span(year: i32) -> Option<Span> {
    Some(Span {
        from: Date::from_calendar_date(year, Month::January, 1).ok()?,
        to: Date::from_calendar_date(year, Month::December, 31).ok()?,
    })
}

/// Months since the year 0, to count and to number them.
fn month_no(date: Date) -> i32 {
    date.year() * 12 + i32::from(u8::from(date.month())) - 1
}

fn month_span(no: i32) -> Option<(BucketKey, Span)> {
    let year = no.div_euclid(12);
    let month = Month::try_from(u8::try_from(no.rem_euclid(12) + 1).ok()?).ok()?;
    let span = Span {
        from: Date::from_calendar_date(year, month, 1).ok()?,
        to: Date::from_calendar_date(year, month, month.length(year)).ok()?,
    };
    Some((BucketKey::Month { year, month }, span))
}

fn quarter_span(no: i32) -> Option<(BucketKey, Span)> {
    let key = BucketKey::Quarter {
        year: no.div_euclid(4),
        quarter: u8::try_from(no.rem_euclid(4) + 1).ok()?,
    };
    let span = Span {
        from: month_span(no * 3)?.1.from,
        to: month_span(no * 3 + 2)?.1.to,
    };
    Some((key, span))
}

/// The dates of the first and the last stop.
#[must_use]
pub fn stop_dates<Id>(stops: &[ConsumptionStop<Id>]) -> Option<Span> {
    dates(stops.iter().map(|stop| stop.local_date))
}

pub(crate) fn dates(mut all: impl Iterator<Item = Date>) -> Option<Span> {
    let first = all.next()?;
    Some(all.fold(
        Span {
            from: first,
            to: first,
        },
        |span, date| Span {
            from: span.from.min(date),
            to: span.to.max(date),
        },
    ))
}

impl Period {
    /// The period on the day of `clock`. `stops`: [`stop_dates`] of the vehicle.
    ///
    /// - The last 3 and 12 months end today and begin on the same day of the month, both included
    ///   (as the overview's averages do), so the last 12 months touch 13 calendar months. They leave
    ///   out a stop dated after today.
    /// - The 12 months are compared with the 12 months that end the day before they begin. The
    ///   3 months and a running year are compared with the same period as it was on the same day a
    ///   year before, a year that is over (or still to come) with the whole year before.
    /// - "All" runs from the first stop to today, or to the last stop when that is dated later.
    /// - For an archived vehicle the last 3 and 12 months still end today, so they are the spans of the
    ///   overview; "all" ends with the archive, and its last year is over, not running. The year of
    ///   the archive is compared up to the same day a year before: half a year does not stand beside a
    ///   whole one.
    #[must_use]
    pub fn range(self, clock: impl Into<Clock>, stops: Option<Span>) -> PeriodRange {
        let clock = clock.into();
        let today = clock.today;
        let (span, compare, running) = match self {
            Self::Last3Months => (
                Some(months_until(today, 3)),
                Some(months_until(year_before(today), 3)),
                false,
            ),
            Self::Last12Months => {
                let span = months_until(today, 12);
                let before = span.from.previous_day().map(|to| months_until(to, 12));
                (Some(span), before, false)
            }
            Self::Year(year) => {
                let running = today.year() == year && clock.archived_on.is_none();
                // The day up to which this year has numbers, when that is not its last one.
                let log_end = clock.log_end(stops);
                let until = if running {
                    Some(today)
                } else {
                    clock
                        .archived_on
                        .map(|_| log_end)
                        .filter(|end| end.year() == year)
                };
                let before = year.checked_sub(1).and_then(year_span).map(|before| Span {
                    from: before.from,
                    to: until.map_or(before.to, year_before),
                });
                let span = year_span(year);
                (span, span.and(before), span.is_some() && running)
            }
            Self::All => (
                stops.map(|stops| Span {
                    from: stops.from,
                    to: clock.log_end(Some(stops)),
                }),
                None,
                false,
            ),
        };
        let grain = match self {
            Self::Last3Months => Grain::Entries,
            Self::Last12Months | Self::Year(_) => Grain::Months,
            Self::All => match span {
                Some(span) if span.to.year() - span.from.year() + 1 >= YEARS_FROM_YEARS => {
                    Grain::Years
                }
                _ => Grain::Months,
            },
        };
        PeriodRange {
            period: self,
            clock,
            stops,
            span,
            compare,
            running,
            grain,
        }
    }
}

impl PeriodRange {
    /// The same dates, cut into quarters where they would be into months.
    #[must_use]
    pub fn in_quarters(self) -> Self {
        Self {
            grain: match self.grain {
                Grain::Months => Grain::Quarters,
                other => other,
            },
            ..self
        }
    }

    /// Whether the vehicle's log had begun by the end of `span`. Before that nothing was logged, which
    /// is not the same as nothing paid: such a span has its dates and no number.
    #[must_use]
    pub fn is_logged(&self, span: Span) -> bool {
        self.stops.is_some_and(|stops| stops.from <= span.to)
    }

    /// Whether the log goes back to the first day of `span`: a sum over it misses nothing.
    #[must_use]
    pub fn covers(&self, span: Span) -> bool {
        self.stops.is_some_and(|stops| stops.from <= span.from)
    }

    /// The number of the bucket that holds `date`: a month, a quarter or a year.
    fn slot(&self, date: Date) -> i32 {
        match self.grain {
            Grain::Entries => 0,
            Grain::Months => month_no(date),
            Grain::Quarters => month_no(date).div_euclid(3),
            Grain::Years => date.year(),
        }
    }

    /// Which of [`PeriodRange::buckets`] holds `date`.
    pub(crate) fn bucket_of(&self, date: Date) -> Option<usize> {
        let span = self.span.filter(|span| span.contains(date))?;
        usize::try_from(self.slot(date) - self.slot(span.from)).ok()
    }

    /// Every month, quarter or year the period touches, oldest first, also those without a stop: a year always
    /// has its twelve months. None for single entries.
    #[must_use]
    pub fn buckets(&self) -> Vec<Bucket> {
        let Some(span) = self.span.filter(|_| self.grain != Grain::Entries) else {
            return Vec::new();
        };
        let today = self.clock.today;
        let log_end = self.clock.log_end(self.stops);
        (self.slot(span.from)..=self.slot(span.to))
            .filter_map(|slot| {
                let (key, whole) = match self.grain {
                    Grain::Years => (BucketKey::Year(slot), year_span(slot)?),
                    Grain::Quarters => quarter_span(slot)?,
                    _ => month_span(slot)?,
                };
                let state = if !self.is_logged(whole) {
                    BucketState::BeforeFirst
                } else if self.clock.archived_on.is_some() {
                    if whole.from > log_end {
                        BucketState::AfterArchive
                    } else {
                        BucketState::Over
                    }
                } else if whole.from > today {
                    BucketState::Ahead
                } else if whole.to > today {
                    BucketState::Running
                } else {
                    BucketState::Over
                };
                Some(Bucket {
                    key,
                    from: whole.from.max(span.from),
                    to: whole.to.min(span.to),
                    state,
                })
            })
            .collect()
    }

    /// The calendar months that count for a mean per month: from the vehicle's first stop (not before
    /// the period) to the period's end (not after today or the day of the archive, unless a stop is dated
    /// later). A month that has begun counts as one, the running one too. The last 3 and 12 months never count more
    /// than 3 and 12: the cut months at their two ends make one together.
    #[must_use]
    pub fn months(&self) -> u32 {
        let (Some(span), Some(stops)) = (self.span, self.stops) else {
            return 0;
        };
        let start = span.from.max(stops.from);
        let end = span.to.min(self.clock.log_end(self.stops));
        if start > end {
            return 0;
        }
        let touched = u32::try_from(month_no(end) - month_no(start) + 1).unwrap_or(0);
        match self.period {
            Period::Last3Months => touched.min(3),
            Period::Last12Months => touched.min(12),
            Period::Year(_) | Period::All => touched,
        }
    }
}

/// A bucket with its totals, by the rules of [`PeriodSummary`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BucketSummary {
    pub bucket: Bucket,
    /// A stop counts where its date lies, a stretch where it ends. Without a stop: zero money and
    /// no consumption (a gap in a line, not zero).
    pub summary: PeriodSummary,
}

/// What every statistic starts from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Totals {
    pub range: PeriodRange,
    /// [`period_summary`](crate::period_summary) of the period.
    pub summary: PeriodSummary,
    /// The same of the span to compare with; `None` when the period has none.
    pub compared: Option<PeriodSummary>,
    /// One per bucket of [`PeriodRange::buckets`]. Together they hold what `summary` holds.
    pub buckets: Vec<BucketSummary>,
}

/// The period, the span before it and its buckets as summaries.
#[must_use]
pub fn totals<Id: Ord + Clone>(
    stops: &[ConsumptionStop<Id>],
    purchase: Option<FullAtPurchase>,
    period: Period,
    clock: impl Into<Clock>,
) -> Totals {
    totals_of(stops, &segments(stops, purchase), period, clock.into())
}

fn totals_of<Id>(
    stops: &[ConsumptionStop<Id>],
    segments: &[Segment<Id>],
    period: Period,
    clock: Clock,
) -> Totals {
    let range = period.range(clock, stop_dates(stops));
    let over = |span: Span| summary_in(stops, segments, Some(span.from), Some(span.to));
    let mut sums: Vec<PeriodSummary> = Vec::new();
    let buckets = range.buckets();
    sums.resize_with(buckets.len(), PeriodSummary::default);
    for stop in stops {
        if let Some(sum) = range
            .bucket_of(stop.local_date)
            .and_then(|at| sums.get_mut(at))
        {
            sum.add_stop(stop);
        }
    }
    for segment in segments {
        if let Some(sum) = range
            .bucket_of(segment.end_local_date)
            .and_then(|at| sums.get_mut(at))
        {
            sum.add_segment(segment);
        }
    }
    Totals {
        range,
        summary: range.span.map_or_default(over),
        compared: range.compare.map(over),
        buckets: buckets
            .into_iter()
            .zip(sums)
            .map(|(mut bucket, summary)| {
                if bucket.state == BucketState::Ahead && summary.stop_count > 0 {
                    bucket.state = BucketState::Running;
                }
                BucketSummary {
                    bucket,
                    summary: summary.finish(),
                }
            })
            .collect(),
    }
}

/// One side of a comparison: an amount (litres, money) over measured stretches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Measured {
    pub segment_count: usize,
    pub distance_km: Decimal,
    pub amount: Decimal,
}

impl Measured {
    /// For the consumption.
    #[must_use]
    pub fn litres(summary: &PeriodSummary) -> Self {
        Self {
            segment_count: summary.segment_count,
            distance_km: summary.distance_km,
            amount: summary.segment_volume_l,
        }
    }

    /// For the fuel per 100 km.
    #[must_use]
    pub fn cost(summary: &PeriodSummary) -> Self {
        Self {
            segment_count: summary.segment_count,
            distance_km: summary.distance_km,
            amount: summary.segment_cost_vehicle,
        }
    }

    fn is_enough(self) -> bool {
        self.segment_count >= COMPARE_FROM_SEGMENTS && self.distance_km >= COMPARE_FROM_KM
    }
}

/// What may be said about two means. Never a text: the page words it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comparison {
    /// One side has fewer than 3 stretches or 1,000 km: both numbers, no verdict.
    TooLittle,
    /// They differ by less than 3 %: both numbers, no verdict.
    Same,
    /// Now less per kilometre than before.
    Less,
    /// Now more.
    More,
}

/// Compares the amounts per kilometre of two spans. The 3 % are of the earlier value, taken from the exact
/// sums and not from the rounded values per 100 km.
#[must_use]
pub fn compare(now: Measured, before: Measured) -> Comparison {
    if !now.is_enough() || !before.is_enough() {
        return Comparison::TooLittle;
    }
    // now/km - before/km against 3 % of before/km, without a division.
    let ours = now.amount * before.distance_km;
    let theirs = before.amount * now.distance_km;
    // Equal is said by itself: 3 % of nothing is nothing, and no difference is below that.
    if ours == theirs
        || (ours - theirs).abs() * Decimal::ONE_HUNDRED < COMPARE_FROM_PERCENT * theirs.abs()
    {
        Comparison::Same
    } else if ours < theirs {
        Comparison::Less
    } else {
        Comparison::More
    }
}

/// A measured stretch as a point of the chart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StretchPoint<Id> {
    /// `None`: the purchase with a full tank.
    pub start_id: Option<Id>,
    pub end_id: Id,
    /// Where the point stands, and what decides its bucket.
    pub end_local_date: Date,
    pub distance_km: Decimal,
    pub volume_l: Decimal,
    /// 2 decimals.
    pub l_per_100km: Decimal,
    /// The line: litres by kilometres of this stretch and the two measured ones before it, also when
    /// they end before the period. `None` for the vehicle's first two measured stretches.
    pub line_l_per_100km: Option<Decimal>,
}

/// Why a stretch between two full tanks has no consumption.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotMeasured {
    /// A stop in it says that a stop before it is missing: litres are missing.
    MissedStop,
    /// Both readings are the same (or the later one is lower): nothing was driven.
    NoDistance,
}

/// A stretch that ends in the period and does not count for the consumption. Its money counts, and
/// its kilometres were driven.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoidStretch<Id> {
    pub end_id: Id,
    pub end_local_date: Date,
    pub distance_km: Decimal,
    pub why: NotMeasured,
}

/// The stretches of the period that end from April to September, or from October to March.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HalfYear {
    pub segment_count: usize,
    pub distance_km: Decimal,
    pub volume_l: Decimal,
    /// `None` below [`HALF_YEAR_FROM_SEGMENTS`] stretches.
    pub l_per_100km: Option<Decimal>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsumptionStats<Id> {
    /// `summary.l_per_100km` is the number, with `segment_count` and `distance_km` as its base.
    pub totals: Totals,
    /// Against the span before; `None` when the period has none.
    pub comparison: Option<Comparison>,
    /// The measured stretches that end in the period, oldest first.
    pub points: Vec<StretchPoint<Id>>,
    /// Places in `points`, by the exact litres per kilometre; of equal ones the newest. `None`
    /// below [`EXTREMES_FROM`] points.
    pub lowest: Option<usize>,
    pub highest: Option<usize>,
    pub summer: HalfYear,
    pub winter: HalfYear,
    /// The stretches that end in the period and do not count, oldest first.
    pub void: Vec<VoidStretch<Id>>,
    /// Stops of the period whose litres belong to no stretch because no measuring point lies before
    /// them: everything up to and including the first full tank with a reading.
    pub before_first: usize,
    /// Stops of the period after the last full tank with a reading: they count once the next one
    /// closes their stretch.
    pub open: usize,
}

/// `a` by `b`, both as amount and distance, by the exact value per kilometre.
fn per_km_order(a: (Decimal, Decimal), b: (Decimal, Decimal)) -> Ordering {
    (a.0 * b.1).cmp(&(b.0 * a.1))
}

/// The newest of the smallest (`wanted` `Less`) or greatest of `values`, as its place. A `None` among
/// them is no value.
fn extreme<T>(
    values: impl Iterator<Item = Option<T>>,
    wanted: Ordering,
    order: impl Fn(&T, &T) -> Ordering,
) -> Option<usize> {
    let mut count = 0;
    let mut found: Option<(usize, T)> = None;
    for (at, value) in values.enumerate() {
        let Some(value) = value else { continue };
        count += 1;
        if found.as_ref().is_none_or(|(_, best)| {
            let against = order(&value, best);
            against == wanted || against == Ordering::Equal
        }) {
            found = Some((at, value));
        }
    }
    found.filter(|_| count >= EXTREMES_FROM).map(|(at, _)| at)
}

/// How many stops of `span` lie before the first measuring point (it included), and after the
/// last one.
fn outside_stretches<Id: Ord>(
    stops: &[ConsumptionStop<Id>],
    purchase: Option<FullAtPurchase>,
    span: Span,
) -> (usize, usize) {
    let sorted = sort_stops(stops);
    let last_anchor = sorted.iter().rposition(|stop| stop.is_anchor());
    let mut started = start_reading(purchase, stops).is_some();
    let (mut before, mut open) = (0, 0);
    for (at, stop) in sorted.iter().enumerate() {
        let inside = span.contains(stop.local_date);
        if !started {
            before += usize::from(inside);
            started = stop.is_anchor();
        } else if inside && last_anchor.is_none_or(|last| at > last) {
            open += 1;
        }
    }
    (before, open)
}

/// The consumption of a period: what the vehicle uses, and how that went.
#[must_use]
pub fn consumption_stats<Id: Ord + Clone>(
    stops: &[ConsumptionStop<Id>],
    purchase: Option<FullAtPurchase>,
    period: Period,
    clock: impl Into<Clock>,
) -> ConsumptionStats<Id> {
    let segments = segments(stops, purchase);
    let totals = totals_of(stops, &segments, period, clock.into());
    let span = totals.range.span;
    let inside = |date: Date| span.is_some_and(|span| span.contains(date));

    let mut points = Vec::new();
    let mut void = Vec::new();
    let (mut summer, mut winter) = (HalfYear::default(), HalfYear::default());
    // The measured stretches so far, for the line: distance and litres.
    let mut measured: Vec<(Decimal, Decimal)> = Vec::new();
    for segment in &segments {
        let Some(l_per_100km) = segment.l_per_100km() else {
            if inside(segment.end_local_date) {
                void.push(VoidStretch {
                    end_id: segment.end_id.clone(),
                    end_local_date: segment.end_local_date,
                    distance_km: segment.distance_km,
                    why: if segment.distance_km <= Decimal::ZERO {
                        NotMeasured::NoDistance
                    } else {
                        NotMeasured::MissedStop
                    },
                });
            }
            continue;
        };
        measured.push((segment.distance_km, segment.volume_l));
        if !inside(segment.end_local_date) {
            continue;
        }
        let line = measured.len().checked_sub(LINE_SEGMENTS).and_then(|from| {
            let (km, litres) = measured[from..]
                .iter()
                .fold((Decimal::ZERO, Decimal::ZERO), |sum, part| {
                    (sum.0 + part.0, sum.1 + part.1)
                });
            per_100_km(litres, km)
        });
        let half = match segment.end_local_date.month() {
            Month::April
            | Month::May
            | Month::June
            | Month::July
            | Month::August
            | Month::September => &mut summer,
            _ => &mut winter,
        };
        half.segment_count += 1;
        half.distance_km += segment.distance_km;
        half.volume_l += segment.volume_l;
        points.push(StretchPoint {
            start_id: segment.start_id.clone(),
            end_id: segment.end_id.clone(),
            end_local_date: segment.end_local_date,
            distance_km: segment.distance_km,
            volume_l: segment.volume_l,
            l_per_100km,
            line_l_per_100km: line,
        });
    }
    for half in [&mut summer, &mut winter] {
        if half.segment_count >= HALF_YEAR_FROM_SEGMENTS {
            half.l_per_100km = per_100_km(half.volume_l, half.distance_km);
        }
    }
    let least_or_most = |wanted| {
        let values = points
            .iter()
            .map(|point| Some((point.volume_l, point.distance_km)));
        extreme(values, wanted, |a, b| per_km_order(*a, *b))
    };
    let (before_first, open) = span.map_or((0, 0), |span| outside_stretches(stops, purchase, span));
    ConsumptionStats {
        comparison: totals
            .compared
            .as_ref()
            .map(|before| compare(Measured::litres(&totals.summary), Measured::litres(before))),
        lowest: least_or_most(Ordering::Less),
        highest: least_or_most(Ordering::Greater),
        totals,
        points,
        summer,
        winter,
        void,
        before_first,
        open,
    }
}

/// A stop as an entry of a period that is shown stop by stop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopEntry<Id> {
    pub id: Id,
    pub local_date: Date,
    pub volume_l: Decimal,
    /// Amount paid, in the vehicle's currency.
    pub paid_vehicle: Decimal,
}

/// The stops of the period, oldest first, when it is shown by entries ([`Grain::Entries`]); none
/// otherwise, where the buckets say it.
fn entries<Id: Ord + Clone>(
    stops: &[ConsumptionStop<Id>],
    range: &PeriodRange,
) -> Vec<StopEntry<Id>> {
    let Some(span) = range.span.filter(|_| range.grain == Grain::Entries) else {
        return Vec::new();
    };
    sort_stops(stops)
        .into_iter()
        .filter(|stop| span.contains(stop.local_date))
        .map(|stop| StopEntry {
            id: stop.id.clone(),
            local_date: stop.local_date,
            volume_l: stop.volume_l,
            paid_vehicle: stop.paid_total_vehicle,
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuelCostStats<Id> {
    /// `summary.cost_vehicle` is what was paid, `summary.cost_per_100km` the fuel per 100 km with
    /// `segment_count` and `distance_km` as its base. `compared` holds the same for the span before:
    /// two amounts side by side, never a verdict about money.
    pub totals: Totals,
    /// The fuel per 100 km against the span before; `None` when the period has none.
    pub per_100km: Option<Comparison>,
    /// [`PeriodRange::months`]: the months the mean is taken over.
    pub months: u32,
    /// Paid by `months`, in the currency's decimals; `None` below [`PER_MONTH_FROM_MONTHS`] months.
    pub per_month: Option<Decimal>,
    /// The stops, for a period shown by entries.
    pub entries: Vec<StopEntry<Id>>,
}

/// What fuel cost in a period. `currency_decimals`: those of the vehicle's currency, for the mean
/// per month.
#[must_use]
pub fn fuel_cost_stats<Id: Ord + Clone>(
    stops: &[ConsumptionStop<Id>],
    purchase: Option<FullAtPurchase>,
    period: Period,
    clock: impl Into<Clock>,
    currency_decimals: u32,
) -> FuelCostStats<Id> {
    let totals = totals(stops, purchase, period, clock);
    let months = totals.range.months();
    FuelCostStats {
        per_100km: totals
            .compared
            .as_ref()
            .map(|before| compare(Measured::cost(&totals.summary), Measured::cost(before))),
        months,
        per_month: (months >= PER_MONTH_FROM_MONTHS).then(|| {
            round_half_away(
                totals.summary.cost_vehicle / Decimal::from(months),
                currency_decimals,
            )
        }),
        entries: entries(stops, &totals.range),
        totals,
    }
}

/// The middle of some values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Median {
    /// How many values there are: the base.
    pub count: usize,
    /// The middle one, or the half between the two in the middle (exact). `None` without a value,
    /// and while the period has fewer than [`MEDIANS_FROM_STOPS`] stops.
    pub value: Option<Decimal>,
}

fn median(mut values: Vec<Decimal>, shown: bool) -> Median {
    values.sort_unstable();
    let middle = values.len() / 2;
    let value = match values.get(middle) {
        Some(upper) if shown => Some(if values.len() % 2 == 1 {
            *upper
        } else {
            ((values[middle - 1] + *upper) / Decimal::TWO).normalize()
        }),
        _ => None,
    };
    Median {
        count: values.len(),
        value,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopStats<Id> {
    /// `summary.stop_count` and the `stop_count` of each bucket.
    pub totals: Totals,
    /// Days from one stop to the next, by their dates; two stops on a day are 0 days apart.
    pub days_between: Median,
    /// Litres of every stop of the period, partial fills too.
    pub litres_per_stop: Median,
    /// Kilometres from one stop to the next where both have a reading and something was driven. It
    /// says how the person fills up, not how far a tank reaches.
    pub km_per_tank: Median,
    /// Stops of the period marked "a stop before this one is missing": the way to them is not from
    /// one stop to the next, so it counts for neither days nor kilometres.
    pub after_missing: usize,
    /// The stops, for a period shown by entries.
    pub entries: Vec<StopEntry<Id>>,
}

/// How often the vehicle is fuelled and how far it goes between. The way between two stops belongs
/// to the period that holds the later one, like a stretch.
#[must_use]
pub fn stop_stats<Id: Ord + Clone>(
    stops: &[ConsumptionStop<Id>],
    purchase: Option<FullAtPurchase>,
    period: Period,
    clock: impl Into<Clock>,
) -> StopStats<Id> {
    let totals = totals(stops, purchase, period, clock);
    let (mut days, mut litres, mut km) = (Vec::new(), Vec::new(), Vec::new());
    let mut after_missing = 0;
    let mut before: Option<&ConsumptionStop<Id>> = None;
    for stop in sort_stops(stops) {
        let earlier = before.replace(stop);
        if !totals
            .range
            .span
            .is_some_and(|span| span.contains(stop.local_date))
        {
            continue;
        }
        litres.push(stop.volume_l);
        if stop.missed_previous {
            after_missing += 1;
            continue;
        }
        let Some(earlier) = earlier else { continue };
        let apart = (stop.local_date - earlier.local_date).whole_days().max(0);
        days.push(Decimal::from(apart));
        if let (Some(from), Some(to)) = (earlier.odometer_km, stop.odometer_km)
            && to > from
        {
            km.push(to - from);
        }
    }
    let shown = totals.summary.stop_count >= MEDIANS_FROM_STOPS;
    StopStats {
        days_between: median(days, shown),
        litres_per_stop: median(litres, shown),
        km_per_tank: median(km, shown),
        after_missing,
        entries: entries(stops, &totals.range),
        totals,
    }
}

/// What the prices need of a fuel stop. `Currency` and `Fuel` are only compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceStop<Id, Currency, Fuel> {
    pub id: Id,
    pub occurred_at: OffsetDateTime,
    pub local_date: Date,
    /// Only for the order of stops at the same instant.
    pub odometer_km: Option<Decimal>,
    /// Of the stop, not of the vehicle.
    pub currency: Currency,
    /// What was filled up: that of the vehicle for a stop that names none.
    pub fuel: Fuel,
    /// At the pump, in the stop's currency; 0: the fuel was free.
    pub pump_price_per_l: Decimal,
    /// In the stop's currency.
    pub paid_total: Decimal,
    /// Positive, as checked when the stop is written.
    pub volume_l: Decimal,
}

/// A stop in the two lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PricePoint<Id> {
    pub id: Id,
    pub local_date: Date,
    /// 3 decimals.
    pub pump_price_per_l: Decimal,
    /// Paid by litres, 3 decimals: what a stop shows as its price paid. `None`: nothing was paid (a
    /// voucher for the whole amount), so there is no price paid, but one at the pump.
    pub paid_price_per_l: Option<Decimal>,
}

/// Stops of the period that are not in the lines, each counted once, by the first reason that fits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PriceLeftOut {
    /// Free fuel says nothing about prices.
    pub free: usize,
    /// Another currency than the line's.
    pub other_currency: usize,
    /// Another fuel than the line's.
    pub other_fuel: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceStats<Id, Currency, Fuel> {
    pub range: PeriodRange,
    /// The currency of the lines: that of the period's last stop that was not free. `None`: there
    /// is none.
    pub currency: Option<Currency>,
    /// Its fuel; `None` as for the currency.
    pub fuel: Option<Fuel>,
    /// Oldest first.
    pub points: Vec<PricePoint<Id>>,
    /// Places in `points`; of equal prices the newest. `None` below [`EXTREMES_FROM`] prices of
    /// this kind.
    pub lowest_pump: Option<usize>,
    pub highest_pump: Option<usize>,
    pub lowest_paid: Option<usize>,
    pub highest_paid: Option<usize>,
    pub left_out: PriceLeftOut,
}

/// The price per litre over a period, stop by stop whatever the period: a mean per month would be a
/// price nobody saw.
///
/// The lines are in the currency and of the fuel of the period's last stop that was not free.
///
/// # Panics
/// If a stop's `volume_l` is zero (it is checked when a stop is written).
#[must_use]
pub fn price_stats<Id: Ord + Clone, Currency: Eq + Clone, Fuel: Eq + Clone>(
    stops: &[PriceStop<Id, Currency, Fuel>],
    period: Period,
    clock: impl Into<Clock>,
) -> PriceStats<Id, Currency, Fuel> {
    let range = period.range(clock, dates(stops.iter().map(|stop| stop.local_date)));
    let mut inside: Vec<&PriceStop<Id, Currency, Fuel>> = stops
        .iter()
        .filter(|stop| {
            range
                .span
                .is_some_and(|span| span.contains(stop.local_date))
        })
        .collect();
    inside.sort_by(|a, b| {
        order_of(
            (a.occurred_at, a.odometer_km, &a.id),
            (b.occurred_at, b.odometer_km, &b.id),
        )
    });
    let last = inside.iter().rfind(|stop| !stop.pump_price_per_l.is_zero());
    let mut left_out = PriceLeftOut::default();
    let mut points = Vec::new();
    for stop in &inside {
        if stop.pump_price_per_l.is_zero() {
            left_out.free += 1;
        } else if last.is_some_and(|last| last.currency != stop.currency) {
            left_out.other_currency += 1;
        } else if last.is_some_and(|last| last.fuel != stop.fuel) {
            left_out.other_fuel += 1;
        } else {
            points.push(PricePoint {
                id: stop.id.clone(),
                local_date: stop.local_date,
                pump_price_per_l: round_half_away(stop.pump_price_per_l, PRICE_PER_L_DECIMALS),
                paid_price_per_l: (!stop.paid_total.is_zero())
                    .then(|| price_per_l(stop.paid_total, stop.volume_l)),
            });
        }
    }
    let pump = |wanted| {
        let values = points.iter().map(|point| Some(point.pump_price_per_l));
        extreme(values, wanted, Ord::cmp)
    };
    let paid = |wanted| {
        let values = points.iter().map(|point| point.paid_price_per_l);
        extreme(values, wanted, Ord::cmp)
    };
    PriceStats {
        range,
        currency: last.map(|last| last.currency.clone()),
        fuel: last.map(|last| last.fuel.clone()),
        lowest_pump: pump(Ordering::Less),
        highest_pump: pump(Ordering::Greater),
        lowest_paid: paid(Ordering::Less),
        highest_paid: paid(Ordering::Greater),
        points,
        left_out,
    }
}
