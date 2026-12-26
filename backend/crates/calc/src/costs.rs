//! A vehicle's years with every cost, fuel and the rest (architecture section 5, "Costs").
//!
//! | Rust          | TypeScript    | Does                                                            |
//! |---------------|---------------|-----------------------------------------------------------------|
//! | `CostPeriod`  | (server only) | Counts and sums of any stops and costs: a month, a year, a list |
//! | `cost_per_km` | (server only) | The one rule for it                                             |
//! | `cost_years`  | (server only) | Per calendar year: its period, its months, its cost per km      |
//!
//! A cost counts in the year and month of its local date, whatever period it covers. The numbers about
//! fuel are those of [`year_summaries`], unchanged: costs never touch litres, kilometres or
//! consumption. Sums are exact; only the cost per km is rounded, once.

use std::collections::BTreeMap;

use rust_decimal::Decimal;
use time::Date;

use crate::{
    consumption::{ConsumptionStop, FullAtPurchase, YearSummary, year_summaries},
    pricing::round_half_away,
};

/// Decimals of the cost per km.
pub const PER_KM_DECIMALS: u32 = 2;

/// The cost per km counts from this distance on. *Why: everything paid, the first fill included, over the first days would be many times
/// what the vehicle really costs.*
pub const PER_KM_FROM_KM: Decimal = Decimal::from_parts(1000, 0, 0, false, 0);

/// What the sums need of a cost. `Category` only sorts and names the parts of a year.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatedCost<Category> {
    pub local_date: Date,
    pub category: Category,
    /// In the vehicle's currency; `None`: no amount recorded, it is counted but adds nothing.
    pub amount_vehicle: Option<Decimal>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CategorySum {
    /// Costs without an amount included.
    pub count: usize,
    pub amount: Decimal,
}

/// Counts and sums of some stops and costs, by one rule for a month, a year or a filtered list. Money
/// in the vehicle's currency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostPeriod<Category> {
    pub stop_count: usize,
    pub volume_l: Decimal,
    /// Paid for fuel.
    pub fuel: Decimal,
    /// Costs besides fuel, those without an amount included.
    pub cost_count: usize,
    pub other: Decimal,
    /// Only categories with a cost.
    pub categories: BTreeMap<Category, CategorySum>,
}

impl<Category> Default for CostPeriod<Category> {
    fn default() -> Self {
        Self {
            stop_count: 0,
            volume_l: Decimal::ZERO,
            fuel: Decimal::ZERO,
            cost_count: 0,
            other: Decimal::ZERO,
            categories: BTreeMap::new(),
        }
    }
}

impl<Category: Ord + Copy> CostPeriod<Category> {
    pub fn add_stop<Id>(&mut self, stop: &ConsumptionStop<Id>) {
        self.stop_count += 1;
        self.volume_l += stop.volume_l;
        self.fuel += stop.paid_total_vehicle;
    }

    pub fn add_cost(&mut self, cost: &DatedCost<Category>) {
        let amount = cost.amount_vehicle.unwrap_or_default();
        self.cost_count += 1;
        self.other += amount;
        let category = self.categories.entry(cost.category).or_default();
        category.count += 1;
        category.amount += amount;
    }

    /// Everything paid.
    #[must_use]
    pub fn total(&self) -> Decimal {
        self.fuel + self.other
    }
}

/// Everything paid (fuel included) by the kilometres driven, [`PER_KM_DECIMALS`] decimals; `None` when
/// the kilometres are not known or fewer than [`PER_KM_FROM_KM`].
#[must_use]
pub fn cost_per_km(total: Decimal, driven_km: Option<Decimal>) -> Option<Decimal> {
    driven_km
        .filter(|km| *km >= PER_KM_FROM_KM)
        .map(|km| round_half_away(total / km, PER_KM_DECIMALS))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostYear<Category> {
    pub year: i32,
    pub period: CostPeriod<Category>,
    /// January to December.
    pub months: [CostPeriod<Category>; 12],
    /// The year as [`year_summaries`] gives it; `None` without a stop.
    pub fuel: Option<YearSummary>,
    /// [`cost_per_km`] with the kilometres of the year ([`YearSummary::driven_km`]).
    pub cost_per_km: Option<Decimal>,
}

/// Every year with a stop or a cost, newest first.
#[must_use]
pub fn cost_years<Id: Ord + Clone, Category: Ord + Copy>(
    stops: &[ConsumptionStop<Id>],
    costs: &[DatedCost<Category>],
    purchase: Option<FullAtPurchase>,
) -> Vec<CostYear<Category>> {
    let mut periods: BTreeMap<i32, (CostPeriod<Category>, [CostPeriod<Category>; 12])> =
        BTreeMap::new();
    for stop in stops {
        let (year, months) = periods.entry(stop.local_date.year()).or_default();
        year.add_stop(stop);
        months[month_index(stop.local_date)].add_stop(stop);
    }
    for cost in costs {
        let (year, months) = periods.entry(cost.local_date.year()).or_default();
        year.add_cost(cost);
        months[month_index(cost.local_date)].add_cost(cost);
    }
    let mut fuel: BTreeMap<i32, YearSummary> = year_summaries(stops, purchase)
        .into_iter()
        .map(|found| (found.year, found))
        .collect();
    periods
        .into_iter()
        .rev()
        .map(|(year, (period, months))| {
            let fuel = fuel.remove(&year);
            let driven_km = fuel.as_ref().and_then(|fuel| fuel.driven_km);
            CostYear {
                year,
                cost_per_km: cost_per_km(period.total(), driven_km),
                period,
                months,
                fuel,
            }
        })
        .collect()
}

/// 0 for January.
fn month_index(date: Date) -> usize {
    usize::from(u8::from(date.month()) - 1)
}
