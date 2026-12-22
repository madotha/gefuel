//! Exchange rate and conversion of a stop's amount paid into its vehicle's currency
//! (architecture section 5, "Currency").
//!
//! API, mirrored one to one in `frontend/src/lib/calc/fx.ts`:
//!
//! | Rust              | TypeScript       | Does                                                        |
//! |-------------------|------------------|-------------------------------------------------------------|
//! | `cross_rate`      | `crossRate`      | `eur_rate(vehicle) / eur_rate(stop)`, 8 decimals                |
//! | `convert_to_vehicle`  | `convertToVehicle`   | `paid_total x fx_rate`, the vehicle currency's decimals         |
//! | `ecb_rate`        | `ecbRate`        | Rate from a list of ECB rates for a stop's local date       |
//! | `resolve_fx`      | `resolveFx`      | Same currency, typed (`manual`) or ECB rate; else required  |
//!
//! `fx_rate` is the number of units of the vehicle's currency for 1 unit of the stop's currency.
//! Rounding is half away from zero, as everywhere.

use rust_decimal::Decimal;
use time::{Date, Duration};

use crate::pricing::{ErrorCode, Field, PricingError, check, round_half_away};

/// Decimals of a cross rate (and the most a typed rate may have): `NUMERIC(18,8)`.
pub const FX_RATE_DECIMALS: u32 = 8;
/// How far back an ECB rate may lie before the stop's local date.
pub const MAX_RATE_AGE_DAYS: i64 = 7;
/// The currency the ECB rates are quoted against (its own rate is 1).
pub const EUR: &str = "EUR";

fn max_fx_rate() -> Decimal {
    Decimal::new(10_000_000_000, 0) // NUMERIC(18,8)
}

/// Where a stop's rate comes from (`fx_source`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FxSource {
    /// Stop and vehicle in the same currency; the rate is 1.
    Same,
    /// Cross rate from the ECB euro reference rates.
    Ecb,
    /// Typed by the user; stored as typed and never replaced.
    Manual,
}

impl FxSource {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Same => "same",
            Self::Ecb => "ecb",
            Self::Manual => "manual",
        }
    }
}

/// One published ECB rate (a row of `exchange_rates`): units of `currency` per 1 EUR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EurRate {
    pub rate_date: Date,
    pub currency: String,
    pub eur_rate: Decimal,
}

/// The rate fixed for a stop (`fx_rate`, `fx_source`, `fx_rate_date`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fx {
    pub rate: Decimal,
    pub source: FxSource,
    /// The ECB publication date used; `None` for `same` and `manual`.
    pub rate_date: Option<Date>,
}

/// `vehicle_eur_rate / stop_eur_rate`, rounded to 8 decimals: the vehicle currency per 1 unit of the
/// stop currency, from two rates per 1 EUR (EUR itself: 1).
///
/// # Panics
/// If `stop_eur_rate` is zero (published rates are positive).
#[must_use]
pub fn cross_rate(stop_eur_rate: Decimal, vehicle_eur_rate: Decimal) -> Decimal {
    round_half_away(vehicle_eur_rate / stop_eur_rate, FX_RATE_DECIMALS)
}

/// `paid_total x fx_rate`, rounded to the vehicle currency's `vehicle_decimals`: `paid_total_vehicle`.
#[must_use]
pub fn convert_to_vehicle(paid_total: Decimal, fx_rate: Decimal, vehicle_decimals: u32) -> Decimal {
    round_half_away(paid_total * fx_rate, vehicle_decimals)
}

fn eur_rate_on(rates: &[EurRate], currency: &str, date: Date) -> Option<Decimal> {
    if currency == EUR {
        return Some(Decimal::ONE);
    }
    rates
        .iter()
        .find(|r| r.rate_date == date && r.currency == currency && r.eur_rate > Decimal::ZERO)
        .map(|r| r.eur_rate)
}

/// The ECB cross rate for a stop on `local_date`: from the newest publication date with
/// `rate_date <= local_date`, at most [`MAX_RATE_AGE_DAYS`] back, on which both currencies
/// have a rate (both rates always come from the same date). `None`: the rate must be typed.
/// `rates` may hold any dates and currencies, in any order.
#[must_use]
pub fn ecb_rate(
    rates: &[EurRate],
    stop_currency: &str,
    vehicle_currency: &str,
    local_date: Date,
) -> Option<Fx> {
    let oldest = local_date - Duration::days(MAX_RATE_AGE_DAYS);
    let mut dates: Vec<Date> = rates
        .iter()
        .map(|r| r.rate_date)
        .filter(|d| *d <= local_date && *d >= oldest)
        .collect();
    dates.sort_unstable();
    dates.dedup();
    dates.into_iter().rev().find_map(|date| {
        let stop = eur_rate_on(rates, stop_currency, date)?;
        let vehicle = eur_rate_on(rates, vehicle_currency, date)?;
        Some(Fx {
            rate: cross_rate(stop, vehicle),
            source: FxSource::Ecb,
            rate_date: Some(date),
        })
    })
}

/// Checks a typed rate: positive, at most 8 decimals, below `NUMERIC(18,8)`'s limit.
#[must_use]
pub fn validate_fx_rate(rate: Decimal) -> Option<PricingError> {
    let mut errors = Vec::new();
    check(
        &mut errors,
        Field::FxRate,
        rate,
        FX_RATE_DECIMALS,
        max_fx_rate(),
    );
    errors.pop()
}

/// The rate for a stop, in this order: the same currency gives 1 (`same`, a typed rate is
/// ignored); a typed rate is used as typed (`manual`); else the ECB rate of [`ecb_rate`].
/// Errors as `{field: fx_rate, code}`: an invalid typed rate (`not_positive`,
/// `too_many_decimals`, `too_large`), or no rate found (`fx_rate_required`).
pub fn resolve_fx(
    stop_currency: &str,
    vehicle_currency: &str,
    local_date: Date,
    typed_rate: Option<Decimal>,
    rates: &[EurRate],
) -> Result<Fx, PricingError> {
    if stop_currency == vehicle_currency {
        return Ok(Fx {
            rate: Decimal::ONE,
            source: FxSource::Same,
            rate_date: None,
        });
    }
    if let Some(rate) = typed_rate {
        if let Some(error) = validate_fx_rate(rate) {
            return Err(error);
        }
        return Ok(Fx {
            rate,
            source: FxSource::Manual,
            rate_date: None,
        });
    }
    ecb_rate(rates, stop_currency, vehicle_currency, local_date)
        .ok_or_else(|| PricingError::new(Field::FxRate, ErrorCode::FxRateRequired))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    fn dec(text: &str) -> Decimal {
        Decimal::from_str(text).unwrap()
    }

    #[test]
    fn cross_rates_and_conversion() {
        assert_eq!(
            cross_rate(dec("24.500"), dec("0.9412")).to_string(),
            "0.03841633"
        );
        assert_eq!(
            cross_rate(dec("0.9412"), Decimal::ONE).to_string(),
            "1.06247344"
        );
        assert_eq!(
            convert_to_vehicle(dec("1.00"), dec("0.125"), 2).to_string(),
            "0.13"
        );
        assert_eq!(
            convert_to_vehicle(dec("60.00"), Decimal::ONE, 2).to_string(),
            "60.00"
        );
    }

    #[test]
    fn typed_rates_are_checked() {
        assert_eq!(validate_fx_rate(dec("0.95")), None);
        assert_eq!(
            validate_fx_rate(dec("0")).map(|e| e.code),
            Some(ErrorCode::NotPositive)
        );
        assert_eq!(
            validate_fx_rate(dec("0.123456789")).map(|e| e.code),
            Some(ErrorCode::TooManyDecimals)
        );
        assert_eq!(
            validate_fx_rate(dec("10000000000")).map(|e| e.code),
            Some(ErrorCode::TooLarge)
        );
    }
}
