//! Gefuel's calculations as pure functions over exact decimals (`rust_decimal`).
//!
//! No I/O, no async, no floats: float arithmetic, float comparison and lossy casts
//! to floats are compile errors in this crate. The PWA has the same functions in
//! TypeScript (`frontend/src/lib/calc/`); both run the test vectors in
//! `testdata/calc/`, see `concept/architecture.md`, section 5.

#![deny(
    clippy::float_arithmetic,
    clippy::float_cmp,
    clippy::cast_precision_loss
)]

pub mod pricing;

pub use pricing::{
    ErrorCode, Field, PaidEntry, PriceEntry, Pricing, PricingError, PricingInput, compute_pricing,
    paid_total_with_coupon, price_per_l, round_half_away, total_from_price_per_l, validate_pricing,
};
