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

pub mod consumption;
pub mod costs;
pub mod distance;
pub mod fx;
pub mod odometer;
pub mod plans;
pub mod pricing;
pub mod savings;
pub mod stats;
pub mod tiles;

pub use consumption::{
    ConsumptionStop, Deletion, FlagChanges, FullAtPurchase, PER_100_KM_DECIMALS, PeriodSummary,
    Segment, Settled, StopConsumption, StopResult, YearSummary, flags_after_restore, per_100_km,
    period_summary, segments, settle_deletions, sort_stops, stop_after_gap, stop_consumptions,
    stop_order, stops_after_gaps, year_summaries,
};
pub use costs::{
    CategorySum, CostPeriod, CostYear, DatedCost, PER_KM_DECIMALS, PER_KM_FROM_KM, cost_per_km,
    cost_years,
};
pub use distance::{DistanceStats, Driven, DrivenBucket, WayEntry, distance_stats};
pub use fx::{
    EurRate, FX_RATE_DECIMALS, Fx, FxSource, MAX_RATE_AGE_DAYS, convert_to_vehicle, cross_rate,
    ecb_rate, resolve_fx, validate_fx_rate,
};

pub use odometer::{OdometerOutOfOrder, OdometerStop, check_odometer_order, odometer_conflicts};
pub use pricing::{
    ErrorCode, Field, PaidEntry, PriceEntry, Pricing, PricingError, PricingInput, Savings,
    compute_pricing, paid_total_with_coupon, price_per_l, pump_total_before_coupon,
    round_half_away, savings, total_from_price_per_l, validate_pricing,
};
pub use savings::{SavingBucket, SavingStats, SavingStop, SavingSum, saving_stats, savings_in};
pub use stats::{
    Bucket, BucketKey, BucketState, BucketSummary, Clock, Comparison, ConsumptionStats,
    FuelCostStats, Grain, HalfYear, Measured, Median, NotMeasured, Period, PeriodRange,
    PriceLeftOut, PricePoint, PriceStats, PriceStop, Span, StopEntry, StopStats, StretchPoint,
    Totals, VoidStretch, compare, consumption_stats, fuel_cost_stats, months_until, price_stats,
    stop_dates, stop_stats, totals, year_before,
};
pub use tiles::{
    CostTile, DistanceTile, FuelMonthTile, MeanTile, PerTankTile, PriceTile, RecentTile,
    SavingsTile, SinceTile, TileMissing, TilePeriod, YearCompareTile, cost_tile, distance_tile,
    fuel_month_tile, mean_tile, per_tank_tile, price_tile, recent_tile, savings_tile, since_tile,
    year_compare_tile,
};
