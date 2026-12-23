//! `/exchange-rates`: the automatic rate a fuel stop would get, for the form. Rates are
//! public data; nothing here depends on the user.

use axum::{
    Json,
    extract::{Query, State, rejection::QueryRejection},
};
use gefuel_calc::{FxSource, resolve_fx};
use serde::{Deserialize, Serialize};
use time::{Date, Duration, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};

use crate::{
    api::vehicles::{date_text, decimal_text, earliest_date, parse_date},
    currency,
    error::{ApiError, FieldError, ProblemDoc},
    rates::NoRate,
    web::AppState,
};

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub struct RateQuery {
    /// ISO 4217 code of the stop's currency.
    #[param(value_type = String, required = true)]
    pub from: Option<String>,
    /// ISO 4217 code of the vehicle's currency.
    #[param(value_type = String, required = true)]
    pub to: Option<String>,
    /// The stop's date as entered, `YYYY-MM-DD`; from 1886 to tomorrow (UTC).
    #[param(value_type = String, format = Date, required = true)]
    pub date: Option<String>,
}

/// Why there is no automatic rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum NoRateReason {
    /// Automatic rates are switched off on this instance.
    Off,
    /// The ECB has no rate for one of the currencies around that day.
    NotCovered,
    /// The rates are being fetched: ask again in a few seconds.
    Loading,
    /// The rates could not be fetched; asking again later may help.
    Unavailable,
}

/// The automatic rate for a stop, or why there is none.
#[derive(Debug, Serialize, ToSchema)]
pub struct RateResponse {
    /// Units of `to` for 1 unit of `from`; `null`: it has to be typed.
    pub rate: Option<String>,
    /// The day the ECB published it: the newest one up to `date`, at most 7 days
    /// before. `null` without a rate, and for the same currency (rate 1).
    #[schema(format = Date)]
    pub rate_date: Option<String>,
    /// Only without a rate.
    pub reason: Option<NoRateReason>,
}

fn check_date(typed: Option<&str>, now: OffsetDateTime) -> Result<Date, &'static str> {
    let date = parse_date(typed.ok_or("required")?).ok_or("invalid")?;
    if date < earliest_date() || date > (now + Duration::DAY).date() {
        return Err("out_of_range");
    }
    Ok(date)
}

fn check_currency(typed: Option<String>) -> Result<String, &'static str> {
    typed
        .ok_or("required")
        .and_then(|code| match currency::decimals(&code) {
            Some(_) => Ok(code),
            None => Err("unknown_currency"),
        })
}

/// The rate a fuel stop gets when none is typed: the ECB's euro reference rates of the
/// newest day up to the stop's date. May wait a few seconds while older rates are fetched.
#[utoipa::path(
    get,
    path = "/exchange-rates",
    operation_id = "show_exchange_rate",
    tag = "fuel-stops",
    params(RateQuery),
    responses(
        (status = 200, description = "The rate, or why there is none", body = RateResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`from`, `to`: `required`, `unknown_currency`; `date`: `required`, `invalid`, `out_of_range`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn show(
    State(state): State<AppState>,
    query: Result<Query<RateQuery>, QueryRejection>,
) -> Result<Json<RateResponse>, ApiError> {
    let Query(query) = query.map_err(|_| ApiError::field("date", "invalid"))?;
    let from = check_currency(query.from);
    let to = check_currency(query.to);
    let date = check_date(query.date.as_deref(), OffsetDateTime::now_utc());
    let (from, to, date) = match (from, to, date) {
        (Ok(from), Ok(to), Ok(date)) => (from, to, date),
        (from, to, date) => {
            let errors = [("from", from.err()), ("to", to.err()), ("date", date.err())];
            return Err(ApiError::Validation(
                errors
                    .into_iter()
                    .filter_map(|(field, code)| Some(FieldError::new(field, code?)))
                    .collect(),
            ));
        }
    };
    if from != to {
        state.rates.ensure(&state.pool, date).await?;
    }
    let mut connection = state.pool.acquire().await?;
    let stored = state
        .rates
        .stored(&mut connection, [&from, &to], date)
        .await?;
    Ok(Json(match resolve_fx(&from, &to, date, None, &stored) {
        Ok(fx) => RateResponse {
            rate: Some(decimal_text(fx.rate)),
            rate_date: match fx.source {
                FxSource::Ecb => fx.rate_date.map(date_text),
                FxSource::Same | FxSource::Manual => None,
            },
            reason: None,
        },
        Err(_) => RateResponse {
            rate: None,
            rate_date: None,
            reason: Some(match state.rates.why_none(&mut connection, date).await? {
                NoRate::Off => NoRateReason::Off,
                NoRate::NotCovered => NoRateReason::NotCovered,
                NoRate::Loading => NoRateReason::Loading,
                NoRate::Unavailable => NoRateReason::Unavailable,
            }),
        },
    }))
}
