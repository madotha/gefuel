//! The kilometres of a period: tables of cases worked out by hand. All data is made up.

use gefuel_calc::plans::{Odometer, Reading};
use gefuel_calc::stats::{BucketKey, BucketState, Clock, Grain, Period};
use gefuel_calc::{
    ConsumptionStop, DistanceStats, FullAtPurchase, TileMissing, distance_stats, distance_tile,
    year_summaries,
};
use rust_decimal::Decimal;
use time::{Date, Month, OffsetDateTime, Time};

/// `2026-03-31`.
fn day(text: &str) -> Date {
    let mut parts = text.split('-');
    let mut next = || parts.next().unwrap();
    let year = next().parse().unwrap();
    let month = Month::try_from(next().parse::<u8>().unwrap()).unwrap();
    Date::from_calendar_date(year, month, next().parse().unwrap()).unwrap()
}

fn stop(id: u32, date: &str, odometer: Option<i64>) -> ConsumptionStop<u32> {
    ConsumptionStop {
        id,
        occurred_at: OffsetDateTime::new_utc(day(date), Time::from_hms(9, 0, 0).unwrap()),
        local_date: day(date),
        odometer_km: odometer.map(Decimal::from),
        is_full: true,
        missed_previous: false,
        volume_l: Decimal::from(40),
        paid_total_vehicle: Decimal::from(70),
    }
}

/// | Way | Kilometres | Ends in |
/// |---|---|---|
/// | 1 to 2 | 600 | 2025 Q1, from the last quarter of 2024 |
/// | 2 to 3 | 900 | 2025 Q2 |
/// | 3 to 5 | 1500, the stop between has no reading | 2025 Q4 |
/// | 5 to 6 | 0, the same reading | 2025 Q4 |
/// | 6 to 7 | 700, a stop before it is missing | 2026 Q1 |
/// | 7 to 8 | 300 | 2026 Q1 |
fn vehicle() -> Vec<ConsumptionStop<u32>> {
    vec![
        stop(1, "2024-12-01", Some(10_000)),
        stop(2, "2025-01-20", Some(10_600)),
        stop(3, "2025-06-30", Some(11_500)),
        stop(4, "2025-08-15", None),
        stop(5, "2025-10-01", Some(13_000)),
        stop(6, "2025-12-31", Some(13_000)),
        ConsumptionStop {
            missed_previous: true,
            ..stop(7, "2026-01-01", Some(13_700))
        },
        stop(8, "2026-03-05", Some(14_000)),
    ]
}

fn stats(period: Period, today: &str) -> DistanceStats<u32> {
    distance_stats(&vehicle(), None, period, day(today))
}

fn km(value: Option<Decimal>) -> Option<i64> {
    value.map(|value| i64::try_from(value).unwrap())
}

/// Quarter or year, state, kilometres.
fn bars(found: &DistanceStats<u32>) -> Vec<(String, BucketState, Option<i64>)> {
    found
        .buckets
        .iter()
        .map(|found| {
            let key = match found.bucket.key {
                BucketKey::Quarter { year, quarter } => format!("{year}-Q{quarter}"),
                BucketKey::Year(year) => year.to_string(),
                BucketKey::Month { .. } => panic!("never a month"),
            };
            (key, found.bucket.state, km(found.driven.km))
        })
        .collect()
}

#[test]
fn a_way_belongs_where_it_ends() {
    use BucketState::{Ahead, BeforeFirst, Over, Running};
    let bar = |key: &str, state, km| (key.to_owned(), state, km);
    // The last 12 months touch five quarters. The third of 2025 has a stop and no reading: not known, not 0.
    let found = stats(Period::Last12Months, "2026-03-08");
    assert_eq!(found.range.grain, Grain::Quarters);
    assert_eq!(
        bars(&found),
        [
            bar("2025-Q1", Over, None),
            bar("2025-Q2", Over, Some(900)),
            bar("2025-Q3", Over, None),
            bar("2025-Q4", Over, Some(1500)),
            bar("2026-Q1", Running, Some(1000)),
        ]
    );
    let first = found.buckets[0].bucket;
    assert_eq!(
        (first.from, first.to),
        (day("2025-03-08"), day("2025-03-31"))
    );
    let last = found.buckets[4].bucket;
    assert_eq!((last.from, last.to), (day("2026-01-01"), day("2026-03-08")));
    assert_eq!(
        (km(found.driven.km), found.driven.way_count),
        (Some(3400), 5)
    );
    assert_eq!(found.without_reading, 1);
    assert_eq!(found.entries, []);
    // From 20 January 2025 to 5 March 2026, 409 days: the first way began before the period.
    assert_eq!(
        (found.from, found.to),
        (Some(day("2025-01-20")), Some(day("2026-03-05")))
    );
    assert_eq!(found.km_per_day, Some(Decimal::new(83, 1)));

    // A year has its four quarters.
    assert_eq!(
        bars(&stats(Period::Year(2026), "2026-03-08")),
        [
            bar("2026-Q1", Running, Some(1000)),
            bar("2026-Q2", Ahead, None),
            bar("2026-Q3", Ahead, None),
            bar("2026-Q4", Ahead, None),
        ]
    );
    assert_eq!(
        bars(&stats(Period::Year(2024), "2026-03-08"))[2..],
        [
            bar("2024-Q3", BeforeFirst, None),
            bar("2024-Q4", Over, None)
        ]
    );
    // Three calendar years: years.
    assert_eq!(
        bars(&stats(Period::All, "2026-03-08")),
        [
            bar("2024", Over, None),
            bar("2025", Over, Some(3000)),
            bar("2026", Running, Some(1000)),
        ]
    );
    // A stop dated ahead: its quarter is "so far".
    let mut stops = vehicle();
    stops.push(stop(9, "2026-04-01", Some(14_100)));
    let found = distance_stats(&stops, None, Period::Year(2026), day("2026-03-31"));
    assert_eq!(bars(&found)[1], bar("2026-Q2", Running, Some(100)));
}

#[test]
fn three_months_are_shown_way_by_way() {
    let found = stats(Period::Last3Months, "2026-03-08");
    let ways: Vec<_> = found
        .entries
        .iter()
        .map(|way| (way.start_id, way.end_id, km(Some(way.distance_km)).unwrap()))
        .collect();
    assert_eq!(
        ways,
        [(Some(5), 6, 0), (Some(6), 7, 700), (Some(7), 8, 300)]
    );
    assert_eq!(found.buckets, []);
    assert_eq!(km(found.driven.km), Some(1000));
}

/// Kilometres that would miss some are not compared.
#[test]
fn a_span_is_compared_when_the_readings_go_back_to_its_first_day() {
    for (period, today, expected) in [
        // 8 March 2024 to 7 March 2025: the first reading is of December.
        (Period::Last12Months, "2026-03-08", None),
        // 1 December 2024 to the same day a year later, both included.
        (Period::Last12Months, "2026-12-02", Some(3000)),
        (Period::Last12Months, "2026-12-01", None),
        // Up to 8 March 2025.
        (Period::Year(2026), "2026-03-08", Some(600)),
        (Period::Year(2025), "2026-03-08", None),
        // From October to December 2025, a year after no way at all.
        (Period::Last3Months, "2026-12-31", Some(1500)),
        (Period::Last3Months, "2026-09-10", Some(900)),
        // January to April 2025: no way ends there.
        (Period::Last3Months, "2026-04-30", None),
        (Period::All, "2026-03-08", None),
    ] {
        let found = stats(period, today).compared.and_then(|found| found.km);
        assert_eq!(km(found), expected, "{period:?} on {today}");
    }
}

#[test]
fn what_is_no_way() {
    let today = day("2026-12-29");
    let first = stop(1, "2026-11-01", Some(1000));
    let purchase = |date: Option<&str>, km: i64| {
        Some(FullAtPurchase {
            date: date.map(day),
            odometer_km: Decimal::from(km),
        })
    };
    // (stops, purchase with a full tank, kilometres, from)
    #[rustfmt::skip]
    let cases = [
        (vec![], None, None, None),
        (vec![], purchase(None, 5), None, None),
        (vec![first.clone()], None, None, None),
        (vec![first.clone(), stop(2, "2026-12-01", None)], None, None, None),
        (vec![first.clone()], purchase(Some("2026-10-01"), 400), Some(600), Some("2026-10-01")),
        // Bought on a day nobody entered.
        (vec![first.clone()], purchase(None, 400), Some(600), None),
        // A stop contradicts the purchase: it does not count.
        (vec![first.clone()], purchase(None, 1001), None, None),
        (vec![first.clone()], purchase(Some("2026-11-02"), 400), None, None),
        // A new instrument that begins at 0 again: nothing is known up to its first reading, and nothing is taken off.
        (vec![first.clone(), stop(2, "2026-11-10", Some(1500)), stop(3, "2026-11-20", Some(20)),
              stop(4, "2026-12-10", Some(320))], None, Some(800), Some("2026-11-01")),
    ];
    for (stops, purchase, expected, from) in cases {
        let found = distance_stats(&stops, purchase, Period::Last12Months, today);
        let name = format!("{} stops, {purchase:?}", stops.len());
        assert_eq!(km(found.driven.km), expected, "{name}");
        assert_eq!(found.from, from.map(day), "{name}");
    }
}

/// The kilometres begin on a day nobody entered: no day is named before which there was no reading.
#[test]
fn a_purchase_without_a_date_is_no_first_reading() {
    let today = day("2026-12-29");
    let stops = [
        stop(1, "2026-02-01", Some(1000)),
        stop(2, "2026-11-01", Some(1500)),
    ];
    let bought = |date: Option<&str>, km| FullAtPurchase {
        date: date.map(day),
        odometer_km: Decimal::from(km),
    };
    for (purchase, first) in [
        (None, Some("2026-02-01")),
        (Some(bought(Some("2026-01-10"), 400)), Some("2026-01-10")),
        (Some(bought(None, 400)), None),
        // It does not count, so the first stop begins.
        (Some(bought(None, 1001)), Some("2026-02-01")),
    ] {
        let page = distance_stats(&stops, purchase, Period::Last12Months, today);
        assert_eq!(page.first_reading, first.map(day), "{purchase:?}");
        let tile = distance_tile(&stops, purchase, today);
        assert_eq!(tile.period.unwrap().since, first.map(day), "{purchase:?}");
    }
}

#[test]
fn kilometres_per_day_need_two_weeks() {
    let per_day = |to: &str, purchase| {
        let stops = [stop(1, "2026-11-01", Some(1000)), stop(2, to, Some(1500))];
        let found = distance_stats(&stops, purchase, Period::Last12Months, day("2026-12-29"));
        found.km_per_day.map(|value| value.to_string())
    };
    assert_eq!(per_day("2026-11-14", None), None);
    assert_eq!(per_day("2026-11-15", None).as_deref(), Some("35.7"));
    // The way from a purchase without a date is in the kilometres, not in those per day.
    let purchase = Some(FullAtPurchase {
        date: None,
        odometer_km: Decimal::ZERO,
    });
    assert_eq!(per_day("2026-11-15", purchase).as_deref(), Some("35.7"));
}

/// From the newest reading back to the latest one that is at least 90 days older.
#[test]
fn a_year_is_estimated_from_readings_90_days_apart() {
    let today = "2026-12-29";
    // (readings, kilometres of a year, taken from)
    #[rustfmt::skip]
    #[allow(clippy::type_complexity)]
    let cases: [(&[(&str, i64)], Option<(i64, &str, &str)>); 14] = [
        (&[], None),
        // 89 days, 90 days: 900 km in 90 days are 3650 a year.
        (&[("2026-10-01", 1000), ("2026-12-29", 1900)], None),
        (&[("2026-09-30", 1000), ("2026-12-29", 1900)], Some((3650, "2026-09-30", "2026-12-29"))),
        // Never from two weeks: back to the reading that is 90 days older, 8140 km in 348 days.
        (&[("2026-01-01", 1000), ("2026-12-01", 9000), ("2026-12-15", 9140)], Some((8538, "2026-01-01", "2026-12-15"))),
        // The latest of those that are, not the first of all.
        (&[("2026-01-01", 0), ("2026-09-01", 1000), ("2026-09-30", 1100), ("2026-10-01", 1200), ("2026-12-29", 2000)],
            Some((3650, "2026-09-30", "2026-12-29"))),
        // The newest is 90 days old, and 91: that is not today's pace.
        (&[("2026-07-02", 1000), ("2026-09-30", 1900)], Some((3650, "2026-07-02", "2026-09-30"))),
        (&[("2026-07-01", 1000), ("2026-09-29", 1900)], None),
        (&[("2025-12-15", 1000), ("2026-12-15", 13_000)], Some((12_000, "2025-12-15", "2026-12-15"))),
        // 400 days apart, and 401: that would be the mean of years.
        (&[("2025-11-24", 1000), ("2026-12-29", 5000)], Some((3650, "2025-11-24", "2026-12-29"))),
        (&[("2025-11-23", 1000), ("2026-12-29", 5000)], None),
        // The newer ones are too near to help.
        (&[("2025-11-23", 1000), ("2026-10-01", 4000), ("2026-12-29", 5000)], None),
        // Parked: no 0 as an estimate.
        (&[("2026-08-01", 5000), ("2026-11-01", 5000), ("2026-12-01", 5000)], None),
        // Parked for a month: the months before count, too, 4000 km in 334 days.
        (&[("2026-01-01", 1000), ("2026-11-01", 5000), ("2026-12-01", 5000)], Some((4371, "2026-01-01", "2026-12-01"))),
        // A reading after today does not count.
        (&[("2026-10-01", 1000), ("2026-12-29", 1900), ("2027-01-02", 2000)], None),
    ];
    for (readings, expected) in cases {
        let odometer = Odometer::new(
            readings
                .iter()
                .map(|(date, km)| Reading {
                    date: day(date),
                    km: Decimal::from(*km),
                })
                .collect(),
            day(today),
        );
        let found = odometer.year(day(today));
        assert_eq!(
            found.map(|found| (
                km(Some(found.km)).unwrap(),
                found.readings.from,
                found.readings.to
            )),
            expected.map(|(km, from, to)| (km, day(from), day(to))),
            "{readings:?}"
        );
    }
}

#[test]
fn an_archived_vehicle_ends_with_the_archive() {
    let clock = Clock {
        today: day("2026-12-29"),
        archived_on: Some(day("2026-05-10")),
    };
    let found = distance_stats(&vehicle(), None, Period::Year(2026), clock);
    let states: Vec<_> = found.buckets.iter().map(|b| b.bucket.state).collect();
    assert_eq!(
        states,
        [
            BucketState::Over,
            BucketState::Over,
            BucketState::AfterArchive,
            BucketState::AfterArchive
        ]
    );
    // Up to 10 May of the year before.
    assert_eq!(km(found.compared.unwrap().km), Some(600));
    let all = distance_stats(&vehicle(), None, Period::All, clock);
    assert_eq!(all.range.span.unwrap().to, day("2026-05-10"));
}

#[test]
fn page_tile_and_years_agree() {
    let stops = vehicle();
    let purchase = Some(FullAtPurchase {
        date: Some(day("2024-11-01")),
        odometer_km: Decimal::from(9_500),
    });
    for purchase in [None, purchase] {
        for year in year_summaries(&stops, purchase) {
            let page = distance_stats(&stops, purchase, Period::Year(year.year), day("2026-03-08"));
            assert_eq!(page.driven.km, year.driven_km, "{}", year.year);
            // The quarters together are the year.
            let quarters: Decimal = page.buckets.iter().filter_map(|b| b.driven.km).sum();
            assert_eq!(
                quarters,
                year.driven_km.unwrap_or_default(),
                "{}",
                year.year
            );
        }
        for today in [
            "2024-12-01",
            "2025-02-28",
            "2025-12-30",
            "2026-03-08",
            "2028-02-29",
        ] {
            let page = distance_stats(&stops, purchase, Period::Last12Months, day(today));
            let tile = distance_tile(&stops, purchase, day(today));
            assert_eq!(
                (tile.km, tile.way_count),
                (page.driven.km, page.driven.way_count),
                "{today}"
            );
            assert_eq!(tile.missing.is_none(), tile.km.is_some(), "{today}");
        }
    }
}

#[test]
fn the_tile_says_what_is_missing() {
    let today = day("2026-12-29");
    let tile = |stops: &[_]| {
        let tile = distance_tile(stops, None, today);
        (tile.missing, tile.period.unwrap().since)
    };
    let stops = [
        stop(1, "2026-10-01", None),
        stop(2, "2026-11-01", Some(1000)),
        stop(3, "2026-12-01", Some(1500)),
    ];
    assert_eq!(tile(&[]), (Some(TileMissing::Stop), None));
    let readings = Some(TileMissing::Readings);
    assert_eq!(tile(&stops[..1]), (readings, None));
    // Since the first reading, not since the first stop.
    let since = Some(day("2026-11-01"));
    assert_eq!(tile(&stops[..2]), (readings, since));
    assert_eq!(tile(&stops), (None, since));
}
