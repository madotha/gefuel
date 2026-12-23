//! `exchange_rates`: the ECB's euro reference rates. Public data, nothing of users.

use gefuel_calc::{EurRate, fx::MAX_RATE_AGE_DAYS};
use sqlx::PgExecutor;
use time::{Date, Duration};

/// The first day a rate for `date` may be from.
fn oldest(date: Date) -> Date {
    date.saturating_sub(Duration::days(MAX_RATE_AGE_DAYS))
}

/// The rates of both currencies that may count for `date`, for `resolve_fx`. The
/// euro has none: it is always 1.
pub async fn for_date(
    executor: impl PgExecutor<'_>,
    currencies: [&str; 2],
    date: Date,
) -> Result<Vec<EurRate>, sqlx::Error> {
    let currencies = currencies.map(str::to_owned);
    sqlx::query_as!(
        EurRate,
        r#"SELECT rate_date, currency AS "currency!", eur_rate FROM exchange_rates
           WHERE rate_date BETWEEN $1 AND $2 AND currency = ANY($3::text[])"#,
        oldest(date),
        date,
        &currencies[..],
    )
    .fetch_all(executor)
    .await
}

/// The newest day with rates that may count for `date`.
pub async fn newest_for(
    executor: impl PgExecutor<'_>,
    date: Date,
) -> Result<Option<Date>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT max(rate_date) FROM exchange_rates WHERE rate_date BETWEEN $1 AND $2",
        oldest(date),
        date,
    )
    .fetch_one(executor)
    .await
}

/// The newest day with rates.
pub async fn newest(executor: impl PgExecutor<'_>) -> Result<Option<Date>, sqlx::Error> {
    sqlx::query_scalar!("SELECT max(rate_date) FROM exchange_rates")
        .fetch_one(executor)
        .await
}

/// Stores published rates. A rate the ECB has corrected since replaces the old
/// one; saved stops keep the rate they were saved with. Returns how many rows
/// are new or changed.
pub async fn store(executor: impl PgExecutor<'_>, rates: &[EurRate]) -> Result<u64, sqlx::Error> {
    let dates: Vec<Date> = rates.iter().map(|rate| rate.rate_date).collect();
    let currencies: Vec<String> = rates.iter().map(|rate| rate.currency.clone()).collect();
    let values: Vec<rust_decimal::Decimal> = rates.iter().map(|rate| rate.eur_rate).collect();
    let done = sqlx::query!(
        "INSERT INTO exchange_rates AS known (rate_date, currency, eur_rate)
         SELECT * FROM unnest($1::date[], $2::text[], $3::numeric[])
         ON CONFLICT (rate_date, currency) DO UPDATE
             SET eur_rate = EXCLUDED.eur_rate, fetched_at = now()
             WHERE known.eur_rate <> EXCLUDED.eur_rate",
        &dates,
        &currencies,
        &values,
    )
    .execute(executor)
    .await?;
    Ok(done.rows_affected())
}
