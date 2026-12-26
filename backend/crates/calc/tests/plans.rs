//! When plans are due, and what comes next: tables of cases. All data is made up.

use gefuel_calc::plans::{
    Due, Lead, Odometer, Reached, Reading, Repeat, RepeatFrom, Stage, Standing, add_months,
    due_stage, due_standing, next_due, notice_deadline, notice_stage, notice_standing,
    renewed_until,
};
use rust_decimal::Decimal;
use time::{Date, Month};

/// `2026-03-31`.
fn day(text: &str) -> Date {
    let mut parts = text.split('-');
    let mut next = || parts.next().unwrap();
    let year = next().parse().unwrap();
    let month = Month::try_from(next().parse::<u8>().unwrap()).unwrap();
    Date::from_calendar_date(year, month, next().parse().unwrap()).unwrap()
}

fn km(value: i64) -> Decimal {
    Decimal::from(value)
}

fn by_date(date: &str) -> Due {
    Due::new(Some(day(date)), None)
}

fn by_km(value: i64) -> Due {
    Due::new(None, Some(km(value)))
}

const LEAD: Lead = Lead {
    days: 30,
    km: Decimal::ONE_THOUSAND,
};

fn repeat(months: Option<u32>, km_by: Option<i64>, from: RepeatFrom) -> Repeat {
    Repeat {
        months,
        km: km_by.map(km),
        from,
    }
}

fn odometer(readings: &[(&str, i64)], today: &str) -> Odometer {
    let readings = readings.iter().map(|(date, value)| Reading {
        date: day(date),
        km: km(*value),
    });
    Odometer::new(readings.collect(), day(today))
}

#[test]
fn months_end_where_they_end() {
    for (from, months, meant, expected) in [
        ("2026-01-31", 1, 31, "2026-02-28"),
        ("2026-02-28", 1, 31, "2026-03-31"),
        ("2028-01-31", 1, 31, "2028-02-29"),
        ("2028-02-29", 12, 29, "2029-02-28"),
        ("2031-02-28", 12, 29, "2032-02-29"),
        ("2026-12-15", 1, 15, "2027-01-15"),
        ("2026-01-15", -1, 15, "2025-12-15"),
        ("2026-05-31", -3, 31, "2026-02-28"),
        ("2026-03-15", 24, 15, "2028-03-15"),
    ] {
        assert_eq!(
            add_months(day(from), months, meant),
            Some(day(expected)),
            "{from} {months}"
        );
    }
    assert_eq!(add_months(day("9999-12-01"), 1, 1), None);
}

#[test]
fn what_comes_next() {
    use RepeatFrom::{Done, Schedule};
    // due date, months, from, done on, next
    for (due, months, from, done, next) in [
        // From the day it was done, early or late.
        ("2026-03-01", 12, Done, "2026-02-10", "2027-02-10"),
        ("2026-03-01", 12, Done, "2026-05-20", "2027-05-20"),
        ("2026-08-31", 6, Done, "2026-08-31", "2027-02-28"),
        // From the schedule, whenever it was done.
        ("2026-03-01", 12, Schedule, "2026-02-10", "2027-03-01"),
        ("2026-03-01", 12, Schedule, "2026-05-20", "2027-03-01"),
        // Those that passed meanwhile are left out.
        ("2026-01-31", 1, Schedule, "2026-04-02", "2026-04-30"),
        ("2026-01-31", 1, Schedule, "2026-04-30", "2026-05-31"),
    ] {
        let next_found = next_due(
            &by_date(due),
            &repeat(Some(months), None, from),
            day(done),
            None,
        );
        assert_eq!(next_found.date, Some(day(next)), "{due} {from:?} {done}");
        assert_eq!(next_found.km, None);
    }
    // Twelve months on the 31st never slide to the 28th.
    let monthly = repeat(Some(1), None, Schedule);
    let mut due = by_date("2026-01-31");
    for _ in 0..12 {
        due = next_due(&due, &monthly, due.date.unwrap(), None);
    }
    assert_eq!(due.date, Some(day("2027-01-31")));

    // due km, by, from, done at, next
    for (due, by, from, done, next) in [
        (30_000, 15_000, Done, Some(29_000), Some(44_000)),
        (30_000, 15_000, Done, None, Some(45_000)),
        (30_000, 15_000, Schedule, Some(29_000), Some(45_000)),
        (30_000, 15_000, Schedule, Some(45_000), Some(60_000)),
        (30_000, 15_000, Schedule, Some(61_000), Some(75_000)),
        (9_999_000, 15_000, Done, None, None),
    ] {
        let repeat = repeat(None, Some(by), from);
        let found = next_due(&by_km(due), &repeat, day("2026-03-01"), done.map(km));
        assert_eq!(found.km, next.map(km), "{due} {from:?} {done:?}");
    }

    // Both, and only one of them repeating; and once.
    let both = Due::new(Some(day("2026-06-01")), Some(km(30_000)));
    let done = |repeat| next_due(&both, &repeat, day("2026-05-01"), Some(km(28_500)));
    let next = done(repeat(Some(12), Some(15_000), Done));
    assert_eq!(
        (next.date, next.km),
        (Some(day("2027-05-01")), Some(km(43_500)))
    );
    let next = done(repeat(Some(12), None, Done));
    assert_eq!((next.date, next.km), (Some(day("2027-05-01")), None));
    assert!(done(repeat(None, None, Done)).is_none());
}

#[test]
fn contracts_end_and_renew() {
    for (end, months, deadline) in [
        ("2027-12-31", 3, "2027-09-30"),
        ("2026-05-31", 3, "2026-02-28"),
        ("2028-05-31", 3, "2028-02-29"),
        ("2026-06-30", 0, "2026-06-30"),
    ] {
        assert_eq!(
            notice_deadline(day(end), months),
            Some(day(deadline)),
            "{end}"
        );
    }
    for (end, meant, months, today, renewed) in [
        // The last day still belongs to the term.
        ("2026-12-31", 31, 12, "2026-12-31", "2026-12-31"),
        ("2026-12-31", 31, 12, "2027-01-01", "2027-12-31"),
        ("2028-02-29", 29, 12, "2028-03-01", "2029-02-28"),
        ("2029-02-28", 29, 12, "2031-03-01", "2032-02-29"),
        ("2026-01-31", 31, 1, "2026-06-15", "2026-06-30"),
    ] {
        let found = renewed_until(day(end), meant, months, day(today));
        assert_eq!(found, Some(day(renewed)), "{end} {today}");
    }
}

#[test]
fn the_odometer_is_estimated_from_the_last_90_days() {
    // 50 km a day lately, 10 before.
    let readings = [
        ("2025-01-01", 1_000),
        ("2026-01-01", 4_650),
        ("2026-03-01", 10_000),
        ("2026-03-21", 11_000),
    ];
    let found = odometer(&readings[2..], "2026-03-31");
    assert_eq!(found.km_per_day(), Some(km(50)));
    assert_eq!(found.on(day("2026-03-31")), Some(km(11_500)));
    assert_eq!(found.estimated(km(12_000)), Some(day("2026-04-10")));
    assert_eq!(found.estimated(km(12_001)), Some(day("2026-04-11")));
    // It is there already: nothing to estimate.
    assert_eq!(found.estimated(km(11_000)), None);
    // Between two readings never past the later one; before the first nothing.
    assert_eq!(found.on(day("2026-03-20")), Some(km(10_950)));
    assert_eq!(found.on(day("2026-02-28")), None);

    // Less than 14 days in the last 90: over all readings.
    let old = odometer(&readings[..2], "2026-06-01");
    assert_eq!(old.km_per_day(), Some(km(10)));
    // Not even that, or a single one: the last reading stands.
    let short = odometer(
        &[("2026-03-01", 10_000), ("2026-03-14", 11_000)],
        "2026-04-30",
    );
    assert_eq!(
        (short.km_per_day(), short.on(day("2026-04-30"))),
        (None, Some(km(11_000)))
    );
    assert_eq!(odometer(&[], "2026-04-30").on(day("2026-04-30")), None);
    // A reading after today does not count; a car that stands is never there.
    let ahead = odometer(
        &[("2026-03-01", 10_000), ("2026-05-01", 20_000)],
        "2026-04-30",
    );
    assert_eq!(ahead.last().unwrap().km, km(10_000));
    let stands = odometer(
        &[("2026-03-01", 10_000), ("2026-04-01", 10_000)],
        "2026-04-30",
    );
    assert_eq!(stands.estimated(km(10_001)), None);
}

#[test]
fn stages_and_standing_by_date() {
    let none = odometer(&[], "2026-03-01");
    // due on 2026-03-31
    for (today, stage, standing) in [
        ("2026-02-28", None, Standing::Later),
        (
            "2026-03-01",
            Some((Stage::Early, "2026-03-01")),
            Standing::Soon,
        ),
        (
            "2026-03-30",
            Some((Stage::Early, "2026-03-01")),
            Standing::Soon,
        ),
        (
            "2026-03-31",
            Some((Stage::Due, "2026-03-31")),
            Standing::Due,
        ),
        (
            "2026-04-01",
            Some((Stage::Due, "2026-03-31")),
            Standing::Overdue,
        ),
        (
            "2026-04-06",
            Some((Stage::Due, "2026-03-31")),
            Standing::Overdue,
        ),
        (
            "2026-04-07",
            Some((Stage::Overdue, "2026-04-07")),
            Standing::Overdue,
        ),
        (
            "2027-04-07",
            Some((Stage::Overdue, "2026-04-07")),
            Standing::Overdue,
        ),
    ] {
        let due = by_date("2026-03-31");
        let stage = stage.map(|(stage, since)| Reached {
            stage,
            since: day(since),
        });
        assert_eq!(
            due_stage(&due, &LEAD, &none, false, day(today)),
            stage,
            "{today}"
        );
        assert_eq!(
            due_standing(&due, &LEAD, &none, false, day(today)),
            standing,
            "{today}"
        );
    }
    // One the app enters by itself says nothing unless that failed.
    for (today, stage, standing) in [
        ("2026-03-31", None, Standing::Later),
        ("2026-04-01", None, Standing::Later),
        ("2026-04-02", Some(Stage::Due), Standing::Overdue),
        ("2026-04-07", Some(Stage::Overdue), Standing::Overdue),
    ] {
        let due = by_date("2026-03-31");
        let found = due_stage(&due, &LEAD, &none, true, day(today)).map(|found| found.stage);
        assert_eq!(found, stage, "{today}");
        assert_eq!(
            due_standing(&due, &LEAD, &none, true, day(today)),
            standing,
            "{today}"
        );
    }
}

#[test]
fn an_estimate_is_never_overdue() {
    // 50 km a day: 11 000 on 2026-03-21.
    let readings = [("2026-03-01", 10_000), ("2026-03-21", 11_000)];
    let at = |due: i64, today: &str| {
        let odometer = odometer(&readings, today);
        let stage = due_stage(&by_km(due), &LEAD, &odometer, false, day(today));
        let standing = due_standing(&by_km(due), &LEAD, &odometer, false, day(today));
        (stage.map(|found| (found.stage, found.since)), standing)
    };
    assert_eq!(at(13_000, "2026-04-09"), (None, Standing::Later));
    assert_eq!(
        at(13_000, "2026-04-10"),
        (Some((Stage::Early, day("2026-04-10"))), Standing::Soon)
    );
    assert_eq!(
        at(13_000, "2026-04-30"),
        (Some((Stage::Due, day("2026-04-30"))), Standing::Due)
    );
    // However long ago.
    assert_eq!(at(13_000, "2026-06-01").1, Standing::Due);
    assert_eq!(at(13_000, "2026-06-01").0.unwrap().0, Stage::Due);
    // A real reading at the mark is due, above it overdue; the reminder follows after a week.
    assert_eq!(at(11_000, "2026-03-22").1, Standing::Due);
    assert_eq!(at(10_999, "2026-03-22").1, Standing::Overdue);
    assert_eq!(at(10_999, "2026-03-27").0.unwrap().0, Stage::Due);
    assert_eq!(
        at(10_999, "2026-03-28").0,
        Some((Stage::Overdue, day("2026-03-28")))
    );
}

#[test]
fn without_an_estimate_a_reading_says_it() {
    let at = |readings: &[(&str, i64)], today: &str| {
        let odometer = odometer(readings, today);
        due_stage(&by_km(12_000), &LEAD, &odometer, false, day(today))
    };
    let first = ("2026-03-01", 10_900);
    let second = ("2026-03-08", 11_100);
    let third = ("2026-03-12", 11_300);
    assert_eq!(at(&[], "2026-06-01"), None);
    assert_eq!(at(&[first], "2026-06-01"), None);
    let early = |since: &str| {
        Some(Reached {
            stage: Stage::Early,
            since: day(since),
        })
    };
    assert_eq!(at(&[first, second], "2026-03-08"), early("2026-03-08"));
    // Said again by the next one.
    assert_eq!(
        at(&[first, second, third], "2026-03-12"),
        early("2026-03-12")
    );
}

#[test]
fn whichever_comes_first() {
    let readings = [("2026-03-01", 10_000), ("2026-03-21", 11_000)];
    let due = Due::new(Some(day("2026-12-01")), Some(km(12_000)));
    let today = "2026-04-10";
    let found = due_stage(&due, &LEAD, &odometer(&readings, today), false, day(today));
    assert_eq!(found.unwrap().stage, Stage::Due);
    let due = Due::new(Some(day("2026-04-01")), Some(km(90_000)));
    let found = due_standing(&due, &LEAD, &odometer(&readings, today), false, day(today));
    assert_eq!(found, Standing::Overdue);
}

#[test]
fn a_notice_deadline_is_told_twice_and_then_never() {
    // deadline 2027-09-30
    for (lead, today, stage, standing) in [
        (60, "2027-07-31", None, Some(Standing::Later)),
        (60, "2027-08-01", Some(Stage::Early), Some(Standing::Soon)),
        (60, "2027-09-15", Some(Stage::Early), Some(Standing::Soon)),
        (60, "2027-09-16", Some(Stage::Due), Some(Standing::Due)),
        (60, "2027-09-30", Some(Stage::Due), Some(Standing::Due)),
        (60, "2027-10-01", None, None),
        // Shorter than the second one: a single reminder.
        (7, "2027-09-22", None, Some(Standing::Later)),
        (7, "2027-09-23", Some(Stage::Due), Some(Standing::Due)),
    ] {
        let deadline = day("2027-09-30");
        let found = notice_stage(deadline, lead, day(today)).map(|found| found.stage);
        assert_eq!(found, stage, "{lead} {today}");
        assert_eq!(
            notice_standing(deadline, lead, day(today)),
            standing,
            "{lead} {today}"
        );
    }
}

#[test]
fn short_intervals_have_a_short_lead() {
    use RepeatFrom::Schedule;
    let lead = |months, km_by| {
        let found = LEAD.for_repeat(&repeat(months, km_by, Schedule));
        (found.days, found.km)
    };
    assert_eq!(lead(None, None), (30, km(1_000)));
    assert_eq!(lead(Some(1), None), (7, km(1_000)));
    assert_eq!(lead(Some(12), Some(15_000)), (30, km(1_000)));
    assert_eq!(lead(Some(3), Some(1_000)), (21, km(200)));
}
