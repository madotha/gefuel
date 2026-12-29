//! What was paid less than at the pump: tables of cases worked out by hand. All data is made up.

use gefuel_calc::stats::{BucketState, Clock, Grain, Period};
use gefuel_calc::{
    SavingStats, SavingStop, Savings, TileMissing, convert_to_vehicle, saving_stats, savings,
    savings_in, savings_tile,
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

/// 40 L for `pump`, in the vehicle's currency.
fn stop(id: u32, date: &str, pump: &str, per_l: Option<&str>, paid: &str) -> SavingStop<u32> {
    SavingStop {
        id,
        occurred_at: OffsetDateTime::new_utc(day(date), Time::from_hms(9, 0, 0).unwrap()),
        local_date: day(date),
        odometer_km: None,
        paid_vehicle: dec(paid),
        has_discount: per_l.is_some(),
        savings: savings(dec(pump), dec("40"), per_l.map(dec), dec(paid), 2),
    }
}

/// | Stop | At the pump | Discount | Rest | Paid |
/// |---|---|---|---|---|
/// | 1 | 80.00 | 2.00 | 0 | 78.00 |
/// | 2 | 70.00 | | | 70.00 |
/// | 3 | 72.03 | 4.00 | 0.03 | 68.00 |
/// | 4 | 60.02 | | -0.03 | 60.05 |
/// | 5 | 90.00 | | 90.00, a voucher | 0 |
/// | 6 | 0, free | | | 0 |
fn vehicle() -> Vec<SavingStop<u32>> {
    vec![
        stop(1, "2025-01-01", "80.00", Some("0.05"), "78.00"),
        stop(2, "2025-06-10", "70.00", None, "70.00"),
        stop(3, "2026-01-20", "72.03", Some("0.1"), "68.00"),
        stop(4, "2026-02-10", "60.02", None, "60.05"),
        stop(5, "2026-02-20", "90.00", None, "0"),
        stop(6, "2026-03-01", "0", None, "0"),
    ]
}

/// Saved, by discount, by the rest, of it vouchers, percent of the price at the pump.
fn numbers(found: &gefuel_calc::SavingSum) -> [String; 5] {
    [
        found.saved(),
        found.discount,
        found.rest,
        found.voucher,
        found.share().unwrap_or(-Decimal::ONE),
    ]
    .map(|value| value.normalize().to_string())
}

#[test]
fn a_year_of_savings() {
    let found = saving_stats(&vehicle(), Period::Year(2026), day("2026-03-08"));
    // 94 of 222.05.
    assert_eq!(numbers(&found.sum), ["94", "4", "90", "90", "42.3"]);
    assert_eq!(found.sum.at_pump(), dec("222.05"));
    let sum = found.sum;
    assert_eq!(
        (sum.stop_count, sum.discount_stop_count, sum.rest_stop_count),
        (4, 1, 3)
    );
    // Up to 8 March 2025, and the log goes back to its 1 January.
    assert_eq!(
        numbers(&found.compared.unwrap()),
        ["2", "2", "0", "0", "2.5"]
    );
    let months: Vec<_> = found
        .buckets
        .iter()
        .map(|month| {
            (
                month.bucket.state,
                month.sum.saved().normalize().to_string(),
            )
        })
        .collect();
    let month = |state, saved: &str| (state, saved.to_owned());
    assert_eq!(
        months[..4],
        [
            month(BucketState::Over, "4.03"),
            month(BucketState::Over, "89.97"),
            month(BucketState::Running, "0"),
            month(BucketState::Ahead, "0"),
        ]
    );
    assert_eq!((months.len(), found.entries.len()), (12, 0));

    let found = saving_stats(&vehicle(), Period::Last3Months, day("2026-03-08"));
    assert_eq!(found.range.grain, Grain::Entries);
    let ids: Vec<_> = found.entries.iter().map(|stop| stop.id).collect();
    assert_eq!(ids, [3, 4, 5, 6]);
    // The 12 months before begin before the log: their sum would miss some.
    let found = saving_stats(&vehicle(), Period::Last12Months, day("2025-12-31"));
    assert_eq!((found.sum.stop_count, found.compared), (2, None));
}

#[test]
fn more_paid_is_a_negative_saving() {
    let stops = [stop(1, "2026-02-10", "50.00", None, "50.50")];
    let found = saving_stats(&stops, Period::Year(2026), day("2026-03-08"));
    assert_eq!(numbers(&found.sum), ["-0.5", "0", "-0.5", "0", "-1"]);
    // Only free fuel has no price to take a share of.
    let free = [stop(1, "2026-02-10", "0", None, "0")];
    let found = saving_stats(&free, Period::Year(2026), day("2026-03-08"));
    assert_eq!(found.sum.share(), None);
    assert!(!found.any);
}

#[test]
fn savings_abroad_add_up_at_home() {
    // (at the pump, litres, discount per litre, paid, rate, decimals of the vehicle's currency; discount, rest)
    #[rustfmt::skip]
    let cases = [
        ("50.00", "25", Some("0.04"), "48.95", "0.94", 2, "0.94", "0.05"),
        // Nothing saved is nothing, whatever the rate makes of the cents.
        ("33.33", "20", None, "33.33", "0.03841633", 2, "0", "0"),
        // The paid amount as it is stored: exchanged once, and never a cent by rounding twice.
        ("50.00", "25", Some("0.04"), "49.00", "0.33333333", 2, "0.34", "0"),
        // Into a currency without decimals.
        ("50.00", "25", Some("0.04"), "48.95", "162.5", 0, "162", "9"),
        // A voucher.
        ("50.00", "25", None, "0", "0.94", 2, "0", "47"),
        ("50.00", "25", None, "50.60", "0.94", 2, "0", "-0.56"),
    ];
    for (pump, litres, per_l, paid, rate, decimals, discount, rest) in cases {
        let name = format!("{pump} at {rate}");
        let (pump, paid, rate) = (dec(pump), dec(paid), dec(rate));
        let at_home = convert_to_vehicle(paid, rate, decimals);
        let own = savings(pump, dec(litres), per_l.map(dec), paid, 2);
        let found = savings_in(own, paid, at_home, rate, decimals);
        assert_eq!(
            (found.discount, found.rest),
            (dec(discount), dec(rest)),
            "{name}"
        );
        assert_eq!(
            at_home + found.discount + found.rest,
            convert_to_vehicle(pump, rate, decimals),
            "{name}"
        );
    }
    // A stored amount that differs from today's exchange by a cent is no saving either.
    let none = Savings {
        discount: Decimal::ZERO,
        rest: Decimal::ZERO,
    };
    assert_eq!(
        savings_in(none, dec("50.00"), dec("46.99"), dec("0.94"), 2),
        none
    );
}

#[test]
fn the_tile_is_only_for_a_vehicle_with_savings() {
    let today = day("2027-05-01");
    let stops = vehicle();
    let tile = |stops: &[SavingStop<u32>]| {
        let tile = savings_tile(stops, today);
        (tile.missing, tile.sum.saved())
    };
    // Nothing this year is a number, once there ever was something.
    assert_eq!(tile(&stops), (None, Decimal::ZERO));
    let never = Some(TileMissing::Savings);
    assert_eq!(tile(&stops[1..2]).0, never);
    assert_eq!(tile(&[]).0, never);
    assert!(TileMissing::Savings.is_for_another_vehicle());
    // A discount too small to take a cent off is one that was entered.
    let small = SavingStop {
        savings: savings(dec("0.50"), dec("0.1"), Some(dec("0.01")), dec("0.50"), 2),
        ..stop(1, "2026-01-01", "0.50", Some("0.01"), "0.50")
    };
    assert_eq!(tile(&[small]).0, None);
}

#[test]
fn page_and_tile_agree_and_the_order_never_matters() {
    let stops = vehicle();
    let mut reversed = stops.clone();
    reversed.reverse();
    for today in ["2025-01-01", "2025-12-31", "2026-01-01", "2026-03-08"] {
        let today = day(today);
        let page: SavingStats<u32> = saving_stats(&stops, Period::Year(today.year()), today);
        let tile = savings_tile(&stops, today);
        assert_eq!(tile.sum, page.sum, "{today}");
        assert_eq!(Some(tile.period.unwrap().span), page.range.span, "{today}");
        for period in [
            Period::Last3Months,
            Period::Last12Months,
            Period::Year(2026),
            Period::All,
        ] {
            let found = saving_stats(&stops, period, today);
            assert_eq!(found, saving_stats(&reversed, period, today), "{period:?}");
            if found.range.grain != Grain::Entries {
                let sum: Decimal = found.buckets.iter().map(|b| b.sum.saved()).sum();
                assert_eq!(sum, found.sum.saved(), "{period:?} on {today}");
            }
        }
    }
    let clock = Clock {
        today: day("2026-12-29"),
        archived_on: Some(day("2026-03-05")),
    };
    let found = saving_stats(&stops, Period::Year(2026), clock);
    assert_eq!(found.buckets[2].bucket.state, BucketState::Over);
    assert_eq!(found.buckets[3].bucket.state, BucketState::AfterArchive);
    assert_eq!(found.range.compare.unwrap().to, day("2025-03-05"));
}
