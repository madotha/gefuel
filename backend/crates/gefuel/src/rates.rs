//! Automatic exchange rates: which stored ECB rates there are for a day, and when
//! which file is fetched (architecture, section 5, "Currency").
//!
//! Which rate a stop gets is decided by `gefuel_calc::resolve_fx`; this module only
//! makes sure that the rates it chooses from are there. Without them, or without an
//! answer from the ECB, a rate can always be typed.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use gefuel_calc::EurRate;
use sqlx::{PgConnection, PgPool};
use time::{Date, Month, OffsetDateTime, Weekday};
use tokio::time::Instant;

use crate::{
    config::FxProvider,
    db::{self, JobLock},
    ecb::{self, Ecb, FIRST_DAY, FetchError, File, ParseError, Source},
};

/// How long a request waits for a file before it goes on without it.
const REQUEST_WAIT: Duration = Duration::from_secs(10);
/// No request asks for a file again this soon after it could not be had ...
const PAUSE_AFTER_FAILURE: Duration = Duration::from_mins(10);
/// ... or after it was stored: what was not in it will not be there a moment later.
const PAUSE_AFTER_SUCCESS: Duration = Duration::from_hours(12);
/// Days before today the 90-day file is trusted to cover.
const NINETY_DAYS_REACH: i64 = 80;

/// Easter Sunday (Gregorian calendar, the "anonymous" algorithm).
#[allow(clippy::many_single_char_names)] // the letters of the published algorithm
fn easter(year: i32) -> Date {
    let a = year % 19;
    let (b, c) = (year / 100, year % 100);
    let (d, e) = (b / 4, b % 4);
    let g = (8 * b + 13) / 25;
    let h = (19 * a + b - d - g + 15) % 30;
    let (i, k) = (c / 4, c % 4);
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 19 * l) / 433;
    let month = (h + l - 7 * m + 90) / 25;
    let day = (h + l - 7 * m + 33 * month + 19) % 32;
    let month = if month == 3 {
        Month::March
    } else {
        Month::April
    };
    Date::from_calendar_date(year, month, u8::try_from(day).unwrap_or(1)).unwrap_or(FIRST_DAY)
}

/// Whether the ECB publishes rates on this day: not on weekends and the holidays of its
/// payment system (1 January, Good Friday, Easter Monday, 1 May, 25 and 26 December).
/// Only decides when to ask; which rate counts follows from the rates themselves.
fn is_publication_day(date: Date) -> bool {
    if matches!(date.weekday(), Weekday::Saturday | Weekday::Sunday) {
        return false;
    }
    if matches!(
        (date.month(), date.day()),
        (Month::January | Month::May, 1) | (Month::December, 25 | 26)
    ) {
        return false;
    }
    let from_easter = (date - easter(date.year())).whole_days();
    from_easter != -2 && from_easter != 1
}

/// The newest publication day up to and including `date`.
fn last_publication(date: Date) -> Date {
    let mut day = date;
    while !is_publication_day(day) {
        day = day.previous_day().unwrap_or(FIRST_DAY);
    }
    day
}

/// Whether `newest`, the newest stored day that may count for `date`, is the one that
/// counts: nothing newer was published. Today's own rates may still come.
fn is_complete(newest: Option<Date>, date: Date, today: Date) -> bool {
    let mut expected = last_publication(date.min(today));
    if expected == today {
        expected = last_publication(today.previous_day().unwrap_or(today));
    }
    newest.is_some_and(|newest| newest >= expected)
}

/// The smallest file that covers a date.
fn file_for(date: Date, today: Date) -> File {
    if date >= today.saturating_sub(time::Duration::days(NINETY_DAYS_REACH)) {
        File::NinetyDays
    } else {
        File::History
    }
}

/// What the regular job fetches: nothing while the newest rates are there; the daily
/// file when only the last publication is missing; the 90-day file on an empty table and
/// after a time without fetching.
fn due(newest: Option<Date>, today: Date) -> Option<File> {
    let last = last_publication(today);
    match newest {
        Some(newest) if newest >= last => None,
        Some(newest) if newest >= last_publication(last.previous_day().unwrap_or(last)) => {
            Some(File::Daily)
        }
        _ => Some(File::NinetyDays),
    }
}

/// Why a file was not stored. Safe to log: nothing of a row or an answer.
#[derive(Debug, thiserror::Error)]
pub enum RatesError {
    #[error("another instance is fetching")]
    Busy,
    #[error(transparent)]
    Fetch(#[from] FetchError),
    #[error(transparent)]
    Parse(#[from] ParseError),
    #[error("{}", db::error_for_log(.0))]
    Database(#[from] sqlx::Error),
}

/// Why there is no rate for a day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoRate {
    /// Automatic rates are switched off (`FX_PROVIDER=none`).
    Off,
    /// The ECB has no rate for one of the currencies on that day.
    NotCovered,
    /// A file with rates is being fetched right now.
    Loading,
    /// The rates are not here and cannot be fetched right now.
    Unavailable,
}

pub struct Rates {
    /// `None`: `FX_PROVIDER=none`.
    source: Option<Arc<dyn Source>>,
    /// Until when no request asks for a file.
    paused: Mutex<HashMap<File, Instant>>,
    /// One fetch at a time; whoever waited for it looks again first.
    fetching: tokio::sync::Mutex<()>,
}

impl Rates {
    #[must_use]
    pub fn new(provider: FxProvider) -> Self {
        Self::from(match provider {
            FxProvider::Ecb => Some(Arc::new(Ecb::new())),
            FxProvider::None => None,
        })
    }

    /// With another source of the files (tests: saved ones).
    #[must_use]
    pub fn with_source(source: Arc<dyn Source>) -> Self {
        Self::from(Some(source))
    }

    fn from(source: Option<Arc<dyn Source>>) -> Self {
        Self {
            source,
            paused: Mutex::default(),
            fetching: tokio::sync::Mutex::new(()),
        }
    }

    #[must_use]
    pub fn is_on(&self) -> bool {
        self.source.is_some()
    }

    fn is_paused(&self, file: File) -> bool {
        let paused = self.paused.lock().unwrap_or_else(PoisonError::into_inner);
        paused.get(&file).is_some_and(|end| *end > Instant::now())
    }

    fn pause(&self, file: File, time: Duration) {
        let mut paused = self.paused.lock().unwrap_or_else(PoisonError::into_inner);
        paused.insert(file, Instant::now() + time);
    }

    /// Fetches a file and stores its rates: all, or none. In one transaction, whose lock
    /// keeps other instances from doing the same.
    async fn load(&self, source: &dyn Source, pool: &PgPool, file: File) -> Result<(), RatesError> {
        let result = async {
            let mut tx = pool.begin().await?;
            if !db::try_job_lock(&mut tx, JobLock::ExchangeRates).await? {
                return Err(RatesError::Busy);
            }
            let stored = async {
                let xml = source.fetch(file).await?;
                let rates = ecb::parse(&xml, file, OffsetDateTime::now_utc().date())?;
                Ok(db::exchange_rates::store(&mut *tx, &rates).await?)
            }
            .await;
            match stored {
                Ok(changed) => {
                    tx.commit().await?;
                    tracing::info!(file = file.name(), changed, "exchange rates stored");
                    Ok(())
                }
                // The lock is free again when this returns, not a moment later: who comes next would take it for another
                // instance at work, and do nothing.
                Err(error) => {
                    let _ = tx.rollback().await;
                    Err(error)
                }
            }
        }
        .await;
        match &result {
            Ok(()) => self.pause(file, PAUSE_AFTER_SUCCESS),
            Err(RatesError::Busy) => {}
            Err(_) => self.pause(file, PAUSE_AFTER_FAILURE),
        }
        result
    }

    /// The regular job: fetches the newest rates unless they are there.
    pub async fn refresh(&self, pool: &PgPool) -> Result<(), RatesError> {
        let Some(source) = &self.source else {
            return Ok(());
        };
        let _fetching = self.fetching.lock().await;
        let newest = db::exchange_rates::newest(pool).await?;
        match due(newest, OffsetDateTime::now_utc().date()) {
            None => Ok(()),
            Some(file) => match self.load(source.as_ref(), pool, file).await {
                // It fetches the same file.
                Err(RatesError::Busy) => Ok(()),
                result => result,
            },
        }
    }

    async fn is_ready(pool: &PgPool, date: Date) -> Result<bool, sqlx::Error> {
        let newest = db::exchange_rates::newest_for(pool, date).await?;
        Ok(is_complete(newest, date, OffsetDateTime::now_utc().date()))
    }

    /// Sees to it that the rates for `date` are stored, if the ECB has them: fetches the
    /// file that covers it and waits a few seconds for it. Whatever comes of it, the caller
    /// goes on and looks what is there. Call it without holding a database connection.
    pub async fn ensure(self: &Arc<Self>, pool: &PgPool, date: Date) -> Result<(), sqlx::Error> {
        let Some(source) = self.source.clone() else {
            return Ok(());
        };
        let file = file_for(date, OffsetDateTime::now_utc().date());
        if date < FIRST_DAY || Self::is_ready(pool, date).await? || self.is_paused(file) {
            return Ok(());
        }
        let (rates, pool) = (Arc::clone(self), pool.clone());
        // On its own: a request that gives up does not break the download off.
        let fetched = tokio::spawn(async move {
            let _fetching = rates.fetching.lock().await;
            if rates.is_paused(file) || Self::is_ready(&pool, date).await.unwrap_or(false) {
                return;
            }
            if let Err(error) = rates.load(source.as_ref(), &pool, file).await {
                tracing::warn!(file = file.name(), %error, "exchange rates not fetched");
            }
        });
        let _ = tokio::time::timeout(REQUEST_WAIT, fetched).await;
        Ok(())
    }

    /// The stored rates that may count for a stop on `date`; none while automatic rates are
    /// off, also when some were stored before.
    pub async fn stored(
        &self,
        conn: &mut PgConnection,
        currencies: [&str; 2],
        date: Date,
    ) -> Result<Vec<EurRate>, sqlx::Error> {
        if self.is_on() {
            db::exchange_rates::for_date(conn, currencies, date).await
        } else {
            Ok(Vec::new())
        }
    }

    /// Why nothing was found for a day in [`Self::stored`].
    pub async fn why_none(
        &self,
        conn: &mut PgConnection,
        date: Date,
    ) -> Result<NoRate, sqlx::Error> {
        if !self.is_on() {
            return Ok(NoRate::Off);
        }
        let any = db::exchange_rates::newest_for(conn, date).await?.is_some();
        Ok(if any || date < FIRST_DAY {
            NoRate::NotCovered
        } else if self.fetching.try_lock().is_err() {
            // The history takes longer than a request waits.
            NoRate::Loading
        } else {
            NoRate::Unavailable
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(year: i32, month: u8, day: u8) -> Date {
        Date::from_calendar_date(year, Month::try_from(month).unwrap(), day).unwrap()
    }

    #[test]
    fn easter_and_the_other_days_without_rates() {
        for (year, month, date) in [
            (1999, 4, 4),
            (2000, 4, 23),
            (2008, 3, 23),
            (2011, 4, 24),
            (2024, 3, 31),
            (2025, 4, 20),
            (2026, 4, 5),
            (2038, 4, 25),
        ] {
            assert_eq!(easter(year), day(year, month, date));
        }
        for (month, date) in [(1, 1), (4, 3), (4, 6), (5, 1), (12, 25), (12, 26), (3, 14)] {
            assert!(
                !is_publication_day(day(2026, month, date)),
                "{month}-{date}"
            );
        }
        for (month, date) in [(1, 2), (4, 2), (4, 7), (12, 24), (12, 28), (3, 13)] {
            assert!(is_publication_day(day(2026, month, date)), "{month}-{date}");
        }
        // Easter Monday: the Thursday before.
        assert_eq!(last_publication(day(2026, 4, 6)), day(2026, 4, 2));
        assert_eq!(last_publication(day(2026, 3, 13)), day(2026, 3, 13));
    }

    #[test]
    fn the_job_fetches_what_is_missing_and_no_more() {
        let friday = day(2026, 3, 13);
        let monday = day(2026, 3, 16);
        assert_eq!(due(None, monday), Some(File::NinetyDays));
        // Friday's rates last until Monday; a gap is filled with the 90-day file.
        for (newest, today, file) in [
            (friday, friday, None),
            (friday, day(2026, 3, 15), None),
            (friday, monday, Some(File::Daily)),
            (monday, monday, None),
            (day(2026, 3, 12), monday, Some(File::NinetyDays)),
            // Over Easter nothing is missing.
            (day(2026, 4, 2), day(2026, 4, 6), None),
            (day(2026, 4, 2), day(2026, 4, 7), Some(File::Daily)),
        ] {
            assert_eq!(due(Some(newest), today), file, "{newest} {today}");
        }
    }

    #[test]
    fn a_day_is_complete_with_the_last_publication_before_it() {
        let today = day(2026, 3, 18); // a Wednesday
        let friday = day(2026, 3, 13);
        assert!(!is_complete(None, friday, today));
        assert!(is_complete(Some(friday), day(2026, 3, 15), today));
        // Monday's rates exist, Friday's do not count for Monday.
        assert!(!is_complete(Some(friday), day(2026, 3, 16), today));
        // Today before publication, and tomorrow: yesterday's will do.
        assert!(is_complete(Some(day(2026, 3, 17)), today, today));
        assert!(is_complete(Some(day(2026, 3, 17)), day(2026, 3, 19), today));
        assert!(!is_complete(Some(day(2026, 3, 16)), today, today));

        assert_eq!(file_for(today, today), File::NinetyDays);
        assert_eq!(file_for(day(2025, 12, 28), today), File::NinetyDays);
        assert_eq!(file_for(day(2025, 12, 27), today), File::History);
    }
}
