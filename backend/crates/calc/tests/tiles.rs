//! The tiles of the overview: what each one says when a number is missing, how many points it has, and that its number
//! is that of the page behind it. All data is made up.

use gefuel_calc::stats::{
    BucketState, Clock, Period, PriceStop, consumption_stats, fuel_cost_stats, price_stats,
    stop_stats,
};
use gefuel_calc::{
    ConsumptionStop, DatedCost, TileMissing, TilePeriod, cost_tile, cost_years, fuel_month_tile,
    mean_tile, per_tank_tile, price_tile, recent_tile, since_tile, year_compare_tile,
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

fn dec(text: &str) -> Decimal {
    text.parse().unwrap()
}

fn text(value: Option<Decimal>) -> Option<String> {
    value.map(|value| value.normalize().to_string())
}

/// A full stop of 40 L.
fn stop(id: u32, date: &str, odometer: Option<i64>, paid: &str) -> ConsumptionStop<u32> {
    ConsumptionStop {
        id,
        occurred_at: OffsetDateTime::new_utc(day(date), Time::from_hms(9, 0, 0).unwrap()),
        local_date: day(date),
        odometer_km: odometer.map(Decimal::from),
        is_full: true,
        missed_previous: false,
        volume_l: dec("40"),
        paid_total_vehicle: dec(paid),
    }
}

fn cost(date: &str, amount: Option<&str>) -> DatedCost<&'static str> {
    DatedCost {
        local_date: day(date),
        category: "service",
        amount_vehicle: amount.map(dec),
    }
}

/// `price` at the pump, paid like that; `0`: free.
fn price(id: u32, date: &str, currency: &'static str, fuel: u8, at_pump: &str) -> Price {
    PriceStop {
        id,
        occurred_at: OffsetDateTime::new_utc(day(date), Time::from_hms(9, 0, 0).unwrap()),
        local_date: day(date),
        odometer_km: None,
        currency,
        fuel,
        pump_price_per_l: dec(at_pump),
        paid_total: dec(at_pump) * dec("40"),
        volume_l: dec("40"),
    }
}
type Price = PriceStop<u32, &'static str, u8>;

/// From, to, since.
fn dates(period: Option<TilePeriod>) -> (String, String, Option<String>) {
    let TilePeriod { span, since } = period.unwrap();
    (
        span.from.to_string(),
        span.to.to_string(),
        since.map(|date| date.to_string()),
    )
}

fn between(from: &str, to: &str, since: Option<&str>) -> (String, String, Option<String>) {
    (from.to_owned(), to.to_owned(), since.map(str::to_owned))
}

/// A stop on the 10th of every month from November 2024 to December 2026, 500 km and 50 + n apart.
fn two_years() -> Vec<ConsumptionStop<u32>> {
    (0..26)
        .map(|n| {
            let (year, month) = (2024 + (n + 10) / 12, (n + 10) % 12 + 1);
            stop(
                n,
                &format!("{year}-{month}-10"),
                Some(10_000 + i64::from(n) * 500),
                &(50 + n).to_string(),
            )
        })
        .collect()
}

#[test]
fn without_a_stop_every_tile_says_so() {
    let (none, today) = (Vec::<ConsumptionStop<u32>>::new(), day("2026-12-29"));
    let missing = Some(TileMissing::Stop);
    assert_eq!(mean_tile(&none, None, today).missing, missing);
    let since = since_tile(&none, today);
    assert_eq!(
        (since.missing, since.days, since.period),
        (missing, None, None)
    );
    assert_eq!(recent_tile(&none, today).missing, missing);
    assert_eq!(price_tile(&Vec::<Price>::new(), today).missing, missing);
    let months = fuel_month_tile(&none, None, today, 2);
    assert_eq!((months.missing, months.per_month), (missing, None));
    assert_eq!(months.points, []);
    assert_eq!(per_tank_tile(&none, None, today).missing, missing);
    assert_eq!(year_compare_tile(&none, None, today).missing, missing);
}

#[test]
fn a_young_log_says_what_it_needs() {
    let today = day("2026-12-29");
    let mut stops = vec![stop(1, "2026-11-20", Some(1000), "80")];
    let since = Some("2026-11-20");
    let mean = mean_tile(&stops, None, today);
    assert_eq!(mean.missing, Some(TileMissing::FullTanks));
    assert_eq!(
        dates(mean.period),
        between("2025-12-29", "2026-12-29", since)
    );
    assert_eq!(since_tile(&stops, today).days, Some(39));
    // Nothing paid in the last 30 days is a number.
    let recent = recent_tile(&stops, today);
    assert_eq!((recent.missing, recent.summary.stop_count), (None, 0));
    assert_eq!(
        dates(recent.period),
        between("2026-11-30", "2026-12-29", None)
    );
    // The months there are have their bars.
    let months = fuel_month_tile(&stops, None, today, 2);
    assert_eq!(months.missing, Some(TileMissing::Months));
    assert_eq!((months.months, months.points.len()), (2, 2));
    let tank = |stops: &[_]| {
        let tile = per_tank_tile(stops, None, today);
        (tile.missing, text(tile.km), tile.count)
    };
    assert_eq!(tank(&stops), (Some(TileMissing::Stops), None, 0));
    stops.push(stop(2, "2026-12-01", None, "80"));
    stops.push(stop(3, "2026-12-29", None, "80"));
    assert_eq!(tank(&stops), (Some(TileMissing::Readings), None, 0));
    stops.push(stop(4, "2026-12-29", Some(1600), "80"));
    stops.push(stop(5, "2026-12-29", Some(1650), "80"));
    assert_eq!(tank(&stops), (None, Some("50".to_owned()), 1));
    assert_eq!(mean_tile(&stops, None, today).missing, None);
    // Dated tomorrow, in another time zone: today.
    assert_eq!(since_tile(&stops, day("2026-12-28")).days, Some(0));
}

#[test]
fn fuel_per_month_has_twelve_bars_at_most() {
    let stops = two_years();
    let tile = fuel_month_tile(&stops, None, day("2026-12-29"), 2);
    let month = |at: usize| tile.points[at].bucket;
    assert_eq!(tile.points.len(), 12);
    // Not December 2025, of which three days belong to the period.
    assert_eq!(month(0).from, day("2026-01-01"));
    assert_eq!(
        (month(11).to, month(11).state),
        (day("2026-12-29"), BucketState::Running)
    );
    // 64 to 75 in 2026: 834 by 12.
    assert_eq!(
        (tile.months, text(tile.per_month)),
        (12, Some("69.5".to_owned()))
    );
    assert_eq!(tile.missing, None);
    // From the month of the first stop on.
    let young = fuel_month_tile(&stops, None, day("2025-01-31"), 2);
    let first = young.points[0].bucket.from;
    assert_eq!((young.points.len(), first), (3, day("2024-11-01")));
    assert_eq!(young.missing, None);
}

#[test]
fn a_year_is_compared_only_with_a_whole_span() {
    let stops = two_years();
    let tile = |today: &str, stops: &[ConsumptionStop<u32>]| {
        let found = year_compare_tile(stops, None, day(today));
        let before = found.compared.map(|(span, summary)| {
            assert_eq!(span.from.ordinal(), 1);
            (
                span.to.to_string(),
                text(Some(summary.cost_vehicle)).unwrap(),
            )
        });
        (
            text(Some(found.summary.cost_vehicle)).unwrap(),
            before,
            found.missing,
        )
    };
    let own = str::to_owned;
    // January to June: 64 to 69, and 52 to 57 the year before. The later stops of 2026 are not there yet.
    let half = &stops[..20];
    assert_eq!(
        tile("2026-06-10", half),
        (own("399"), Some((own("2025-06-10"), own("327"))), None)
    );
    // The day before the stop in June of last year.
    assert_eq!(
        tile("2026-06-09", &stops[..19]).1,
        Some((own("2025-06-09"), own("270")))
    );
    // The log began in November 2024: nothing to say in 2025.
    let year_before = Some(TileMissing::YearBefore);
    assert_eq!(
        tile("2025-03-31", &stops[..5]),
        (own("159"), None, year_before)
    );
    // On 1 January itself, and a day later.
    for (first, missing) in [("2025-01-01", None), ("2025-01-02", year_before)] {
        let stops = [
            stop(1, first, None, "10"),
            stop(2, "2026-02-01", None, "20"),
        ];
        let found = tile("2026-02-01", &stops);
        assert_eq!(
            (found.1.is_some(), found.2),
            (missing.is_none(), missing),
            "{first}"
        );
    }
    // Nothing paid in that span is a sum like any other, once the log goes back.
    let stops = [stop(1, "2024-12-31", None, "10")];
    assert_eq!(
        tile("2026-02-01", &stops),
        (own("0"), Some((own("2025-02-01"), own("0"))), None)
    );
}

#[test]
fn a_line_of_prices_has_one_currency_and_one_fuel() {
    let today = day("2026-12-29");
    let stops = [
        price(1, "2024-01-01", "CHF", 1, "1.6"),
        price(2, "2024-02-01", "CHF", 1, "1.7"),
        price(3, "2026-10-01", "EUR", 1, "1.5"),
        price(4, "2026-10-02", "CHF", 2, "2.1"),
        price(5, "2026-11-01", "CHF", 1, "1.8"),
        price(6, "2026-12-01", "CHF", 1, "0"),
    ];
    let line = |stops: &[Price]| {
        let tile = price_tile(stops, today);
        let ids: Vec<_> = tile.points.iter().map(|point| point.id).collect();
        (ids, tile.currency, tile.missing)
    };
    assert_eq!(line(&stops), (vec![1, 2, 5], Some("CHF"), None));
    let period = price_tile(&stops, today).period;
    assert_eq!(dates(period), between("2024-01-01", "2026-11-01", None));
    let few = Some(TileMissing::Prices);
    assert_eq!(line(&stops[2..3]), (vec![3], Some("EUR"), few));
    // Only free fuel.
    assert_eq!(line(&stops[5..]), (vec![], None, few));
    let many: Vec<_> = (0..9)
        .map(|n| price(n, &format!("2026-0{}-01", n + 1), "CHF", 1, "1.8"))
        .collect();
    assert_eq!(line(&many).0, [3, 4, 5, 6, 7, 8]);
}

#[test]
fn all_costs_need_a_cost_and_a_way() {
    let today = day("2026-12-29");
    let stops = [
        stop(1, "2026-03-01", Some(1000), "80"),
        stop(2, "2026-04-01", Some(1999), "70"),
        stop(3, "2026-05-01", Some(2000), "50"),
    ];
    // (stops, costs, total, km, per km, what is missing of the sum, of the cost per km)
    let insurance = [cost("2026-01-02", Some("300"))];
    let (all, readings) = (Some(TileMissing::Costs), Some(TileMissing::Readings));
    #[rustfmt::skip]
    #[allow(clippy::type_complexity)]
    let cases: [(&[_], &[_], &str, Option<&str>, Option<&str>, _, _); 6] = [
        // Fuel only: not a tile for this vehicle, whatever is known.
        (&stops, &[], "200", Some("1000"), Some("0.2"), all, all),
        (&stops, &insurance, "500", Some("1000"), Some("0.5"), None, None),
        (&stops[..2], &insurance, "450", Some("999"), None, None, Some(TileMissing::Distance)),
        (&stops[..1], &insurance, "380", None, None, None, readings),
        (&[], &insurance, "300", None, None, None, readings),
        // An entry of another year, without an amount: the vehicle has costs, and this year nothing yet.
        (&[], &[cost("2025-07-01", None)], "0", None, None, None, readings),
    ];
    for (stops, costs, total, km, per_km, missing, per_km_missing) in cases {
        let found = cost_tile(stops, costs, None, today);
        assert_eq!(
            (
                text(Some(found.sums.total())).unwrap().as_str(),
                text(found.driven_km).as_deref(),
                text(found.per_km).as_deref(),
                found.missing,
                found.per_km_missing
            ),
            (total, km, per_km, missing, per_km_missing),
            "{} stops, {costs:?}",
            stops.len()
        );
        assert_eq!(found.year, 2026);
    }
    // The log began with the insurance.
    let period = cost_tile(&stops, &insurance, None, today).period;
    assert_eq!(
        dates(period),
        between("2026-01-01", "2026-12-31", Some("2026-01-02"))
    );
    assert!(TileMissing::Costs.is_for_another_vehicle());
    assert!(!TileMissing::Readings.is_for_another_vehicle());
}

/// Every tile against the function behind its page, for the period the page opens with.
#[test]
fn tile_and_page_agree() {
    let stops = two_years();
    let costs = [
        cost("2024-12-05", Some("45")),
        cost("2026-02-05", Some("99.95")),
    ];
    let prices: Vec<Price> = stops
        .iter()
        .map(|stop| price(stop.id, &stop.local_date.to_string(), "CHF", 1, "1.8"))
        .collect();
    for today in [
        "2024-11-10",
        "2025-02-28",
        "2025-12-31",
        "2026-01-01",
        "2026-12-29",
        "2028-02-29",
    ] {
        let (name, today) = (today, day(today));
        let year = Period::Last12Months;
        let mean = mean_tile(&stops, None, today);
        let page = consumption_stats(&stops, None, year, today).totals.summary;
        assert_eq!(mean.summary, page, "{name}");
        let page = fuel_cost_stats(&stops, None, year, today, 2);
        let tile = fuel_month_tile(&stops, None, today, 2);
        assert_eq!(mean.summary, page.totals.summary, "{name}");
        assert_eq!(
            (tile.per_month, tile.months),
            (page.per_month, page.months),
            "{name}"
        );
        assert!(page.totals.buckets.ends_with(&tile.points), "{name}");
        let page = stop_stats(&stops, None, year, today);
        let tile = per_tank_tile(&stops, None, today);
        assert_eq!(tile.km, page.km_per_tank.value, "{name}");
        let page = price_stats(&prices, Period::All, today);
        assert!(
            page.points.ends_with(&price_tile(&prices, today).points),
            "{name}"
        );
        let page = fuel_cost_stats(&stops, None, Period::Year(today.year()), today, 2).totals;
        let tile = year_compare_tile(&stops, None, today);
        assert_eq!(tile.summary, page.summary, "{name}");
        if let Some((span, before)) = tile.compared {
            assert_eq!(
                (Some(span), Some(before)),
                (page.range.compare, page.compared),
                "{name}"
            );
        }
        let tile = cost_tile(&stops, &costs, None, today);
        let years = cost_years(&stops, &costs, None);
        match years.iter().find(|year| year.year == today.year()) {
            Some(page) => {
                assert_eq!(tile.sums, page.period, "{name}");
                assert_eq!(tile.per_km, page.cost_per_km, "{name}");
            }
            None => assert_eq!(tile.sums.total(), Decimal::ZERO, "{name}"),
        }
    }
}

/// Sold on 10 September, asked in December: as the pages, nothing after it, and no whole year beside a part of one.
#[test]
fn the_tiles_of_an_archived_vehicle_end_with_the_archive() {
    let stops: Vec<_> = two_years()
        .into_iter()
        .filter(|stop| stop.local_date <= day("2026-09-10"))
        .collect();
    let clock = Clock {
        today: day("2026-12-29"),
        archived_on: Some(day("2026-09-10")),
    };
    let months = fuel_month_tile(&stops, None, clock, 2);
    let page = fuel_cost_stats(&stops, None, Period::Last12Months, clock, 2);
    assert_eq!(
        (months.per_month, months.months),
        (page.per_month, page.months)
    );
    let last = months.points.last().unwrap().bucket;
    assert_eq!(
        (last.from, last.state),
        (day("2026-09-01"), BucketState::Over)
    );
    let year = year_compare_tile(&stops, None, clock);
    let (span, _) = year.compared.as_ref().unwrap();
    assert_eq!((span.from, span.to), (day("2025-01-01"), day("2025-09-10")));

    // Looked at in a later year: still its last year, not an empty one beside a whole one.
    let later = Clock {
        today: day("2028-02-01"),
        ..clock
    };
    assert_eq!(year_compare_tile(&stops, None, later), year);
    let costs: [DatedCost<&'static str>; 0] = [];
    assert_eq!(cost_tile(&stops, &costs, None, later).year, 2026);
}
