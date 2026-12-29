//! When a plan is due, and what comes after it (architecture section 5, "Plans").
//!
//! Server only. Everything takes the day it is asked for; nothing here reads a clock or knows a time
//! zone. A plan is due by a date, by a reading of the odometer, or by whichever comes first. Between two
//! readings the odometer is estimated: an estimate may say "soon" and "due", never "overdue".

use rust_decimal::{Decimal, RoundingStrategy, prelude::ToPrimitive};
use time::{Date, Duration, Month};

use crate::{pricing::round_half_away, stats::Span};

/// A plan that is this many days late is told about once more.
pub const OVERDUE_AFTER_DAYS: i64 = 7;
/// A contract's second reminder comes this many days before its notice deadline.
pub const NOTICE_DUE_DAYS: i64 = 14;
/// A payment the app enters by itself counts as late from this many days after its day: until then the app may still enter it.
pub const AUTOMATIC_LATE_DAYS: i64 = 2;
/// The estimate looks at the readings of this many days ...
const RATE_DAYS: i64 = 90;
/// ... and needs two that are at least this many days apart.
pub(crate) const RATE_MIN_DAYS: i64 = 14;
/// The estimate for a whole year needs two readings at least this many days apart, and a newest one that is not older than that.
/// *Why: two weeks of holidays are no year, and an old pace is not today's.*
pub const YEAR_FROM_DAYS: i64 = 90;
/// ... and at most this many: further back it would be the mean of years, not today's pace. A year and five weeks: many log a stop or two a month.
pub const YEAR_TO_DAYS: i64 = 400;
const DAYS_OF_A_YEAR: i64 = 365;
/// The odometer of the app ends below this.
const ODOMETER_LIMIT_KM: Decimal = Decimal::from_parts(10_000_000, 0, 0, false, 0);

/// The same day `months` later (or earlier), or the last day of that month when it is shorter. `day`: the
/// day of the month that is meant, so that the 31st comes back after a February.
#[must_use]
pub fn add_months(date: Date, months: i32, day: u8) -> Option<Date> {
    let count = date
        .year()
        .checked_mul(12)?
        .checked_add(i32::from(u8::from(date.month())) - 1)?
        .checked_add(months)?;
    let month = Month::try_from(u8::try_from(count.rem_euclid(12) + 1).ok()?).ok()?;
    let year = count.div_euclid(12);
    let day = day.clamp(1, month.length(year));
    Date::from_calendar_date(year, month, day).ok()
}

/// What makes a plan due: at least one of both, or nothing left to do.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Due {
    pub date: Option<Date>,
    /// The day of the month that was meant (see [`add_months`]); only with `date`.
    pub day: Option<u8>,
    pub km: Option<Decimal>,
}

impl Due {
    /// With the day of `date` as the one that is meant.
    #[must_use]
    pub fn new(date: Option<Date>, km: Option<Decimal>) -> Self {
        Self {
            date,
            day: date.map(Date::day),
            km,
        }
    }

    #[must_use]
    pub fn is_none(&self) -> bool {
        self.date.is_none() && self.km.is_none()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepeatFrom {
    /// The interval starts when it was done (service, inspection).
    Done,
    /// The interval starts at the last due date (payments, seasonal work).
    Schedule,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Repeat {
    pub months: Option<u32>,
    pub km: Option<Decimal>,
    pub from: RepeatFrom,
}

/// What is due after `due` was done on `date` at `km` (if known). Nothing: it does not repeat. On a
/// schedule, occurrences that had passed by then are left out.
#[must_use]
pub fn next_due(due: &Due, repeat: &Repeat, date: Date, km: Option<Decimal>) -> Due {
    let next_date = repeat.months.and_then(|months| {
        let months = i32::try_from(months).ok().filter(|months| *months > 0)?;
        match repeat.from {
            RepeatFrom::Done => Some((add_months(date, months, date.day())?, date.day())),
            RepeatFrom::Schedule => {
                let start = due.date?;
                let day = due.day.unwrap_or(start.day());
                let mut next = add_months(start, months, day)?;
                while next <= date {
                    next = add_months(next, months, day)?;
                }
                Some((next, day))
            }
        }
    });
    let next_km = repeat.km.filter(|by| *by > Decimal::ZERO).and_then(|by| {
        let next = match repeat.from {
            RepeatFrom::Done => km.or(due.km)? + by,
            RepeatFrom::Schedule => {
                let next = due.km? + by;
                match km {
                    Some(km) if next <= km => next + ((km - next) / by).floor() * by + by,
                    _ => next,
                }
            }
        };
        (next < ODOMETER_LIMIT_KM).then_some(next)
    });
    Due {
        date: next_date.map(|(date, _)| date),
        day: next_date.map(|(_, day)| day),
        km: next_km,
    }
}

/// The last day to give notice. A shorter month gives the earlier day, which is the safe one.
#[must_use]
pub fn notice_deadline(term_end: Date, notice_months: u32) -> Option<Date> {
    let months = i32::try_from(notice_months).ok()?;
    add_months(term_end, -months, term_end.day())
}

/// The end of the term that `today` lies in, when a contract renews itself by `months`.
#[must_use]
pub fn renewed_until(term_end: Date, day: u8, months: u32, today: Date) -> Option<Date> {
    let months = i32::try_from(months).ok().filter(|months| *months > 0)?;
    let mut end = term_end;
    while end < today {
        end = add_months(end, months, day)?;
    }
    Some(end)
}

/// The odometer on a day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    pub date: Date,
    pub km: Decimal,
}

/// The readings of a vehicle up to a day, and how fast they grow.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Odometer {
    /// Oldest first.
    readings: Vec<Reading>,
    km_per_day: Option<Decimal>,
}

/// How far a vehicle goes in a year at the pace of its newest months: see [`Odometer::year`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YearEstimate {
    /// Whole kilometres.
    pub km: Decimal,
    /// The dates of the two readings the pace is taken from.
    pub readings: Span,
}

impl Odometer {
    /// Readings after `today` do not count. The speed is that between the first and the last reading of
    /// the last 90 days, if they are 14 days apart, else the same over all readings, else unknown.
    #[must_use]
    pub fn new(mut readings: Vec<Reading>, today: Date) -> Self {
        readings.retain(|reading| reading.date <= today);
        readings.sort_by_key(|reading| (reading.date, reading.km));
        let speed = |readings: &[Reading]| {
            let (first, last) = (readings.first()?, readings.last()?);
            let days = (last.date - first.date).whole_days();
            (days >= RATE_MIN_DAYS && last.km >= first.km)
                .then(|| (last.km - first.km) / Decimal::from(days))
        };
        let from = today.saturating_sub(Duration::days(RATE_DAYS));
        let recent = readings.partition_point(|reading| reading.date < from);
        let km_per_day = speed(&readings[recent..]).or_else(|| speed(&readings));
        Self {
            readings,
            km_per_day,
        }
    }

    #[must_use]
    pub fn last(&self) -> Option<Reading> {
        self.readings.last().copied()
    }

    #[must_use]
    pub fn km_per_day(&self) -> Option<Decimal> {
        self.km_per_day
    }

    /// The kilometres of a year at the pace from the newest reading back to the latest one that is at least
    /// [`YEAR_FROM_DAYS`] days older. `None` without such a one, when it is more than [`YEAR_TO_DAYS`] days older, when the newest is more than so many days before
    /// `today`, and when nothing was driven. Not the speed of [`Odometer::km_per_day`], which may come from two weeks.
    #[must_use]
    pub fn year(&self, today: Date) -> Option<YearEstimate> {
        let last = self.last()?;
        let days = Duration::days(YEAR_FROM_DAYS);
        if today - last.date > days {
            return None;
        }
        let older = last.date.checked_sub(days)?;
        let count = self
            .readings
            .partition_point(|reading| reading.date <= older);
        let first = self.readings.get(count.checked_sub(1)?)?;
        let apart = (last.date - first.date).whole_days();
        (apart <= YEAR_TO_DAYS && last.km > first.km).then(|| YearEstimate {
            km: round_half_away(
                (last.km - first.km) * Decimal::from(DAYS_OF_A_YEAR) / Decimal::from(apart),
                0,
            ),
            readings: Span {
                from: first.date,
                to: last.date,
            },
        })
    }

    /// The reading on a day in whole kilometres: the last one up to then, moved on by the speed (if known) but not
    /// past the next one. Nothing before the first reading.
    #[must_use]
    pub fn on(&self, date: Date) -> Option<Decimal> {
        let next = self
            .readings
            .partition_point(|reading| reading.date <= date);
        let last = self.readings.get(next.checked_sub(1)?)?;
        let days = Decimal::from((date - last.date).whole_days());
        let km = last.km + self.km_per_day.unwrap_or_default() * days;
        let km = km.round_dp_with_strategy(0, RoundingStrategy::ToZero);
        let km = self
            .readings
            .get(next)
            .map_or(km, |next| km.min(next.km))
            .max(last.km);
        Some(km.min(ODOMETER_LIMIT_KM - Decimal::ONE))
    }

    /// The day since when the last reading and those before it are at or above `km`.
    fn read(&self, km: Decimal) -> Option<Date> {
        self.last().filter(|last| last.km >= km)?;
        let reached = self.readings.iter().find(|reading| reading.km >= km)?;
        Some(reached.date)
    }

    /// The day on which the odometer reaches `km` by the estimate, always after the last reading.
    #[must_use]
    pub fn estimated(&self, km: Decimal) -> Option<Date> {
        let last = self.last().filter(|last| last.km < km)?;
        let speed = self.km_per_day.filter(|speed| *speed > Decimal::ZERO)?;
        let days = ((km - last.km) / speed).ceil().to_i64()?;
        // Further away it says nothing.
        let days = (days <= 36_500).then(|| Duration::days(days.max(1)))?;
        last.date.checked_add(days)
    }

    /// Since when `km` counts as reached for a reminder, read or estimated; maybe a day to come.
    /// Without an estimate every new reading says it again, so it is the day of the last one.
    fn reached(&self, km: Decimal) -> Option<Date> {
        match self.read(km) {
            Some(_) if self.km_per_day.is_none() => self.last().map(|last| last.date),
            Some(date) => Some(date),
            None => self.estimated(km),
        }
    }
}

/// How early a person wants to know.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lead {
    pub days: u32,
    pub km: Decimal,
}

impl Lead {
    /// The person's lead for a plan without its own: at most about a quarter of a short interval (7 days for
    /// each month, a fifth of the kilometres). *Why: 30 days ahead of a monthly payment would be always.*
    #[must_use]
    pub fn for_repeat(self, repeat: &Repeat) -> Self {
        let days = repeat
            .months
            .map_or(self.days, |months| self.days.min(months.saturating_mul(7)));
        let km = repeat
            .km
            .map_or(self.km, |km| self.km.min(km / Decimal::from(5)));
        Self { days, km }
    }
}

/// What a person is told, in this order and each once per occurrence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    /// Inside the lead.
    Early,
    Due,
    /// A week late, by a date or a real reading.
    Overdue,
}

/// The highest stage a plan has reached, and since when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reached {
    pub stage: Stage,
    pub since: Date,
}

fn highest(
    stages: impl IntoIterator<Item = (Stage, Option<Date>)>,
    today: Date,
) -> Option<Reached> {
    stages
        .into_iter()
        .filter_map(|(stage, since)| {
            Some(Reached {
                stage,
                since: since?,
            })
        })
        .filter(|reached| reached.since <= today)
        // The same stage by the date and by the odometer: whichever came first.
        .max_by_key(|reached| (reached.stage, std::cmp::Reverse(reached.since)))
}

fn back(date: Date, days: u32) -> Date {
    date.saturating_sub(Duration::days(i64::from(days)))
}

fn on(date: Date, days: i64) -> Date {
    date.saturating_add(Duration::days(days))
}

/// The stage of a plan's due date or odometer. `automatic`: the app enters it by itself, so it is told
/// about only when that did not happen.
#[must_use]
pub fn due_stage(
    due: &Due,
    lead: &Lead,
    odometer: &Odometer,
    automatic: bool,
    today: Date,
) -> Option<Reached> {
    if automatic {
        let late = |days| due.date.map(|date| on(date, days));
        let stages = [
            (Stage::Due, late(AUTOMATIC_LATE_DAYS)),
            (Stage::Overdue, late(OVERDUE_AFTER_DAYS)),
        ];
        return highest(stages, today);
    }
    let by_date = due.date.map(|date| {
        [
            (Stage::Early, Some(back(date, lead.days))),
            (Stage::Due, Some(date)),
            (Stage::Overdue, Some(on(date, OVERDUE_AFTER_DAYS))),
        ]
    });
    let by_km = due.km.map(|km| {
        [
            (Stage::Early, odometer.reached(km - lead.km)),
            (Stage::Due, odometer.reached(km)),
            (
                Stage::Overdue,
                odometer.read(km).map(|date| on(date, OVERDUE_AFTER_DAYS)),
            ),
        ]
    });
    highest(by_date.into_iter().chain(by_km).flatten(), today)
}

/// The stage of a contract's notice deadline: nothing once it has passed.
#[must_use]
pub fn notice_stage(deadline: Date, lead_days: u32, today: Date) -> Option<Reached> {
    if today > deadline {
        return None;
    }
    let due = on(deadline, -NOTICE_DUE_DAYS).max(back(deadline, lead_days));
    let stages = [
        (Stage::Early, Some(back(deadline, lead_days))),
        (Stage::Due, Some(due)),
    ];
    highest(stages, today)
}

/// How a plan stands in a list, today. Unlike a [`Stage`] it says "overdue" from the first day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Standing {
    Later,
    /// Inside the lead.
    Soon,
    /// Today, or by the estimate.
    Due,
    /// By a date or a real reading.
    Overdue,
}

#[must_use]
pub fn due_standing(
    due: &Due,
    lead: &Lead,
    odometer: &Odometer,
    automatic: bool,
    today: Date,
) -> Standing {
    if automatic {
        let late = due
            .date
            .is_some_and(|date| on(date, AUTOMATIC_LATE_DAYS) <= today);
        return if late {
            Standing::Overdue
        } else {
            Standing::Later
        };
    }
    let by_date = due.date.map_or(Standing::Later, |date| {
        if today > date {
            Standing::Overdue
        } else if today == date {
            Standing::Due
        } else if today >= back(date, lead.days) {
            Standing::Soon
        } else {
            Standing::Later
        }
    });
    let by_km = due.km.map_or(Standing::Later, |km| {
        let reached = |km| odometer.reached(km).is_some_and(|since| since <= today);
        if odometer.last().is_some_and(|last| last.km > km) {
            Standing::Overdue
        } else if reached(km) {
            Standing::Due
        } else if reached(km - lead.km) {
            Standing::Soon
        } else {
            Standing::Later
        }
    });
    by_date.max(by_km)
}

/// How a contract's notice deadline stands; nothing once it has passed.
#[must_use]
pub fn notice_standing(deadline: Date, lead_days: u32, today: Date) -> Option<Standing> {
    if today > deadline {
        return None;
    }
    Some(match notice_stage(deadline, lead_days, today) {
        None => Standing::Later,
        Some(reached) if reached.stage == Stage::Early => Standing::Soon,
        Some(_) => Standing::Due,
    })
}
