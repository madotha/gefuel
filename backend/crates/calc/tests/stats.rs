//! The statistics behind the overview: tables of cases worked out by hand. All data is made up.

use std::cell::Cell;
use std::cmp::Ordering;

use gefuel_calc::stats::{
    Bucket, BucketKey, BucketState, Clock, Comparison, ConsumptionStats, Grain, Measured,
    NotMeasured, Period, PriceLeftOut, PriceStop, Span, compare, consumption_stats,
    fuel_cost_stats, months_until, price_stats, stop_dates, stop_stats, totals, year_before,
};
use gefuel_calc::{
    ConsumptionStop, DatedCost, FullAtPurchase, SavingStop, Savings, cost_tile, cost_years,
    distance_stats, distance_tile, fuel_month_tile, mean_tile, per_tank_tile, period_summary,
    price_tile, recent_tile, saving_stats, since_tile, year_compare_tile, year_summaries,
};
use rust_decimal::Decimal;
use time::{Date, Duration, Month, OffsetDateTime, Time};

/// `2026-03-31`.
fn day(text: &str) -> Date {
    let mut parts = text.split('-');
    let mut next = || parts.next().unwrap();
    let year = next().parse().unwrap();
    let month = Month::try_from(next().parse::<u8>().unwrap()).unwrap();
    Date::from_calendar_date(year, month, next().parse().unwrap()).unwrap()
}

fn span(from: &str, to: &str) -> Span {
    Span {
        from: day(from),
        to: day(to),
    }
}

fn dec(text: &str) -> Decimal {
    text.parse().unwrap()
}

fn text(value: Option<Decimal>) -> Option<String> {
    value.map(|value| value.to_string())
}

fn at(date: Date) -> OffsetDateTime {
    OffsetDateTime::new_utc(date, Time::from_hms(9, 0, 0).unwrap())
}

/// A full stop at 9 o'clock.
fn stop(
    id: u32,
    date: &str,
    odometer: Option<i64>,
    litres: &str,
    paid: &str,
) -> ConsumptionStop<u32> {
    ConsumptionStop {
        id,
        occurred_at: at(day(date)),
        local_date: day(date),
        odometer_km: odometer.map(Decimal::from),
        is_full: true,
        missed_previous: false,
        volume_l: dec(litres),
        paid_total_vehicle: dec(paid),
    }
}

/// Fifteen months of a vehicle. Stretches (km, litres, L/100 km), named by the stop that ends them:
///
/// | End | Stretch | Line through three |
/// |---|---|---|
/// | 2 | 600 km, 36 L, 6.00 | |
/// | 3 | 500 km, 35 L, 7.00 (over New Year) | |
/// | 4 | 500 km, 34 L, 6.80 | 105 L / 1600 km = 6.56 |
/// | 5 | 800 km, 44 L, 5.50 | 113 / 1800 = 6.28 |
/// | 7 | 800 km, 40 L with the partial fill 6, 5.00 | 118 / 2100 = 5.62 |
/// | 8 | 0 km: does not count | |
/// | 9 | 700 km, a stop is missing: does not count | |
/// | 10 | 600 km, 33 L, 5.50 | 117 / 2200 = 5.32 |
/// | 11 | 500 km, 32 L, 6.40 | 105 / 1900 = 5.53 |
///
/// Stop 12 is a partial fill without a reading after the last full tank.
fn vehicle() -> Vec<ConsumptionStop<u32>> {
    vec![
        stop(1, "2025-10-05", Some(10_000), "40", "70"),
        stop(2, "2025-11-20", Some(10_600), "36", "63"),
        stop(3, "2026-01-15", Some(11_100), "35", "60"),
        stop(4, "2026-02-20", Some(11_600), "34", "59.50"),
        stop(5, "2026-04-10", Some(12_400), "44", "80"),
        ConsumptionStop {
            is_full: false,
            ..stop(6, "2026-05-02", Some(12_700), "10", "18")
        },
        stop(7, "2026-06-01", Some(13_200), "30", "55"),
        stop(8, "2026-07-12", Some(13_200), "5", "9"),
        ConsumptionStop {
            missed_previous: true,
            ..stop(9, "2026-08-20", Some(13_900), "38", "70")
        },
        stop(10, "2026-09-25", Some(14_500), "33", "60"),
        stop(11, "2026-11-10", Some(15_000), "32", "58"),
        ConsumptionStop {
            is_full: false,
            ..stop(12, "2026-12-20", None, "15", "27")
        },
    ]
}

const TODAY: &str = "2026-12-28";

#[test]
fn a_period_has_its_dates_and_what_it_is_compared_with() {
    let years = Some(span("2024-12-30", "2026-01-02"));
    // (period, today, the vehicle's stops, span, compared with, running, grain)
    #[rustfmt::skip]
    let cases = [
        (Period::Last12Months, "2026-12-28", None, Some(("2025-12-28", "2026-12-28")), Some(("2024-12-27", "2025-12-27")), false, Grain::Months),
        (Period::Last3Months, "2026-12-28", None, Some(("2026-09-28", "2026-12-28")), Some(("2025-09-28", "2025-12-28")), false, Grain::Entries),
        // The 31st: February ends earlier.
        (Period::Last3Months, "2026-05-31", None, Some(("2026-02-28", "2026-05-31")), Some(("2025-02-28", "2025-05-31")), false, Grain::Entries),
        (Period::Last3Months, "2028-05-31", None, Some(("2028-02-29", "2028-05-31")), Some(("2027-02-28", "2027-05-31")), false, Grain::Entries),
        (Period::Last12Months, "2026-12-31", None, Some(("2025-12-31", "2026-12-31")), Some(("2024-12-30", "2025-12-30")), false, Grain::Months),
        // A leap day, and the 28 February after one.
        (Period::Last12Months, "2028-02-29", None, Some(("2027-02-28", "2028-02-29")), Some(("2026-02-27", "2027-02-27")), false, Grain::Months),
        (Period::Last3Months, "2028-02-29", None, Some(("2027-11-29", "2028-02-29")), Some(("2026-11-28", "2027-02-28")), false, Grain::Entries),
        (Period::Last12Months, "2029-02-28", None, Some(("2028-02-28", "2029-02-28")), Some(("2027-02-27", "2028-02-27")), false, Grain::Months),
        (Period::Year(2028), "2028-02-29", None, Some(("2028-01-01", "2028-12-31")), Some(("2027-01-01", "2027-02-28")), true, Grain::Months),
        // New Year.
        (Period::Last12Months, "2027-01-01", None, Some(("2026-01-01", "2027-01-01")), Some(("2024-12-31", "2025-12-31")), false, Grain::Months),
        (Period::Last3Months, "2027-01-01", None, Some(("2026-10-01", "2027-01-01")), Some(("2025-10-01", "2026-01-01")), false, Grain::Entries),
        (Period::Year(2027), "2027-01-01", None, Some(("2027-01-01", "2027-12-31")), Some(("2026-01-01", "2026-01-01")), true, Grain::Months),
        (Period::Year(2026), "2026-12-31", None, Some(("2026-01-01", "2026-12-31")), Some(("2025-01-01", "2025-12-31")), true, Grain::Months),
        // A year: running, over, still to come, one that no date has.
        (Period::Year(2026), "2026-12-28", None, Some(("2026-01-01", "2026-12-31")), Some(("2025-01-01", "2025-12-28")), true, Grain::Months),
        (Period::Year(2025), "2026-12-28", None, Some(("2025-01-01", "2025-12-31")), Some(("2024-01-01", "2024-12-31")), false, Grain::Months),
        (Period::Year(2027), "2026-12-28", None, Some(("2027-01-01", "2027-12-31")), Some(("2026-01-01", "2026-12-31")), false, Grain::Months),
        (Period::Year(100_000), "2026-12-28", None, None, None, false, Grain::Months),
        // All: nothing to compare with; months while the stops touch fewer than three calendar years.
        (Period::All, "2026-12-28", None, None, None, false, Grain::Months),
        (Period::All, "2026-12-28", Some(span("2025-11-03", "2026-12-01")), Some(("2025-11-03", "2026-12-28")), None, false, Grain::Months),
        (Period::All, "2026-01-05", years, Some(("2024-12-30", "2026-01-05")), None, false, Grain::Years),
        // A stop dated after today belongs to "all".
        (Period::All, "2026-01-01", years, Some(("2024-12-30", "2026-01-02")), None, false, Grain::Years),
    ];
    for (period, today, stops, dates, compared, running, grain) in cases {
        let range = period.range(day(today), stops);
        let name = format!("{period:?} on {today}");
        assert_eq!(range.span, dates.map(|(from, to)| span(from, to)), "{name}");
        assert_eq!(
            range.compare,
            compared.map(|(from, to)| span(from, to)),
            "{name}"
        );
        assert_eq!(range.running, running, "{name}");
        assert_eq!(range.grain, grain, "{name}");
    }
}

#[test]
fn the_last_12_months_are_those_of_the_overview() {
    // What `/summary` takes for its averages: the same day a year earlier, 28 February for a leap day.
    for (today, before) in [
        ("2026-12-22", "2025-12-22"),
        ("2028-02-29", "2027-02-28"),
        ("2029-02-28", "2028-02-28"),
    ] {
        assert_eq!(year_before(day(today)), day(before));
        assert_eq!(months_until(day(today), 12), span(before, today));
    }
}

fn month(year: i32, month: u8) -> BucketKey {
    BucketKey::Month {
        year,
        month: Month::try_from(month).unwrap(),
    }
}

fn bucket(key: BucketKey, from: &str, to: &str, state: BucketState) -> Bucket {
    Bucket {
        key,
        from: day(from),
        to: day(to),
        state,
    }
}

#[test]
fn buckets_follow_the_period() {
    use BucketState::{Ahead, BeforeFirst, Over, Running};

    // The last 12 months touch 13 months; the two at the ends are cut.
    let stops = Some(span("2026-03-10", "2026-12-20"));
    let buckets = Period::Last12Months.range(day(TODAY), stops).buckets();
    assert_eq!(buckets.len(), 13);
    assert_eq!(
        buckets[0],
        bucket(month(2025, 12), "2025-12-28", "2025-12-31", BeforeFirst)
    );
    assert_eq!(
        buckets[2],
        bucket(month(2026, 2), "2026-02-01", "2026-02-28", BeforeFirst)
    );
    assert_eq!(
        buckets[3],
        bucket(month(2026, 3), "2026-03-01", "2026-03-31", Over)
    );
    assert_eq!(
        buckets[12],
        bucket(month(2026, 12), "2026-12-01", "2026-12-28", Running)
    );

    // On the last day of a month the first bucket is one day, and nothing is running.
    let buckets = Period::Last12Months
        .range(day("2026-12-31"), stops)
        .buckets();
    assert_eq!(buckets.len(), 13);
    assert_eq!(
        buckets[0],
        bucket(month(2025, 12), "2025-12-31", "2025-12-31", BeforeFirst)
    );
    assert_eq!(
        buckets[12],
        bucket(month(2026, 12), "2026-12-01", "2026-12-31", Over)
    );

    // A year always has twelve months.
    let earlier = Some(span("2025-04-01", "2026-06-10"));
    let buckets = Period::Year(2026)
        .range(day("2026-06-15"), earlier)
        .buckets();
    let states: Vec<_> = buckets.iter().map(|bucket| bucket.state).collect();
    assert_eq!(
        states,
        [
            Over, Over, Over, Over, Over, Running, Ahead, Ahead, Ahead, Ahead, Ahead, Ahead
        ]
    );
    assert_eq!(
        buckets[1],
        bucket(month(2026, 2), "2026-02-01", "2026-02-28", Over)
    );
    let buckets = Period::Year(2028)
        .range(day("2028-02-29"), earlier)
        .buckets();
    assert_eq!(
        buckets[1],
        bucket(month(2028, 2), "2028-02-01", "2028-02-29", Over)
    );
    // Before the first stop, and without any.
    for stops in [earlier, None] {
        let buckets = Period::Year(2024).range(day("2026-06-15"), stops).buckets();
        assert_eq!(buckets.len(), 12);
        assert!(buckets.iter().all(|bucket| bucket.state == BeforeFirst));
    }

    // All: months from the first stop's month, cut at its date ...
    let young = Some(span("2025-11-03", "2026-12-01"));
    let buckets = Period::All.range(day(TODAY), young).buckets();
    assert_eq!(buckets.len(), 14);
    assert_eq!(
        buckets[0],
        bucket(month(2025, 11), "2025-11-03", "2025-11-30", Over)
    );
    assert_eq!(
        buckets[13],
        bucket(month(2026, 12), "2026-12-01", "2026-12-28", Running)
    );
    // ... and years from three calendar years on.
    let old = Some(span("2024-12-30", "2026-01-02"));
    assert_eq!(
        Period::All.range(day("2026-01-05"), old).buckets(),
        [
            bucket(BucketKey::Year(2024), "2024-12-30", "2024-12-31", Over),
            bucket(BucketKey::Year(2025), "2025-01-01", "2025-12-31", Over),
            bucket(BucketKey::Year(2026), "2026-01-01", "2026-01-05", Running),
        ]
    );

    // Single entries have no buckets.
    assert_eq!(
        Period::Last3Months.range(day(TODAY), stops).buckets().len(),
        0
    );
    assert_eq!(Period::All.range(day(TODAY), None).buckets().len(), 0);
}

fn point_numbers(stats: &ConsumptionStats<u32>) -> Vec<(u32, String, Option<String>)> {
    stats
        .points
        .iter()
        .map(|point| {
            (
                point.end_id,
                point.l_per_100km.to_string(),
                text(point.line_l_per_100km),
            )
        })
        .collect()
}

fn line(end: u32, value: &str, mean_of_three: Option<&str>) -> (u32, String, Option<String>) {
    (end, value.into(), mean_of_three.map(Into::into))
}

#[test]
fn consumption_of_the_last_12_months() {
    let stops = vehicle();
    let stats = consumption_stats(&stops, None, Period::Last12Months, day(TODAY));

    // R1: 218 L over 3700 km of the six stretches that end in the period.
    let summary = &stats.totals.summary;
    assert_eq!(
        (summary.segment_count, summary.distance_km),
        (6, dec("3700"))
    );
    assert_eq!(text(summary.l_per_100km).as_deref(), Some("5.89"));
    // R2: every stretch a point; the line takes the two stretches before, also from before the period.
    assert_eq!(
        point_numbers(&stats),
        [
            line(3, "7.00", None),
            line(4, "6.80", Some("6.56")),
            line(5, "5.50", Some("6.28")),
            line(7, "5.00", Some("5.62")),
            line(10, "5.50", Some("5.32")),
            line(11, "6.40", Some("5.53")),
        ]
    );
    assert_eq!(stats.points[0].start_id, Some(2));
    assert_eq!(stats.points[3].volume_l, dec("40"));
    assert_eq!((stats.lowest, stats.highest), (Some(3), Some(0)));
    // Summer: the stretches ending April to September; winter: the others.
    assert_eq!(
        (
            stats.summer.segment_count,
            stats.summer.distance_km,
            stats.summer.volume_l
        ),
        (3, dec("2200"), dec("117"))
    );
    assert_eq!(text(stats.summer.l_per_100km).as_deref(), Some("5.32"));
    assert_eq!(
        (stats.winter.segment_count, stats.winter.distance_km),
        (3, dec("1500"))
    );
    assert_eq!(text(stats.winter.l_per_100km).as_deref(), Some("6.73"));
    // R7: what does not count, and why.
    let void: Vec<_> = stats
        .void
        .iter()
        .map(|void| (void.end_id, void.distance_km, void.why))
        .collect();
    assert_eq!(
        void,
        [
            (8, dec("0"), NotMeasured::NoDistance),
            (9, dec("700"), NotMeasured::MissedStop)
        ]
    );
    assert_eq!((stats.before_first, stats.open), (0, 1));
    // R3: the 12 months before hold one stretch.
    assert_eq!(stats.totals.compared.as_ref().unwrap().segment_count, 1);
    assert_eq!(stats.comparison, Some(Comparison::TooLittle));

    // R1 and R6: a stretch belongs to the month in which it ends; a month without one is a gap.
    let months: Vec<_> = stats
        .totals
        .buckets
        .iter()
        .map(|bucket| text(bucket.summary.l_per_100km))
        .collect();
    let expected = [
        None,
        Some("7.00"),
        Some("6.80"),
        None,
        Some("5.50"),
        None,
        Some("5.00"),
        None,
        None,
        Some("5.50"),
        None,
        Some("6.40"),
        None,
    ];
    assert_eq!(months, expected.map(|value| value.map(String::from)));
}

#[test]
fn consumption_of_other_periods() {
    let stops = vehicle();
    let today = day(TODAY);

    // The first year: one stretch is a number with its base, nothing more.
    let stats = consumption_stats(&stops, None, Period::Year(2025), today);
    assert_eq!(point_numbers(&stats), [line(2, "6.00", None)]);
    assert_eq!(
        text(stats.totals.summary.l_per_100km).as_deref(),
        Some("6.00")
    );
    assert_eq!((stats.lowest, stats.highest), (None, None));
    assert_eq!(
        (stats.winter.segment_count, stats.winter.l_per_100km),
        (1, None)
    );
    assert_eq!((stats.before_first, stats.open), (1, 0));
    assert_eq!(stats.comparison, Some(Comparison::TooLittle));

    // The stretch over New Year is the first of 2026.
    let stats = consumption_stats(&stops, None, Period::Year(2026), today);
    assert_eq!(stats.points.len(), 6);
    assert_eq!(stats.points[0].end_local_date, day("2026-01-15"));
    assert_eq!(
        text(stats.totals.buckets[0].summary.l_per_100km).as_deref(),
        Some("7.00")
    );

    // Three months: the stretch that ended three days before them is not in.
    let stats = consumption_stats(&stops, None, Period::Last3Months, today);
    assert_eq!(point_numbers(&stats), [line(11, "6.40", Some("5.53"))]);
    assert_eq!(stats.totals.buckets.len(), 0);
    assert_eq!(stats.open, 1);

    // All: nothing to compare with.
    let stats = consumption_stats(&stops, None, Period::All, today);
    assert_eq!(stats.points.len(), 7);
    assert_eq!(stats.comparison, None);
    assert_eq!(
        (stats.before_first, stats.open, stats.void.len()),
        (1, 1, 2)
    );

    // Bought with a full tank: the way to the first stop is a stretch, and nothing lies before it.
    let purchase = Some(FullAtPurchase {
        date: None,
        odometer_km: dec("9500"),
    });
    let stats = consumption_stats(&stops, purchase, Period::All, today);
    assert_eq!(stats.points.len(), 8);
    assert_eq!(
        (stats.points[0].start_id, stats.points[0].end_id),
        (None, 1)
    );
    assert_eq!(stats.points[0].l_per_100km.to_string(), "8.00");
    assert_eq!(
        text(stats.points[2].line_l_per_100km).as_deref(),
        Some("6.94")
    );
    assert_eq!(stats.before_first, 0);
}

#[test]
fn of_equal_stretches_the_newest_is_lowest_and_highest() {
    let stops = [
        stop(1, "2026-01-05", Some(1000), "40", "70"),
        stop(2, "2026-02-05", Some(1800), "44", "80"),
        stop(3, "2026-03-05", Some(2400), "33", "60"),
    ];
    let stats = consumption_stats(&stops, None, Period::Year(2026), day(TODAY));
    assert_eq!((stats.lowest, stats.highest), (Some(1), Some(1)));
}

#[test]
fn a_period_without_stops_has_no_numbers() {
    let stops = vehicle();
    let today = day(TODAY);
    // Before the first stop.
    let stats = consumption_stats(&stops, None, Period::Year(2024), today);
    assert_eq!(
        stats.totals.summary,
        period_summary::<u32>(&[], None, None, None)
    );
    assert_eq!((stats.points.len(), stats.void.len()), (0, 0));
    assert_eq!((stats.before_first, stats.open), (0, 0));
    assert_eq!(stats.comparison, Some(Comparison::TooLittle));
    assert!(
        stats
            .totals
            .buckets
            .iter()
            .all(|bucket| bucket.bucket.state == BucketState::BeforeFirst)
    );
    // The log had not begun by its end; it had by the end of 2025, and never without a stop.
    let range = stats.totals.range;
    assert!(!range.is_logged(range.span.unwrap()));
    assert!(!range.is_logged(span("2025-01-01", "2025-10-04")));
    assert!(range.is_logged(span("2025-01-01", "2025-10-05")));
    assert!(range.is_logged(span("2027-01-01", "2027-12-31")));
    assert!(
        !Period::All
            .range(today, None)
            .is_logged(span("2026-01-01", "2026-12-31"))
    );
    let costs = fuel_cost_stats(&stops, None, Period::Year(2024), today, 2);
    assert_eq!((costs.months, costs.per_month), (0, None));
    let found = stop_stats(&stops, None, Period::Year(2024), today);
    assert_eq!(
        (found.days_between.count, found.litres_per_stop.count),
        (0, 0)
    );

    // A vehicle without a stop.
    for period in [
        Period::Last3Months,
        Period::Last12Months,
        Period::Year(2026),
        Period::All,
    ] {
        let stats = consumption_stats::<u32>(&[], None, period, today);
        assert_eq!(stats.totals.summary.stop_count, 0, "{period:?}");
        assert_eq!(stats.totals.summary.l_per_100km, None, "{period:?}");
        let costs = fuel_cost_stats::<u32>(&[], None, period, today, 2);
        assert_eq!((costs.months, costs.per_month), (0, None), "{period:?}");
        let prices = price_stats::<u32, &str, &str>(&[], period, today);
        assert_eq!(
            (prices.currency, prices.points.len()),
            (None, 0),
            "{period:?}"
        );
    }
    assert_eq!(
        consumption_stats::<u32>(&[], None, Period::All, today)
            .totals
            .range
            .span,
        None
    );
}

fn measured(segment_count: usize, km: &str, amount: &str) -> Measured {
    Measured {
        segment_count,
        distance_km: dec(km),
        amount: dec(amount),
    }
}

#[test]
fn a_comparison_in_words_needs_enough_on_both_sides() {
    use Comparison::{Less, More, Same, TooLittle};
    // (now, before, what may be said): stretches, km, litres.
    let cases = [
        ((3, "1000", "60"), (3, "1000", "62"), Less),
        ((3, "1000", "62"), (3, "1000", "60"), More),
        // Three stretches and 1,000 km on both sides.
        ((2, "5000", "300"), (9, "5000", "400"), TooLittle),
        ((9, "5000", "300"), (2, "5000", "400"), TooLittle),
        ((3, "999.9", "60"), (3, "1000", "70"), TooLittle),
        ((3, "1000", "60"), (3, "999.9", "70"), TooLittle),
        // 3 % of the earlier value, exactly: said. A hair below: not said.
        ((3, "1000", "61.8"), (3, "1000", "60"), More),
        ((3, "1000", "61.79"), (3, "1000", "60"), Same),
        ((3, "1000", "58.2"), (3, "1000", "60"), Less),
        ((3, "1000", "58.21"), (3, "1000", "60"), Same),
        ((3, "1000", "60"), (3, "1000", "60"), Same),
        // Only free fuel on both sides; and from nothing to something.
        ((3, "1000", "0"), (3, "1000", "0"), Same),
        ((3, "1000", "60"), (3, "1000", "0"), More),
        // Per kilometre, not the sums: 6.5 against 6.0, and 6.0 against 6.0.
        ((4, "2000", "130"), (5, "3000", "180"), More),
        ((4, "2000", "120"), (5, "3000", "180"), Same),
    ];
    for (now, before, expected) in cases {
        let found = compare(
            measured(now.0, now.1, now.2),
            measured(before.0, before.1, before.2),
        );
        assert_eq!(found, expected, "{now:?} against {before:?}");
    }
}

#[test]
fn a_comparison_takes_the_stretches_of_both_spans() {
    // Two years with four stretches of 400 km each: 6.5 after 6.0 L/100 km, and fuel at 2 per litre.
    let mut stops = vec![stop(0, "2024-12-20", Some(10_000), "30", "60")];
    for (id, date, litres, paid) in [
        (1, "2025-02-01", "24", "48"),
        (2, "2025-04-01", "24", "48"),
        (3, "2025-06-01", "24", "48"),
        (4, "2025-08-01", "24", "48"),
        (5, "2026-02-01", "26", "52"),
        (6, "2026-04-01", "26", "52"),
        (7, "2026-06-01", "26", "52"),
        (8, "2026-08-01", "26", "52"),
    ] {
        stops.push(stop(
            id,
            date,
            Some(10_000 + i64::from(id) * 400),
            litres,
            paid,
        ));
    }
    let today = day("2026-08-01");
    let stats = consumption_stats(&stops, None, Period::Year(2026), today);
    assert_eq!(
        text(stats.totals.summary.l_per_100km).as_deref(),
        Some("6.50")
    );
    // R4: the same span of the year before, to 1 August.
    let before = stats.totals.compared.as_ref().unwrap();
    assert_eq!(
        (before.segment_count, text(before.l_per_100km).as_deref()),
        (4, Some("6.00"))
    );
    assert_eq!(stats.comparison, Some(Comparison::More));
    let costs = fuel_cost_stats(&stops, None, Period::Year(2026), today, 2);
    assert_eq!(
        text(costs.totals.summary.cost_per_100km).as_deref(),
        Some("13.00")
    );
    assert_eq!(costs.per_100km, Some(Comparison::More));
    assert_eq!(
        costs.totals.compared.as_ref().unwrap().cost_vehicle,
        dec("192")
    );

    // A day earlier this year's last stretch is not there yet: no verdict from last year's whole span.
    let stats = consumption_stats(&stops, None, Period::Year(2026), day("2026-07-31"));
    assert_eq!(stats.totals.compared.as_ref().unwrap().segment_count, 3);
    // The 12 months before: none in the first year, four stretches against four a day after the last.
    let stats = consumption_stats(&stops, None, Period::Last12Months, day("2025-08-01"));
    assert_eq!(stats.comparison, Some(Comparison::TooLittle));
    let stats = consumption_stats(&stops, None, Period::Last12Months, day("2026-08-02"));
    assert_eq!(
        stats.totals.range.compare,
        Some(span("2024-08-01", "2025-08-01"))
    );
    assert_eq!(stats.totals.compared.as_ref().unwrap().segment_count, 4);
    assert_eq!(stats.comparison, Some(Comparison::More));
}

#[test]
fn fuel_costs_of_a_year() {
    let stops = vehicle();
    let stats = fuel_cost_stats(&stops, None, Period::Year(2026), day(TODAY), 2);
    let summary = &stats.totals.summary;
    assert_eq!(
        (summary.stop_count, summary.cost_vehicle),
        (10, dec("496.50"))
    );
    // R1: the money of the measured stretches by their kilometres, 390.50 over 3700 km.
    assert_eq!(text(summary.cost_per_100km).as_deref(), Some("10.55"));
    // R6: a month without a stop is zero.
    let paid: Vec<_> = stats
        .totals
        .buckets
        .iter()
        .map(|bucket| bucket.summary.cost_vehicle.normalize().to_string())
        .collect();
    assert_eq!(
        paid,
        [
            "60", "59.5", "0", "80", "18", "55", "9", "70", "60", "0", "58", "27"
        ]
    );
    assert_eq!(stats.totals.buckets[11].bucket.state, BucketState::Running);
    // R5: the mean beside the months. December has begun, so it counts: 496.50 / 12 = 41.375.
    assert_eq!(
        (stats.months, text(stats.per_month).as_deref()),
        (12, Some("41.38"))
    );
    // R4: the year before to the same day.
    let before = stats.totals.compared.as_ref().unwrap();
    assert_eq!(
        stats.totals.range.compare,
        Some(span("2025-01-01", "2025-12-28"))
    );
    assert_eq!((before.stop_count, before.cost_vehicle), (2, dec("133")));
    assert_eq!(stats.per_100km, Some(Comparison::TooLittle));
    assert_eq!(stats.entries.len(), 0);

    // A currency without decimals.
    let stats = fuel_cost_stats(&stops, None, Period::Year(2026), day(TODAY), 0);
    assert_eq!(text(stats.per_month).as_deref(), Some("41"));

    // Three months: stop by stop, oldest first, and the mean over three months.
    let stats = fuel_cost_stats(&stops, None, Period::Last3Months, day(TODAY), 2);
    let entries: Vec<_> = stats
        .entries
        .iter()
        .map(|entry| (entry.id, entry.local_date, entry.paid_vehicle))
        .collect();
    assert_eq!(
        entries,
        [
            (11, day("2026-11-10"), dec("58")),
            (12, day("2026-12-20"), dec("27"))
        ]
    );
    assert_eq!(stats.totals.buckets.len(), 0);
    assert_eq!(
        (stats.months, text(stats.per_month).as_deref()),
        (3, Some("28.33"))
    );
}

#[test]
fn the_mean_price_paid_leaves_out_what_was_not_paid() {
    let mut stops = vec![
        stop(1, "2026-01-05", Some(1000), "40", "70"),
        stop(2, "2026-02-05", Some(1800), "44", "80"),
        stop(3, "2026-02-20", Some(2400), "30", "0"),
    ];
    let summary = fuel_cost_stats(&stops, None, Period::Year(2026), day(TODAY), 2)
        .totals
        .summary;
    // 150 / 84 L, not / 114 L.
    assert_eq!(text(summary.paid_price_per_l()).as_deref(), Some("1.786"));
    assert_eq!(
        (summary.unpaid_stop_count, summary.unpaid_volume_l),
        (1, dec("30"))
    );
    // The totals and the consumption hold it: 74 L over 1400 km.
    assert_eq!((summary.stop_count, summary.volume_l), (3, dec("114")));
    assert_eq!(text(summary.l_per_100km).as_deref(), Some("5.29"));
    // Nothing paid: no price.
    let summary = period_summary(&stops.split_off(2), None, None, None);
    assert_eq!(summary.paid_price_per_l(), None);
    assert_eq!(
        period_summary::<u32>(&[], None, None, None).paid_price_per_l(),
        None
    );
}

#[test]
fn the_months_that_count_for_a_mean() {
    let since = |first: &str| Some(span(first, first));
    // (period, today, the vehicle's stops, months)
    let cases = [
        // A running year ends with the running month; below three months there is no mean.
        (Period::Year(2026), "2026-02-10", since("2025-05-01"), 2),
        (Period::Year(2026), "2026-03-01", since("2025-05-01"), 3),
        (Period::Year(2026), "2026-06-15", since("2025-05-01"), 6),
        // The first year begins with the month of the first stop.
        (Period::Year(2026), "2026-06-15", since("2026-03-20"), 4),
        (Period::Year(2025), "2026-06-15", since("2025-10-05"), 3),
        (Period::Year(2025), "2026-06-15", since("2024-10-05"), 12),
        // Before the first stop, and a year still to come.
        (Period::Year(2024), "2026-06-15", since("2025-05-01"), 0),
        (Period::Year(2027), "2026-06-15", since("2025-05-01"), 0),
        // 12 months touch 13: the two cut ones are one.
        (Period::Last12Months, "2026-06-15", since("2024-01-01"), 12),
        (Period::Last12Months, "2026-06-30", since("2024-01-01"), 12),
        (Period::Last12Months, "2026-06-15", since("2025-06-20"), 12),
        (Period::Last12Months, "2026-06-15", since("2025-07-01"), 12),
        (Period::Last12Months, "2026-06-15", since("2025-08-31"), 11),
        (Period::Last12Months, "2026-06-15", since("2026-03-20"), 4),
        (Period::Last3Months, "2026-06-15", since("2024-01-01"), 3),
        (Period::Last3Months, "2026-06-15", since("2026-05-20"), 2),
        // Months without a stop count: nothing was paid in them.
        (
            Period::Last12Months,
            "2026-06-15",
            Some(span("2024-01-01", "2025-01-10")),
            12,
        ),
        (
            Period::All,
            "2026-12-28",
            Some(span("2025-11-03", "2026-02-01")),
            14,
        ),
        (Period::All, "2026-12-28", None, 0),
    ];
    for (period, today, stops, months) in cases {
        let found = period.range(day(today), stops).months();
        assert_eq!(found, months, "{period:?} on {today} with {stops:?}");
    }
    // Two months: the number of months is told, the mean is not.
    let stops = [
        stop(1, "2026-01-05", Some(1000), "40", "70"),
        stop(2, "2026-02-05", Some(1800), "44", "80"),
    ];
    let stats = fuel_cost_stats(&stops, None, Period::Year(2026), day("2026-02-10"), 2);
    assert_eq!((stats.months, stats.per_month), (2, None));
    let stats = fuel_cost_stats(&stops, None, Period::Year(2026), day("2026-03-01"), 2);
    assert_eq!(
        (stats.months, text(stats.per_month).as_deref()),
        (3, Some("50.00"))
    );
}

/// On `today`, archived on `archived`.
fn archived(today: &str, archived: &str) -> Clock {
    Clock {
        today: day(today),
        archived_on: Some(day(archived)),
    }
}

/// Sold on 10 September; asked in December.
#[test]
fn an_archived_vehicle_has_nothing_after_the_archive() {
    use BucketState::{AfterArchive, Over};
    let clock = archived(TODAY, "2026-09-10");
    let stops = Some(span("2024-11-03", "2026-08-20"));

    // "All" ends with the archive, and its last year is not "so far".
    let all = Period::All.range(clock, stops);
    assert_eq!(all.span, Some(span("2024-11-03", "2026-09-10")));
    let last = all.buckets().pop().unwrap();
    assert_eq!(
        last,
        bucket(BucketKey::Year(2026), "2026-01-01", "2026-09-10", Over)
    );
    // November 2024 to September 2026.
    assert_eq!(all.months(), 23);
    // The year is over, but not a whole one: compared up to the same day, today and from January on.
    let year = Period::Year(2026).range(clock, stops);
    assert!(!year.running);
    assert_eq!(year.compare, Some(span("2025-01-01", "2025-09-10")));
    assert_eq!(year.months(), 9);
    // The year before the archive was a whole one.
    let before = Period::Year(2025).range(clock, stops);
    assert_eq!(before.compare, Some(span("2024-01-01", "2024-12-31")));
    let states: Vec<_> = year.buckets().iter().map(|bucket| bucket.state).collect();
    assert_eq!(states, [[Over; 9].as_slice(), &[AfterArchive; 3]].concat());

    // The last 3 and 12 months stay those of the overview; only their months end with the archive.
    for (period, months) in [(Period::Last3Months, 0), (Period::Last12Months, 10)] {
        let found = period.range(clock, stops);
        assert_eq!(found.span, period.range(day(TODAY), stops).span);
        assert_eq!(found.compare, period.range(day(TODAY), stops).compare);
        assert_eq!(found.months(), months, "{period:?}");
    }
    let states: Vec<_> = Period::Last12Months
        .range(clock, stops)
        .buckets()
        .iter()
        .map(|bucket| bucket.state)
        .collect();
    assert_eq!(states, [[Over; 10].as_slice(), &[AfterArchive; 3]].concat());

    // A stop that waited on a phone is later than the archive: up to it.
    let later = Some(span("2024-11-03", "2026-10-02"));
    let all = Period::All.range(clock, later);
    assert_eq!(all.span, Some(span("2024-11-03", "2026-10-02")));
    assert_eq!(all.months(), 24);
    let buckets = Period::Year(2026).range(clock, later).buckets();
    assert_eq!((buckets[9].state, buckets[10].state), (Over, AfterArchive));

    // On the day itself, and where the user's day is the one before: not running either.
    for today in ["2026-09-10", "2026-09-09"] {
        let range = Period::All.range(archived(today, "2026-09-10"), stops);
        assert_eq!(range.span, Some(span("2024-11-03", today)));
        assert_eq!(range.buckets().pop().unwrap().state, Over);
    }

    // The mean goes over the months up to the archive: 160 / 4, not 160 / 12.
    let stops = [
        stop(1, "2026-01-05", Some(1000), "40", "70"),
        stop(2, "2026-03-05", Some(1800), "44", "90"),
    ];
    let clock = archived(TODAY, "2026-04-02");
    let costs = fuel_cost_stats(&stops, None, Period::All, clock, 2);
    assert_eq!(
        (costs.months, text(costs.per_month).as_deref()),
        (4, Some("40.00"))
    );
}

/// The device's clock is behind, or the stop is dated ahead: its month is in the total, so it is shown.
#[test]
fn a_month_ahead_with_a_stop_is_running() {
    use BucketState::{Ahead, Over, Running};
    let stops = [
        stop(1, "2026-08-05", Some(1000), "40", "70"),
        stop(2, "2026-10-01", Some(1800), "44", "80"),
    ];
    let states = |today: &str| -> Vec<_> {
        let found = totals(&stops, None, Period::Year(2026), day(today));
        assert_eq!(found.summary.stop_count, 2);
        let buckets = &found.buckets[7..];
        buckets.iter().map(|found| found.bucket.state).collect()
    };
    assert_eq!(states("2026-09-30"), [Over, Over, Running, Ahead, Ahead]);
    // A month between without a stop stays ahead.
    assert_eq!(states("2026-08-31"), [Over, Ahead, Running, Ahead, Ahead]);
}

#[test]
fn stops_of_a_year() {
    let stops = vehicle();
    let stats = stop_stats(&stops, None, Period::Year(2026), day(TODAY));
    let counts: Vec<_> = stats
        .totals
        .buckets
        .iter()
        .map(|bucket| bucket.summary.stop_count)
        .collect();
    assert_eq!(counts, [1, 1, 0, 1, 1, 1, 1, 1, 1, 0, 1, 1]);
    // Days to the stop before, also when that one lies in the year before; not to the stop
    // after a missing one: 22, 30, 36, 36, 40, 41, 46, 49, 56.
    assert_eq!(
        (
            stats.days_between.count,
            text(stats.days_between.value).as_deref()
        ),
        (9, Some("40"))
    );
    assert_eq!(stats.after_missing, 1);
    // Litres of all ten stops: the half between 32 and 33.
    assert_eq!(
        (
            stats.litres_per_stop.count,
            text(stats.litres_per_stop.value).as_deref()
        ),
        (10, Some("32.5"))
    );
    // Kilometres where both stops have a reading and something was driven: 300, 4 x 500, 600, 800.
    assert_eq!(
        (
            stats.km_per_tank.count,
            text(stats.km_per_tank.value).as_deref()
        ),
        (7, Some("500"))
    );

    // Two stops: what there is, without a median.
    let stats = stop_stats(&stops, None, Period::Year(2025), day(TODAY));
    assert_eq!(stats.totals.summary.stop_count, 2);
    assert_eq!(
        (stats.days_between.count, stats.days_between.value),
        (1, None)
    );
    assert_eq!(
        (stats.litres_per_stop.count, stats.litres_per_stop.value),
        (2, None)
    );
    assert_eq!(
        (stats.km_per_tank.count, stats.km_per_tank.value),
        (1, None)
    );

    // Three stops are enough. Two on one day are 0 days apart.
    let few = [
        stop(1, "2026-03-01", None, "20", "40"),
        stop(2, "2026-03-11", None, "30", "60"),
        ConsumptionStop {
            occurred_at: at(day("2026-03-11")) + Duration::hours(3),
            ..stop(3, "2026-03-11", None, "25", "50")
        },
    ];
    let stats = stop_stats(&few, None, Period::Last3Months, day("2026-03-20"));
    assert_eq!(
        (
            stats.days_between.count,
            text(stats.days_between.value).as_deref()
        ),
        (2, Some("5"))
    );
    assert_eq!(text(stats.litres_per_stop.value).as_deref(), Some("25"));
    assert_eq!(
        (stats.km_per_tank.count, stats.km_per_tank.value),
        (0, None)
    );
    let ids: Vec<_> = stats.entries.iter().map(|entry| entry.id).collect();
    assert_eq!(ids, [1, 2, 3]);
}

fn priced(
    id: u32,
    date: &str,
    currency: &'static str,
    fuel: &'static str,
    pump: &str,
    paid: &str,
) -> PriceStop<u32, &'static str, &'static str> {
    PriceStop {
        id,
        occurred_at: at(day(date)),
        local_date: day(date),
        odometer_km: None,
        currency,
        fuel,
        pump_price_per_l: dec(pump),
        paid_total: dec(paid),
        volume_l: dec("40"),
    }
}

fn prices() -> Vec<PriceStop<u32, &'static str, &'static str>> {
    vec![
        priced(1, "2026-01-10", "CHF", "diesel", "1.8", "72"),
        priced(2, "2026-02-10", "EUR", "diesel", "1.6", "64"),
        priced(3, "2026-03-10", "CHF", "petrol", "1.95", "78"),
        // A coupon: 66.50 / 40 = 1.6625.
        priced(4, "2026-04-10", "CHF", "diesel", "1.75", "66.50"),
        priced(5, "2026-05-10", "CHF", "diesel", "0", "0"),
        priced(6, "2026-06-10", "CHF", "diesel", "1.9", "76"),
        priced(7, "2026-07-10", "EUR", "petrol", "0", "0"),
        priced(8, "2026-08-10", "CHF", "diesel", "1.75", "70"),
        priced(9, "2026-09-10", "CHF", "diesel", "1.9", "74"),
        priced(10, "2025-06-01", "CHF", "diesel", "1.5", "60"),
        priced(11, "2026-11-01", "CHF", "diesel", "0", "0"),
    ]
}

#[test]
fn prices_of_a_period() {
    let stops = prices();
    let stats = price_stats(&stops, Period::Last12Months, day(TODAY));
    // The currency and the fuel of the last stop that was not free.
    assert_eq!((stats.currency, stats.fuel), (Some("CHF"), Some("diesel")));
    let points: Vec<_> = stats
        .points
        .iter()
        .map(|point| {
            (
                point.id,
                point.pump_price_per_l.to_string(),
                text(point.paid_price_per_l).unwrap(),
            )
        })
        .collect();
    let expected = [
        (1, "1.800", "1.800"),
        (4, "1.750", "1.663"),
        (6, "1.900", "1.900"),
        (8, "1.750", "1.750"),
        (9, "1.900", "1.850"),
    ];
    assert_eq!(
        points,
        expected.map(|(id, pump, paid)| (id, pump.to_string(), paid.to_string()))
    );
    // Of equal prices the newest.
    assert_eq!((stats.lowest_pump, stats.highest_pump), (Some(3), Some(4)));
    assert_eq!((stats.lowest_paid, stats.highest_paid), (Some(1), Some(2)));
    assert_eq!(
        stats.left_out,
        PriceLeftOut {
            free: 3,
            other_currency: 1,
            other_fuel: 1
        }
    );

    // The last stop decides: petrol for once, and the lines are the two stops with petrol.
    let mut petrol = prices();
    petrol.push(priced(12, "2026-12-01", "CHF", "petrol", "1.85", "74"));
    let stats = price_stats(&petrol, Period::Last12Months, day(TODAY));
    assert_eq!((stats.currency, stats.fuel), (Some("CHF"), Some("petrol")));
    let ids: Vec<_> = stats.points.iter().map(|point| point.id).collect();
    assert_eq!(ids, [3, 12]);
    assert_eq!(stats.left_out.other_fuel, 5);

    // A year goes by its own last stop: 2026 ended abroad here.
    let mut abroad = prices();
    abroad.push(priced(13, "2027-01-05", "CHF", "diesel", "1.8", "72"));
    abroad.push(priced(14, "2026-12-30", "EUR", "diesel", "1.7", "68"));
    let stats = price_stats(&abroad, Period::Year(2026), day("2027-01-10"));
    assert_eq!(stats.currency, Some("EUR"));
    let ids: Vec<_> = stats.points.iter().map(|point| point.id).collect();
    assert_eq!(ids, [2, 14]);
    assert_eq!(stats.left_out.other_currency, 6);

    // One price is a point, not yet a lowest and a highest.
    let stats = price_stats(&stops, Period::Year(2025), day(TODAY));
    assert_eq!(stats.points.len(), 1);
    assert_eq!((stats.lowest_pump, stats.highest_paid), (None, None));
    // Only free fuel: no line.
    let free = [priced(1, "2026-05-10", "CHF", "diesel", "0", "0")];
    let stats = price_stats(&free, Period::All, day(TODAY));
    assert_eq!(
        (stats.currency, stats.points.len(), stats.left_out.free),
        (None, 0, 1)
    );
}

/// A voucher for the whole amount: 0 paid at a normal price at the pump.
#[test]
fn a_voucher_has_a_pump_price_and_no_paid_price() {
    let mut stops = prices();
    stops.push(priced(12, "2026-12-01", "CHF", "diesel", "1.7", "0"));
    let stats = price_stats(&stops, Period::Last12Months, day(TODAY));
    let last = stats.points.last().unwrap();
    assert_eq!((last.id, last.paid_price_per_l), (12, None));
    assert_eq!(last.pump_price_per_l.to_string(), "1.700");
    // It is the lowest price at the pump; the prices paid are as without it.
    assert_eq!((stats.lowest_pump, stats.highest_pump), (Some(5), Some(4)));
    assert_eq!((stats.lowest_paid, stats.highest_paid), (Some(1), Some(2)));
    assert_eq!(stats.left_out.free, 3);

    // Two prices at the pump, one paid: a lowest and a highest of the first only.
    let two = [
        priced(1, "2026-05-10", "CHF", "petrol", "1.8", "72"),
        priced(2, "2026-06-10", "CHF", "petrol", "1.7", "0"),
    ];
    let stats = price_stats(&two, Period::All, day(TODAY));
    assert_eq!((stats.lowest_pump, stats.highest_pump), (Some(1), Some(0)));
    assert_eq!((stats.lowest_paid, stats.highest_paid), (None, None));
}

/// A small generator with a fixed seed: the same stops on every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % sides
    }
}

/// Many stops of every kind: partial fills, unknown readings, missing stops, days without and with
/// two stops, two at the same instant.
fn many<Id>(count: u32, id: impl Fn(u32) -> Id) -> Vec<ConsumptionStop<Id>> {
    let mut dice = Dice(7);
    let mut date = day("2002-01-03");
    let mut odometer = 20_000;
    (0..count)
        .map(|number| {
            if number % 7 != 3 {
                date += Duration::days(i64::try_from(dice.roll(4)).unwrap());
            }
            odometer += i64::try_from(dice.roll(700)).unwrap();
            let twin = number % 7 == 3 || number % 7 == 2;
            ConsumptionStop {
                id: id(number),
                occurred_at: at(date)
                    + Duration::minutes(if twin { 0 } else { i64::from(number % 5) }),
                local_date: date,
                odometer_km: (!twin && dice.roll(9) > 0).then(|| Decimal::from(odometer)),
                is_full: dice.roll(5) > 0,
                missed_previous: dice.roll(40) == 0,
                volume_l: Decimal::new(i64::try_from(dice.roll(60_000)).unwrap() + 1000, 3),
                paid_total_vehicle: Decimal::new(i64::try_from(dice.roll(12_000)).unwrap(), 2),
            }
        })
        .collect()
}

const PERIODS: [Period; 6] = [
    Period::Last3Months,
    Period::Last12Months,
    Period::Year(2002),
    Period::Year(2003),
    Period::Year(2004),
    Period::All,
];

#[test]
fn the_numbers_are_those_of_the_summaries() {
    let stops = many(900, |number| number);
    let purchase = Some(FullAtPurchase {
        date: None,
        odometer_km: dec("19000"),
    });
    let last = stop_dates(&stops).unwrap().to;
    assert!(last.year() >= 2004);
    let years = year_summaries(&stops, purchase);
    let costs = cost_years::<u32, u8>(&stops, &[], purchase);
    for today in [day("2003-07-31"), day("2004-02-29"), last] {
        for period in PERIODS {
            let found = totals(&stops, purchase, period, today);
            let name = format!("{period:?} on {today}");
            // The span as `period_summary` gives it ...
            let expected = match period {
                Period::Last12Months => {
                    period_summary(&stops, Some(year_before(today)), Some(today), purchase)
                }
                Period::Year(year) => years
                    .iter()
                    .find(|y| y.year == year)
                    .unwrap()
                    .summary
                    .clone(),
                Period::All => period_summary(&stops, None, None, purchase),
                Period::Last3Months => {
                    let span = found.range.span.unwrap();
                    period_summary(&stops, Some(span.from), Some(span.to), purchase)
                }
            };
            assert_eq!(found.summary, expected, "{name}");
            // ... each bucket too, and together they are the span.
            let mut sum = (0, Decimal::ZERO, Decimal::ZERO, 0, Decimal::ZERO);
            for bucket in &found.buckets {
                let (from, to) = (bucket.bucket.from, bucket.bucket.to);
                let alone = period_summary(&stops, Some(from), Some(to), purchase);
                assert_eq!(bucket.summary, alone, "{name}, {from} to {to}");
                sum.0 += alone.stop_count;
                sum.1 += alone.cost_vehicle;
                sum.2 += alone.volume_l;
                sum.3 += alone.segment_count;
                sum.4 += alone.distance_km;
            }
            if found.range.grain != Grain::Entries {
                let all = &found.summary;
                assert_eq!(
                    sum,
                    (
                        all.stop_count,
                        all.cost_vehicle,
                        all.volume_l,
                        all.segment_count,
                        all.distance_km
                    ),
                    "{name}"
                );
            }
            // The months of a year are those of the page "Costs".
            if let Period::Year(year) = period {
                let months = &costs.iter().find(|y| y.year == year).unwrap().months;
                for (bucket, month) in found.buckets.iter().zip(months) {
                    assert_eq!(
                        (
                            bucket.summary.stop_count,
                            bucket.summary.volume_l,
                            bucket.summary.cost_vehicle
                        ),
                        (month.stop_count, month.volume_l, month.fuel),
                        "{name}"
                    );
                }
            }
            // What is shown of the consumption is what counts for it.
            let stats = consumption_stats(&stops, purchase, period, today);
            assert_eq!(stats.totals, found, "{name}");
            assert_eq!(stats.points.len(), found.summary.segment_count, "{name}");
            let litres: Decimal = stats.points.iter().map(|point| point.volume_l).sum();
            assert_eq!(litres, found.summary.segment_volume_l, "{name}");
            assert_eq!(
                stats.summer.segment_count + stats.winter.segment_count,
                found.summary.segment_count,
                "{name}"
            );
        }
    }
}

fn price_stops<Id>(
    stops: &[ConsumptionStop<Id>],
    id: impl Fn(&Id) -> Id,
) -> Vec<PriceStop<Id, u8, u8>> {
    stops
        .iter()
        .enumerate()
        .map(|(number, stop)| PriceStop {
            id: id(&stop.id),
            occurred_at: stop.occurred_at,
            local_date: stop.local_date,
            odometer_km: stop.odometer_km,
            currency: u8::from(number % 11 == 0),
            fuel: u8::from(number % 17 == 0),
            pump_price_per_l: if number % 19 == 0 {
                Decimal::ZERO
            } else {
                Decimal::new(1500 + i64::try_from(number % 400).unwrap(), 3)
            },
            paid_total: stop.paid_total_vehicle,
            volume_l: stop.volume_l,
        })
        .collect()
}

/// The same stops with a discount on every second one.
fn saving_stops<Id>(
    stops: &[ConsumptionStop<Id>],
    copy: impl Fn(&Id) -> Id,
) -> Vec<SavingStop<Id>> {
    stops
        .iter()
        .enumerate()
        .map(|(number, stop)| SavingStop {
            id: copy(&stop.id),
            occurred_at: stop.occurred_at,
            local_date: stop.local_date,
            odometer_km: stop.odometer_km,
            paid_vehicle: stop.paid_total_vehicle,
            has_discount: number % 2 == 0,
            savings: Savings {
                discount: Decimal::from(number % 2),
                rest: Decimal::ZERO,
            },
        })
        .collect()
}

#[test]
fn the_order_of_the_stops_never_matters() {
    let stops = many(400, |number| number);
    let prices = price_stops(&stops, |id| *id);
    let today = stop_dates(&stops).unwrap().to;
    // Reversed, and dealt into three piles.
    let mut shuffled = stops.clone();
    shuffled.sort_by_key(|stop| (stop.id % 3, u32::MAX - stop.id));
    let mut shuffled_prices = prices.clone();
    shuffled_prices.sort_by_key(|stop| (stop.id % 3, u32::MAX - stop.id));
    for period in PERIODS {
        assert_eq!(
            consumption_stats(&stops, None, period, today),
            consumption_stats(&shuffled, None, period, today),
            "{period:?}"
        );
        assert_eq!(
            fuel_cost_stats(&stops, None, period, today, 2),
            fuel_cost_stats(&shuffled, None, period, today, 2),
            "{period:?}"
        );
        assert_eq!(
            stop_stats(&stops, None, period, today),
            stop_stats(&shuffled, None, period, today),
            "{period:?}"
        );
        assert_eq!(
            distance_stats(&stops, None, period, today),
            distance_stats(&shuffled, None, period, today),
            "{period:?}"
        );
        assert_eq!(
            price_stats(&prices, period, today),
            price_stats(&shuffled_prices, period, today),
            "{period:?}"
        );
    }
}

thread_local! {
    /// What the statistics did with IDs in this thread.
    static WORK: Cell<u64> = const { Cell::new(0) };
}

fn count() {
    WORK.with(|work| work.set(work.get() + 1));
}

/// An ID that counts every time it is compared or copied.
#[derive(Debug)]
struct Counted(u32);

impl Clone for Counted {
    fn clone(&self) -> Self {
        count();
        Self(self.0)
    }
}

impl PartialEq for Counted {
    fn eq(&self, other: &Self) -> bool {
        count();
        self.0 == other.0
    }
}

impl Eq for Counted {}

impl PartialOrd for Counted {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Counted {
    fn cmp(&self, other: &Self) -> Ordering {
        count();
        self.0.cmp(&other.0)
    }
}

/// Every statistic for every period over `count` stops: how often an ID was compared or copied, and
/// how many points, entries and buckets came out.
fn work(count: u32) -> (u64, usize) {
    let mut stops = many(count, Counted);
    stops.reverse();
    let prices = price_stops(&stops, |id| Counted(id.0));
    let savings = saving_stops(&stops, |id| Counted(id.0));
    let today = stop_dates(&stops).unwrap().to;
    WORK.with(|work| work.set(0));
    let mut size = 0;
    for period in [
        Period::Last3Months,
        Period::Last12Months,
        Period::Year(today.year()),
        Period::All,
    ] {
        let consumption = consumption_stats(&stops, None, period, today);
        size +=
            consumption.points.len() + consumption.void.len() + consumption.totals.buckets.len();
        size += fuel_cost_stats(&stops, None, period, today, 2)
            .entries
            .len();
        size += stop_stats(&stops, None, period, today).entries.len();
        size += price_stats(&prices, period, today).points.len();
        size += saving_stats(&savings, period, today).entries.len();
        size += distance_stats(&stops, None, period, today).entries.len();
    }
    (WORK.with(Cell::get), size)
}

/// The guard of the concept: ten years are 500 to 1,500 stops, and one pass per statistic is cheap as long
/// as it stays one pass. No clock, so a busy machine cannot break it: the work is counted on the IDs.
/// Every stretch, point and entry copies its ID, every search for a stop compares IDs, and every sort
/// compares them for stops at the same instant; so calculating the stretches once per point or per
/// bucket, or looking up stops one by one, makes the count grow with the square (25 times for 5 times
/// the stops). What it cannot see: a loop that only reads dates or numbers.
#[test]
fn five_times_the_stops_are_five_times_the_work() {
    let (small, small_size) = work(1000);
    let (large, large_size) = work(5000);
    assert!(small > 1000 && small_size > 100, "{small} for {small_size}");
    assert!(large_size > 3 * small_size, "{small_size} and {large_size}");
    // Linear is 5 times, n log n about 6; the square would be 25.
    assert!(
        large < 8 * small,
        "{small} for 1000 stops, {large} for 5000"
    );
}

/// Each tile of the overview over `count` stops, every third with a cost: how often an ID was compared or
/// copied for it. One by one, so that no cheap tile hides an expensive one. The one of the savings is not here:
/// it is one pass that touches no ID at all, and its page is above.
fn tile_work(count: u32) -> Vec<(&'static str, u64)> {
    let mut stops = many(count, Counted);
    stops.reverse();
    let prices = price_stops(&stops, |id| Counted(id.0));
    let today = stop_dates(&stops).unwrap().to;
    let costs: Vec<_> = stops
        .iter()
        .step_by(3)
        .map(|stop| DatedCost {
            local_date: stop.local_date,
            category: stop.local_date.day() % 5,
            amount_vehicle: Some(stop.paid_total_vehicle),
        })
        .collect();
    let counted = |name, there: &dyn Fn() -> bool| {
        WORK.with(|work| work.set(0));
        assert!(there(), "{name} has its number");
        (name, WORK.with(Cell::get))
    };
    vec![
        counted("mean", &|| mean_tile(&stops, None, today).missing.is_none()),
        counted("since", &|| since_tile(&stops, today).missing.is_none()),
        counted("recent", &|| recent_tile(&stops, today).missing.is_none()),
        counted("price", &|| price_tile(&prices, today).missing.is_none()),
        counted("fuel_month", &|| {
            fuel_month_tile(&stops, None, today, 2).missing.is_none()
        }),
        counted("per_tank", &|| {
            per_tank_tile(&stops, None, today).missing.is_none()
        }),
        counted("year_compare", &|| {
            year_compare_tile(&stops, None, today).missing.is_none()
        }),
        counted("distance", &|| {
            distance_tile(&stops, None, today).missing.is_none()
        }),
        // Every year of the vehicle is calculated for it, and more stops are more years.
        counted("cost", &|| {
            cost_tile(&stops, &costs, None, today)
                .per_km_missing
                .is_none()
        }),
    ]
}

/// The same guard for the tiles, which every opening of the overview calculates.
#[test]
fn a_tile_is_linear_too() {
    for ((name, small), (_, large)) in tile_work(1000).into_iter().zip(tile_work(5000)) {
        assert!(small > 100, "{name}: {small} for 1000 stops");
        assert!(
            large < 8 * small,
            "{name}: {small} for 1000 stops, {large} for 5000"
        );
    }
}
