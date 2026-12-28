//! Pricing and coupon of a fuel stop (architecture section 5, "Pricing and coupon").
//!
//! API, mirrored one to one in `frontend/src/lib/calc/pricing.ts` (camelCase names there,
//! the same field names and error codes as strings):
//!
//! | Rust                       | TypeScript               | Does                                              |
//! |----------------------------|--------------------------|---------------------------------------------------|
//! | `price_per_l`              | `pricePerL`              | `total / volume_l`, 3 decimals                    |
//! | `total_from_price_per_l`   | `totalFromPricePerL`     | `volume_l x price_per_l`, `d` decimals            |
//! | `paid_total_with_coupon`   | `paidTotalWithCoupon`    | `pump_total - volume_l x coupon`, `d` decimals    |
//! | `validate_pricing`         | `validatePricing`        | Input errors, all at once                         |
//! | `compute_pricing`          | `computePricing`         | Validate, then derive everything                  |
//!
//! Rounding is half away from zero, once, at the end of each formula. Derived values have
//! exactly the scale they are rounded to (prices 3, totals `d`); typed values are returned
//! unchanged. Errors are `{field, code}` pairs, ready for the API's validation response.

use rust_decimal::{Decimal, RoundingStrategy};

/// Decimals allowed in a volume (litres).
pub const VOLUME_DECIMALS: u32 = 3;
/// Decimals allowed in, and derived for, a price per litre.
pub const PRICE_PER_L_DECIMALS: u32 = 3;
/// Decimals allowed in a coupon per litre.
pub const COUPON_DECIMALS: u32 = 4;
/// Most decimals a currency may have (totals are stored as `NUMERIC(12,3)`).
pub const MAX_CURRENCY_DECIMALS: u32 = 3;

// Exclusive upper limits, from the `NUMERIC` columns of `fuel_stops`.
fn max_volume() -> Decimal {
    Decimal::new(10_000, 0) // NUMERIC(7,3)
}
fn max_price_per_l() -> Decimal {
    Decimal::new(1_000_000, 0) // NUMERIC(9,3)
}
fn max_total() -> Decimal {
    Decimal::new(1_000_000_000, 0) // NUMERIC(12,3)
}
fn max_coupon() -> Decimal {
    Decimal::new(1_000, 0) // NUMERIC(7,4)
}

/// The input field an error belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    VolumeL,
    PumpTotal,
    PumpPricePerL,
    CouponPerL,
    PaidTotal,
    CurrencyDecimals,
    /// The exchange rate of a stop in another currency than its vehicle's (see [`crate::fx`]).
    FxRate,
}

impl Field {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::VolumeL => "volume_l",
            Self::PumpTotal => "pump_total",
            Self::PumpPricePerL => "pump_price_per_l",
            Self::CouponPerL => "coupon_per_l",
            Self::PaidTotal => "paid_total",
            Self::CurrencyDecimals => "currency_decimals",
            Self::FxRate => "fx_rate",
        }
    }
}

/// Stable error codes (`snake_case`), part of the API contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    /// Negative, or a derived value that rounds to zero. Of volume, coupon and exchange rate also zero.
    NotPositive,
    /// More decimals than allowed (trailing zeros do not count).
    TooManyDecimals,
    /// Above what the database column holds.
    TooLarge,
    /// The coupon makes the calculated amount paid zero or negative.
    CouponTooLarge,
    /// The fuel was free: there is nothing to take off, and no other amount paid.
    NotAllowed,
    /// Currency decimals outside 0 to 3 (a programming error, not user input).
    OutOfRange,
    /// No automatic exchange rate for the stop's date; the user must type one.
    FxRateRequired,
}

impl ErrorCode {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotPositive => "not_positive",
            Self::TooManyDecimals => "too_many_decimals",
            Self::TooLarge => "too_large",
            Self::CouponTooLarge => "coupon_too_large",
            Self::NotAllowed => "not_allowed",
            Self::OutOfRange => "out_of_range",
            Self::FxRateRequired => "fx_rate_required",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PricingError {
    pub field: Field,
    pub code: ErrorCode,
}

impl PricingError {
    pub(crate) fn new(field: Field, code: ErrorCode) -> Self {
        Self { field, code }
    }
}

/// Which pump price the user typed (`price_entry`); that one is authoritative.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriceEntry {
    Total(Decimal),
    Unit(Decimal),
}

impl PriceEntry {
    /// Typed as 0: the fuel was free. A price that only rounds to 0 is none.
    #[must_use]
    pub fn is_free(self) -> bool {
        let (Self::Total(price) | Self::Unit(price)) = self;
        price.is_zero()
    }
}

/// Whether the amount paid is calculated or typed from the receipt (`paid_entry`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaidEntry {
    Calculated,
    Typed(Decimal),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PricingInput {
    pub volume_l: Decimal,
    pub price: PriceEntry,
    pub coupon_per_l: Option<Decimal>,
    pub paid: PaidEntry,
    /// Decimals of the stop's currency (0 to 3).
    pub currency_decimals: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pricing {
    pub pump_total: Decimal,
    pub pump_price_per_l: Decimal,
    pub paid_total: Decimal,
    /// For display and charts only; not stored.
    pub paid_price_per_l: Decimal,
}

/// Rounds half away from zero to exactly `dp` decimals (the scale is `dp` afterwards).
#[must_use]
pub fn round_half_away(value: Decimal, dp: u32) -> Decimal {
    let mut rounded = value.round_dp_with_strategy(dp, RoundingStrategy::MidpointAwayFromZero);
    rounded.rescale(dp);
    rounded
}

/// `total / volume_l`, rounded to 3 decimals. Used for the pump and the paid price.
///
/// # Panics
/// If `volume_l` is zero (validated before by [`validate_pricing`]).
#[must_use]
pub fn price_per_l(total: Decimal, volume_l: Decimal) -> Decimal {
    round_half_away(total / volume_l, PRICE_PER_L_DECIMALS)
}

/// `volume_l x price_per_l`, rounded to the currency's `decimals`.
#[must_use]
pub fn total_from_price_per_l(volume_l: Decimal, price_per_l: Decimal, decimals: u32) -> Decimal {
    round_half_away(volume_l * price_per_l, decimals)
}

/// `pump_total - volume_l x coupon_per_l` (no coupon: `pump_total`), rounded once, at the end,
/// to the currency's `decimals`. May be zero or negative; [`compute_pricing`] refuses that.
#[must_use]
pub fn paid_total_with_coupon(
    pump_total: Decimal,
    volume_l: Decimal,
    coupon_per_l: Option<Decimal>,
    decimals: u32,
) -> Decimal {
    let discount = coupon_per_l.map_or(Decimal::ZERO, |coupon| volume_l * coupon);
    round_half_away(pump_total - discount, decimals)
}

/// The pump total that belongs to an amount after the discount, so that
/// [`paid_total_with_coupon`] gives back exactly that amount. Where litres x coupon ends in
/// half a unit, plain rounding would be one unit too high.
#[must_use]
pub fn pump_total_before_coupon(
    after: Decimal,
    volume_l: Decimal,
    coupon_per_l: Option<Decimal>,
    decimals: u32,
) -> Decimal {
    let Some(coupon) = coupon_per_l else {
        return after;
    };
    let total = round_half_away(after + volume_l * coupon, decimals);
    if paid_total_with_coupon(total, volume_l, coupon_per_l, decimals) == after {
        total
    } else {
        total - Decimal::new(1, decimals)
    }
}

/// Why the amount paid differs from the pump total.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Savings {
    /// What the coupon took off; zero without one.
    pub discount: Decimal,
    /// What else was paid less (rounding, a rebate); negative when more was paid.
    pub rest: Decimal,
}

/// `pump_total = paid_total + discount + rest`, exactly: the discount is the pump total minus the
/// amount calculated with the coupon ([`paid_total_with_coupon`]), so it is rounded as that one is.
/// For display only; not stored.
#[must_use]
pub fn savings(
    pump_total: Decimal,
    volume_l: Decimal,
    coupon_per_l: Option<Decimal>,
    paid_total: Decimal,
    decimals: u32,
) -> Savings {
    let calculated = paid_total_with_coupon(pump_total, volume_l, coupon_per_l, decimals);
    Savings {
        discount: round_half_away(pump_total - calculated, decimals),
        rest: round_half_away(calculated - paid_total, decimals),
    }
}

/// Decimals as written, without trailing zeros (`1.850` has 2).
fn decimals_of(value: Decimal) -> u32 {
    value.normalize().scale()
}

pub(crate) fn check(
    errors: &mut Vec<PricingError>,
    field: Field,
    value: Decimal,
    max_decimals: u32,
    limit: Decimal,
) {
    let code = if value <= Decimal::ZERO {
        ErrorCode::NotPositive
    } else if decimals_of(value) > max_decimals {
        ErrorCode::TooManyDecimals
    } else if value >= limit {
        ErrorCode::TooLarge
    } else {
        return;
    };
    errors.push(PricingError::new(field, code));
}

/// [`check`] for an amount of money, which may be 0.
fn check_money(
    errors: &mut Vec<PricingError>,
    field: Field,
    value: Decimal,
    max_decimals: u32,
    limit: Decimal,
) {
    if !value.is_zero() {
        check(errors, field, value, max_decimals, limit);
    }
}

/// Checks the typed values: positive (a price or an amount paid may be 0), not too many decimals, within the
/// column limits. Free fuel has neither a coupon nor a typed amount paid other than 0 (`not_allowed`).
/// Returns every problem, at most one per field, in input order; empty means valid.
#[must_use]
pub fn validate_pricing(input: &PricingInput) -> Vec<PricingError> {
    let mut errors = Vec::new();
    let d = input.currency_decimals;
    if d > MAX_CURRENCY_DECIMALS {
        errors.push(PricingError::new(
            Field::CurrencyDecimals,
            ErrorCode::OutOfRange,
        ));
        return errors;
    }
    check(
        &mut errors,
        Field::VolumeL,
        input.volume_l,
        VOLUME_DECIMALS,
        max_volume(),
    );
    match input.price {
        PriceEntry::Total(total) => {
            check_money(&mut errors, Field::PumpTotal, total, d, max_total());
        }
        PriceEntry::Unit(price) => check_money(
            &mut errors,
            Field::PumpPricePerL,
            price,
            PRICE_PER_L_DECIMALS,
            max_price_per_l(),
        ),
    }
    if input.price.is_free() {
        let mut refuse = |field| errors.push(PricingError::new(field, ErrorCode::NotAllowed));
        if input.coupon_per_l.is_some() {
            refuse(Field::CouponPerL);
        }
        if matches!(input.paid, PaidEntry::Typed(paid) if !paid.is_zero()) {
            refuse(Field::PaidTotal);
        }
        return errors;
    }
    if let Some(coupon) = input.coupon_per_l {
        check(
            &mut errors,
            Field::CouponPerL,
            coupon,
            COUPON_DECIMALS,
            max_coupon(),
        );
    }
    if let PaidEntry::Typed(paid) = input.paid {
        check_money(&mut errors, Field::PaidTotal, paid, d, max_total());
    }
    errors
}

/// Validates the input, then derives the missing pump value, the amount paid and the paid
/// price per litre. Errors on derived values: `pump_total` / `pump_price_per_l` that round
/// to zero (`not_positive`) or exceed their column (`too_large`), `coupon_too_large`. Free fuel
/// ([`PriceEntry::is_free`]) gives 0 everywhere.
/// A typed amount paid may be above the pump total (rounding up, a card fee).
pub fn compute_pricing(input: &PricingInput) -> Result<Pricing, Vec<PricingError>> {
    let errors = validate_pricing(input);
    if !errors.is_empty() {
        return Err(errors);
    }
    let volume = input.volume_l;
    let d = input.currency_decimals;

    let (pump_total, pump_price_per_l) = match input.price {
        PriceEntry::Total(total) => (total, price_per_l(total, volume)),
        PriceEntry::Unit(price) => (total_from_price_per_l(volume, price, d), price),
    };
    if input.price.is_free() {
        return Ok(Pricing {
            pump_total,
            pump_price_per_l,
            paid_total: round_half_away(pump_total, d),
            paid_price_per_l: price_per_l(pump_total, volume),
        });
    }
    let mut errors = Vec::new();
    if pump_total <= Decimal::ZERO {
        errors.push(PricingError::new(Field::PumpTotal, ErrorCode::NotPositive));
    } else if pump_total >= max_total() {
        errors.push(PricingError::new(Field::PumpTotal, ErrorCode::TooLarge));
    }
    if pump_price_per_l <= Decimal::ZERO {
        errors.push(PricingError::new(
            Field::PumpPricePerL,
            ErrorCode::NotPositive,
        ));
    } else if pump_price_per_l >= max_price_per_l() {
        errors.push(PricingError::new(Field::PumpPricePerL, ErrorCode::TooLarge));
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    let paid_total = match input.paid {
        PaidEntry::Calculated => {
            let paid = paid_total_with_coupon(pump_total, volume, input.coupon_per_l, d);
            if paid <= Decimal::ZERO {
                return Err(vec![PricingError::new(
                    Field::CouponPerL,
                    ErrorCode::CouponTooLarge,
                )]);
            }
            paid
        }
        PaidEntry::Typed(paid) => paid,
    };

    Ok(Pricing {
        pump_total,
        pump_price_per_l,
        paid_total,
        paid_price_per_l: price_per_l(paid_total, volume),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    fn dec(text: &str) -> Decimal {
        Decimal::from_str(text).unwrap()
    }

    #[test]
    fn rounds_half_away_from_zero_to_a_fixed_scale() {
        assert_eq!(round_half_away(dec("4.625"), 2).to_string(), "4.63");
        assert_eq!(round_half_away(dec("4.615"), 2).to_string(), "4.62");
        assert_eq!(round_half_away(dec("-4.625"), 2).to_string(), "-4.63");
        assert_eq!(round_half_away(dec("4.6249"), 2).to_string(), "4.62");
        assert_eq!(round_half_away(dec("15"), 2).to_string(), "15.00");
        assert_eq!(round_half_away(dec("5224.5"), 0).to_string(), "5225");
    }

    #[test]
    fn step_functions() {
        assert_eq!(price_per_l(dec("78.81"), dec("42.37")).to_string(), "1.860");
        assert_eq!(
            total_from_price_per_l(dec("42.37"), dec("1.859"), 2).to_string(),
            "78.77"
        );
        assert_eq!(
            paid_total_with_coupon(dec("70.00"), dec("40.30"), Some(dec("0.05")), 2).to_string(),
            "67.99"
        );
        assert_eq!(
            paid_total_with_coupon(dec("78.8"), dec("42.37"), None, 2).to_string(),
            "78.80"
        );
    }

    #[test]
    fn trailing_zeros_do_not_count_as_decimals() {
        let input = PricingInput {
            volume_l: dec("42.3700"),
            price: PriceEntry::Total(dec("78.810")),
            coupon_per_l: None,
            paid: PaidEntry::Calculated,
            currency_decimals: 2,
        };
        assert_eq!(validate_pricing(&input), Vec::new());
    }

    #[test]
    fn typed_values_are_returned_unchanged() {
        let input = PricingInput {
            volume_l: dec("42.37"),
            price: PriceEntry::Total(dec("78.810")),
            coupon_per_l: Some(dec("0.05")),
            paid: PaidEntry::Typed(dec("76.7")),
            currency_decimals: 2,
        };
        let pricing = compute_pricing(&input).unwrap();
        assert_eq!(pricing.pump_total.to_string(), "78.810");
        assert_eq!(pricing.paid_total.to_string(), "76.7");
    }

    #[test]
    fn currency_decimals_above_three_are_refused() {
        let input = PricingInput {
            volume_l: dec("1"),
            price: PriceEntry::Total(dec("1")),
            coupon_per_l: None,
            paid: PaidEntry::Calculated,
            currency_decimals: 4,
        };
        assert_eq!(
            validate_pricing(&input),
            vec![PricingError::new(
                Field::CurrencyDecimals,
                ErrorCode::OutOfRange
            )]
        );
    }
}
