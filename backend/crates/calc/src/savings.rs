//! What discounts brought (architecture section 5, "Statistics").
//!
//! | Rust              | TypeScript    | Does                                                          |
//! |-------------------|---------------|---------------------------------------------------------------|
//! | `savings_in`      | (server only) | The savings of a stop in the vehicle's currency               |
//! | `saving_stats`    | (server only) | Paid less than at the pump, by discount and by the rest       |
//!
//! The savings of a stop are those its page shows ([`savings`](crate::savings)); here they are only
//! exchanged and added up. For every stop, and so for every sum: price at the pump = paid + discount + rest,
//! exactly.

use rust_decimal::Decimal;
use time::{Date, OffsetDateTime};

use crate::{
    consumption::order_of,
    fx::convert_to_vehicle,
    pricing::{Savings, round_half_away},
    stats::{Bucket, BucketState, Clock, Grain, Period, PeriodRange, dates},
};

/// Decimals of the share, in percent.
pub const SHARE_DECIMALS: u32 = 1;

/// The savings of a stop in the vehicle's currency. `found`: in the stop's, of `paid_total`; `paid_vehicle`:
/// that amount as it is stored in the vehicle's.
///
/// The totals are exchanged, not the savings: so they add up to the price at the pump as it is in the
/// vehicle's currency, and what was no saving abroad is none at home.
#[must_use]
pub fn savings_in(
    found: Savings,
    paid_total: Decimal,
    paid_vehicle: Decimal,
    fx_rate: Decimal,
    vehicle_decimals: u32,
) -> Savings {
    let exchanged = |amount| convert_to_vehicle(amount, fx_rate, vehicle_decimals);
    let calculated = if found.rest.is_zero() {
        paid_vehicle
    } else {
        exchanged(paid_total + found.rest)
    };
    let at_pump = if found.discount.is_zero() {
        calculated
    } else {
        exchanged(paid_total + found.rest + found.discount)
    };
    Savings {
        discount: at_pump - calculated,
        rest: calculated - paid_vehicle,
    }
}

/// What the savings need of a fuel stop. Amounts are in the vehicle's currency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavingStop<Id> {
    pub id: Id,
    pub occurred_at: OffsetDateTime,
    pub local_date: Date,
    /// Only for the order of stops at the same instant.
    pub odometer_km: Option<Decimal>,
    pub paid_vehicle: Decimal,
    /// A discount per litre was entered, also when it was too small to take anything off.
    pub has_discount: bool,
    /// As [`savings_in`] gives them.
    pub savings: Savings,
}

impl<Id> SavingStop<Id> {
    fn has_savings(&self) -> bool {
        self.has_discount || !self.savings.discount.is_zero() || !self.savings.rest.is_zero()
    }
}

/// The savings of some dates.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SavingSum {
    /// Every stop, also those without any savings.
    pub stop_count: usize,
    pub paid: Decimal,
    pub discount: Decimal,
    pub discount_stop_count: usize,
    /// What else was paid less than at the pump; negative when more was paid.
    pub rest: Decimal,
    pub rest_stop_count: usize,
    /// Of `rest`: stops that nothing was paid for though the fuel had a price (a voucher).
    pub voucher: Decimal,
}

impl SavingSum {
    fn add<Id>(&mut self, stop: &SavingStop<Id>) {
        self.stop_count += 1;
        self.paid += stop.paid_vehicle;
        self.discount += stop.savings.discount;
        self.discount_stop_count += usize::from(stop.has_discount);
        self.rest += stop.savings.rest;
        self.rest_stop_count += usize::from(!stop.savings.rest.is_zero());
        if stop.paid_vehicle.is_zero() {
            self.voucher += stop.savings.rest;
        }
    }

    /// Negative when roundings took more than discounts brought.
    #[must_use]
    pub fn saved(&self) -> Decimal {
        self.discount + self.rest
    }

    /// What the fuel cost at the pump.
    #[must_use]
    pub fn at_pump(&self) -> Decimal {
        self.paid + self.saved()
    }

    /// The savings in percent of the price at the pump, 1 decimal. `None`: the fuel cost nothing there.
    #[must_use]
    pub fn share(&self) -> Option<Decimal> {
        let at_pump = self.at_pump();
        (at_pump > Decimal::ZERO).then(|| {
            round_half_away(
                self.saved() * Decimal::ONE_HUNDRED / at_pump,
                SHARE_DECIMALS,
            )
        })
    }
}

/// A month or a year of a period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavingBucket {
    pub bucket: Bucket,
    pub sum: SavingSum,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavingStats<Id> {
    pub range: PeriodRange,
    pub sum: SavingSum,
    /// The span to compare with; `None` also when the log does not go back to its first day, because its
    /// sum would miss something.
    pub compared: Option<SavingSum>,
    pub buckets: Vec<SavingBucket>,
    /// The stops, oldest first, for a period shown by entries.
    pub entries: Vec<SavingStop<Id>>,
    /// A stop of the vehicle, in whichever period, had a discount or was paid with another amount than
    /// calculated. Otherwise the statistic says nothing about this vehicle.
    pub any: bool,
}

/// What was paid less than at the pump in a period.
#[must_use]
pub fn saving_stats<Id: Ord + Clone>(
    stops: &[SavingStop<Id>],
    period: Period,
    clock: impl Into<Clock>,
) -> SavingStats<Id> {
    let range = period.range(clock, dates(stops.iter().map(|stop| stop.local_date)));
    let mut sum = SavingSum::default();
    let mut compared = SavingSum::default();
    let mut buckets: Vec<SavingBucket> = range
        .buckets()
        .into_iter()
        .map(|bucket| SavingBucket {
            bucket,
            sum: SavingSum::default(),
        })
        .collect();
    let mut entries: Vec<&SavingStop<Id>> = Vec::new();
    for stop in stops {
        let date = stop.local_date;
        if range.compare.is_some_and(|span| span.contains(date)) {
            compared.add(stop);
        }
        if !range.span.is_some_and(|span| span.contains(date)) {
            continue;
        }
        sum.add(stop);
        if let Some(found) = range.bucket_of(date).and_then(|at| buckets.get_mut(at)) {
            found.sum.add(stop);
            if found.bucket.state == BucketState::Ahead {
                found.bucket.state = BucketState::Running;
            }
        }
        if range.grain == Grain::Entries {
            entries.push(stop);
        }
    }
    entries.sort_by(|a, b| {
        order_of(
            (a.occurred_at, a.odometer_km, &a.id),
            (b.occurred_at, b.odometer_km, &b.id),
        )
    });
    SavingStats {
        sum,
        compared: range
            .compare
            .filter(|before| range.covers(*before))
            .map(|_| compared),
        buckets,
        entries: entries.into_iter().cloned().collect(),
        any: stops.iter().any(SavingStop::has_savings),
        range,
    }
}
