//! Years with all costs, as a table worked out by hand.

use gefuel_calc::{ConsumptionStop, CostYear, DatedCost, cost_years};
use rust_decimal::Decimal;
use time::{Date, Month, OffsetDateTime, Time};

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).unwrap(), day).unwrap()
}

fn dec(text: &str) -> Decimal {
    text.parse().unwrap()
}

fn stop(id: u32, day: Date, odometer: Option<&str>, paid: &str) -> ConsumptionStop<u32> {
    ConsumptionStop {
        id,
        occurred_at: OffsetDateTime::new_utc(day, Time::from_hms(9, 0, 0).unwrap()),
        local_date: day,
        odometer_km: odometer.map(dec),
        is_full: true,
        missed_previous: false,
        volume_l: dec("40"),
        paid_total_vehicle: dec(paid),
    }
}

fn cost(day: Date, category: &'static str, amount: Option<&str>) -> DatedCost<&'static str> {
    DatedCost {
        local_date: day,
        category,
        amount_vehicle: amount.map(dec),
    }
}

/// The parts of a year as text: total, fuel, other, cost per km.
fn numbers(year: &CostYear<&str>) -> (String, String, String, Option<String>) {
    (
        year.period.total().normalize().to_string(),
        year.period.fuel.normalize().to_string(),
        year.period.other.normalize().to_string(),
        year.cost_per_km.map(|value| value.to_string()),
    )
}

#[test]
fn every_year_has_its_own_costs() {
    let stops = [
        stop(1, date(2025, 11, 30), Some("10000"), "80"),
        stop(2, date(2026, 1, 1), Some("10600"), "70.50"),
        stop(3, date(2026, 12, 31), Some("11000"), "60"),
    ];
    let costs = [
        // The last and the first day of a year; a year without a stop.
        cost(date(2025, 12, 31), "insurance", Some("600")),
        cost(date(2026, 1, 1), "tax", Some("300.25")),
        cost(date(2026, 1, 31), "service", Some("100")),
        cost(date(2026, 12, 1), "service", None),
        cost(date(2024, 2, 29), "fine", Some("40")),
    ];
    let years = cost_years(&stops, &costs, None);
    let text = |t: &str| t.to_owned();
    assert_eq!(
        years
            .iter()
            .map(|y| (y.year, numbers(y)))
            .collect::<Vec<_>>(),
        [
            // 530.75 over the 1000 km that end in 2026.
            (
                2026,
                (
                    text("530.75"),
                    text("130.5"),
                    text("400.25"),
                    Some(text("0.53"))
                )
            ),
            // One reading only: no kilometres.
            (2025, (text("680"), text("80"), text("600"), None)),
            (2024, (text("40"), text("0"), text("40"), None)),
        ]
    );
    let year = &years[0];
    // A month is counted by the same rule as the year.
    let january = &year.months[0];
    assert_eq!((january.fuel, january.other), (dec("70.50"), dec("400.25")));
    assert_eq!((january.stop_count, january.volume_l), (1, dec("40")));
    assert_eq!(january.categories["service"].amount, dec("100"));
    let december = &year.months[11];
    assert_eq!((december.fuel, december.other), (dec("60"), dec("0")));
    assert_eq!((december.cost_count, year.period.stop_count), (1, 2));
    let empty = |month: &gefuel_calc::CostPeriod<&str>| month.stop_count + month.cost_count == 0;
    assert!(year.months[1..11].iter().all(empty));
    // A cost without an amount is counted and adds nothing.
    assert_eq!(year.period.cost_count, 3);
    let categories: Vec<_> = year
        .period
        .categories
        .iter()
        .map(|(name, sum)| (*name, sum.count, sum.amount))
        .collect();
    assert_eq!(
        categories,
        [("service", 2, dec("100")), ("tax", 1, dec("300.25"))]
    );
    assert!(years[2].fuel.is_none());
}

#[test]
fn the_cost_per_km_is_rounded_once_and_needs_kilometres() {
    let day = |n| date(2026, 3, n);
    // 105 over 1000 km: 0.105.
    let stops = [
        stop(1, day(1), Some("100"), "50"),
        stop(2, day(2), Some("1100"), "50"),
    ];
    let costs = [cost(day(3), "toll", Some("5"))];
    let per_km = |stops: &[_], costs: &[_]| cost_years(stops, costs, None)[0].cost_per_km;
    assert_eq!(per_km(&stops, &costs), Some(dec("0.11")));
    assert_eq!(per_km(&stops, &[]), Some(dec("0.10")));
    // A short distance says nothing: from 1000 km on.
    let short = [
        stop(1, day(1), Some("100"), "50"),
        stop(2, day(2), Some("1099.9"), "50"),
    ];
    assert_eq!(per_km(&short, &costs), None);
    // The same reading twice: nothing driven.
    let still = [
        stop(1, day(1), Some("100"), "5"),
        stop(2, day(2), Some("100"), "5"),
    ];
    assert_eq!(per_km(&still, &costs), None);
    let unknown = [stop(1, day(1), None, "5"), stop(2, day(2), Some("9"), "5")];
    assert_eq!(per_km(&unknown, &costs), None);
    assert_eq!(cost_years::<u32, &str>(&[], &[], None).len(), 0);
}
