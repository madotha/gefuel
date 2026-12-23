//! Consumption and cost per 100 km of a vehicle's stops (architecture section 5, "Consumption").
//!
//! API, mirrored one to one in `frontend/src/lib/calc/consumption.ts`:
//!
//! | Rust                | TypeScript         | Does                                                     |
//! |---------------------|--------------------|----------------------------------------------------------|
//! | `sort_stops`        | `sortStops`        | `occurred_at`, then odometer (unknown last), then `id`   |
//! | `segments`          | `segments`         | Anchor-to-anchor segments with litres, km, cost, void    |
//! | `stop_consumptions` | `stopConsumptions` | Per stop: the consumption of the segment an anchor ends  |
//! | `period_summary`    | `periodSummary`    | Totals and averages for a range of local dates           |
//! | `per_100_km`        | `per100Km`         | `amount / distance x 100`, 2 decimals                    |
//! | `stop_after_gap`    | (server only)      | The stop to mark when deleting one distorts consumption  |
//!
//! Every function takes the vehicle's stops (not deleted) in any order and sorts them itself, so
//! the order they come in never changes a result. Sums (litres, km, money) are exact; only
//! the values per 100 km are rounded, once, to 2 decimals (half away from zero).

use std::cmp::Ordering;

use rust_decimal::Decimal;
use time::{Date, OffsetDateTime};

use crate::pricing::round_half_away;

/// Decimals of a value per 100 km (L/100 km, cost/100 km) as the API returns it.
pub const PER_100_KM_DECIMALS: u32 = 2;

/// What consumption needs of a fuel stop. `Id` is the stop's ID (a UUID on the server); it
/// only breaks ties in the order and names the stops in the results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsumptionStop<Id> {
    pub id: Id,
    pub occurred_at: OffsetDateTime,
    pub local_date: Date,
    /// `None`: unknown (the stop can never be an anchor).
    pub odometer_km: Option<Decimal>,
    pub is_full: bool,
    /// A fuel-up before this stop was not logged: voids the segment this stop lies in.
    pub missed_previous: bool,
    pub volume_l: Decimal,
    /// The amount paid in the vehicle's currency.
    pub paid_total_vehicle: Decimal,
}

impl<Id> ConsumptionStop<Id> {
    /// A full stop with a known odometer: only anchors start or end a segment.
    #[must_use]
    pub fn is_anchor(&self) -> bool {
        self.is_full && self.odometer_km.is_some()
    }
}

/// From one anchor to the next. Litres and cost are those of the stops after `start_id` up
/// to and including `end_id`; `distance_km` is the difference of the two odometers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment<Id> {
    pub start_id: Id,
    pub end_id: Id,
    /// The end anchor's local date: the segment belongs to the period that holds it.
    pub end_local_date: Date,
    pub distance_km: Decimal,
    pub volume_l: Decimal,
    pub cost_vehicle: Decimal,
    /// A stop in it is flagged `missed_previous`, or the distance is not positive.
    pub void: bool,
}

impl<Id> Segment<Id> {
    /// L/100 km, 2 decimals; `None` if void.
    #[must_use]
    pub fn l_per_100km(&self) -> Option<Decimal> {
        if self.void {
            None
        } else {
            per_100_km(self.volume_l, self.distance_km)
        }
    }

    /// Cost per 100 km in the vehicle's currency, 2 decimals; `None` if void.
    #[must_use]
    pub fn cost_per_100km(&self) -> Option<Decimal> {
        if self.void {
            None
        } else {
            per_100_km(self.cost_vehicle, self.distance_km)
        }
    }
}

/// What a stop shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopConsumption {
    /// Not an anchor, or the first anchor: no segment ends here.
    None,
    /// An anchor ending a void segment.
    Void,
    /// An anchor ending a valid segment: its L/100 km.
    Value(Decimal),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopResult<Id> {
    pub id: Id,
    pub consumption: StopConsumption,
}

/// Totals over a range of local dates. Stop totals count every stop whose `local_date` is
/// in the range (void or not, before the first anchor or not); consumption and cost per
/// 100 km use only the non-void segments whose end anchor's `local_date` is in the range:
/// sums first, then one division (never a mean of per-segment values).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeriodSummary {
    pub stop_count: usize,
    pub volume_l: Decimal,
    pub cost_vehicle: Decimal,
    /// Non-void segments ending in the range.
    pub segment_count: usize,
    pub distance_km: Decimal,
    pub segment_volume_l: Decimal,
    pub segment_cost_vehicle: Decimal,
    pub l_per_100km: Option<Decimal>,
    pub cost_per_100km: Option<Decimal>,
}

/// `amount / distance_km x 100`, rounded to 2 decimals; `None` unless the distance is positive.
#[must_use]
pub fn per_100_km(amount: Decimal, distance_km: Decimal) -> Option<Decimal> {
    if distance_km <= Decimal::ZERO {
        return None;
    }
    Some(round_half_away(
        amount * Decimal::ONE_HUNDRED / distance_km,
        PER_100_KM_DECIMALS,
    ))
}

fn odometer_order(a: Option<Decimal>, b: Option<Decimal>) -> Ordering {
    match (a, b) {
        (Some(x), Some(y)) => x.cmp(&y),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// The order of stops: `occurred_at`, then the odometer (unknown last), then `id`.
#[must_use]
pub fn stop_order<Id: Ord>(a: &ConsumptionStop<Id>, b: &ConsumptionStop<Id>) -> Ordering {
    a.occurred_at
        .cmp(&b.occurred_at)
        .then_with(|| odometer_order(a.odometer_km, b.odometer_km))
        .then_with(|| a.id.cmp(&b.id))
}

/// The stops in [`stop_order`].
#[must_use]
pub fn sort_stops<Id: Ord>(stops: &[ConsumptionStop<Id>]) -> Vec<&ConsumptionStop<Id>> {
    let mut sorted: Vec<&ConsumptionStop<Id>> = stops.iter().collect();
    sorted.sort_by(|a, b| stop_order(a, b));
    sorted
}

/// All segments, oldest first. Stops before the first anchor and after the last one belong
/// to no segment (the open one closes at the next anchor).
#[must_use]
pub fn segments<Id: Ord + Clone>(stops: &[ConsumptionStop<Id>]) -> Vec<Segment<Id>> {
    let mut result = Vec::new();
    let mut start: Option<(&ConsumptionStop<Id>, Decimal)> = None;
    let mut volume = Decimal::ZERO;
    let mut cost = Decimal::ZERO;
    let mut broken = false;
    for stop in sort_stops(stops) {
        if start.is_some() {
            volume += stop.volume_l;
            cost += stop.paid_total_vehicle;
            broken |= stop.missed_previous;
        }
        let Some(odometer) = stop.odometer_km.filter(|_| stop.is_full) else {
            continue;
        };
        if let Some((first, first_odometer)) = start {
            let distance = odometer - first_odometer;
            result.push(Segment {
                start_id: first.id.clone(),
                end_id: stop.id.clone(),
                end_local_date: stop.local_date,
                distance_km: distance,
                volume_l: volume,
                cost_vehicle: cost,
                void: broken || distance <= Decimal::ZERO,
            });
        }
        start = Some((stop, odometer));
        volume = Decimal::ZERO;
        cost = Decimal::ZERO;
        broken = false;
    }
    result
}

/// Every stop in [`stop_order`] with what it shows: an anchor the consumption of the segment
/// it ends, every other stop nothing.
#[must_use]
pub fn stop_consumptions<Id: Ord + Clone>(stops: &[ConsumptionStop<Id>]) -> Vec<StopResult<Id>> {
    let segments = segments(stops);
    let mut ends = segments.iter().peekable();
    sort_stops(stops)
        .into_iter()
        .map(|stop| {
            let consumption = match ends.next_if(|s| s.end_id == stop.id) {
                Some(segment) => segment
                    .l_per_100km()
                    .map_or(StopConsumption::Void, StopConsumption::Value),
                None => StopConsumption::None,
            };
            StopResult {
                id: stop.id.clone(),
                consumption,
            }
        })
        .collect()
}

/// The stop right after `deleted`, if deleting that stop would distort the consumption:
/// the segment that then runs across its place would count, but without its litres.
/// Flagged `missed_previous`, the returned stop voids exactly that segment.
///
/// `None`: nothing gets distorted. No anchor before it (no segment runs there), no stop
/// after it (nothing to flag yet), or the segment is void without it anyway. A segment
/// still open at the end counts: it closes with the next anchor. Also `None` when
/// `deleted` is not among the stops.
#[must_use]
pub fn stop_after_gap<Id: Ord + Clone>(stops: &[ConsumptionStop<Id>], deleted: &Id) -> Option<Id> {
    let sorted = sort_stops(stops);
    let place = sorted.iter().position(|stop| stop.id == *deleted)?;
    let (before, after) = (&sorted[..place], &sorted[place + 1..]);
    let next = after.first()?;
    let start = before.iter().rposition(|stop| stop.is_anchor())?;
    let end = after.iter().position(|stop| stop.is_anchor());
    // The segment without the deleted stop: after `start`, up to and including `end`.
    let rest = &after[..end.map_or(after.len(), |end| end + 1)];
    if before[start + 1..]
        .iter()
        .chain(rest)
        .any(|stop| stop.missed_previous)
    {
        return None;
    }
    // Both are anchors, so both odometers are known.
    if end.is_some_and(|end| after[end].odometer_km <= before[start].odometer_km) {
        return None;
    }
    Some(next.id.clone())
}

fn in_range(date: Date, from: Option<Date>, to: Option<Date>) -> bool {
    from.is_none_or(|f| date >= f) && to.is_none_or(|t| date <= t)
}

/// Totals and averages for the local dates `from..=to` (`None`: open end).
#[must_use]
pub fn period_summary<Id: Ord + Clone>(
    stops: &[ConsumptionStop<Id>],
    from: Option<Date>,
    to: Option<Date>,
) -> PeriodSummary {
    let mut summary = PeriodSummary {
        stop_count: 0,
        volume_l: Decimal::ZERO,
        cost_vehicle: Decimal::ZERO,
        segment_count: 0,
        distance_km: Decimal::ZERO,
        segment_volume_l: Decimal::ZERO,
        segment_cost_vehicle: Decimal::ZERO,
        l_per_100km: None,
        cost_per_100km: None,
    };
    for stop in stops.iter().filter(|s| in_range(s.local_date, from, to)) {
        summary.stop_count += 1;
        summary.volume_l += stop.volume_l;
        summary.cost_vehicle += stop.paid_total_vehicle;
    }
    for segment in segments(stops)
        .iter()
        .filter(|s| !s.void && in_range(s.end_local_date, from, to))
    {
        summary.segment_count += 1;
        summary.distance_km += segment.distance_km;
        summary.segment_volume_l += segment.volume_l;
        summary.segment_cost_vehicle += segment.cost_vehicle;
    }
    summary.l_per_100km = per_100_km(summary.segment_volume_l, summary.distance_km);
    summary.cost_per_100km = per_100_km(summary.segment_cost_vehicle, summary.distance_km);
    summary
}
