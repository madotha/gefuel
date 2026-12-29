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
//! | `year_summaries`    | (server only)      | The same per calendar year, with the kilometres driven    |
//! | `per_100_km`        | `per100Km`         | `amount / distance x 100`, 2 decimals                    |
//! | `stop_after_gap`    | (server only)      | The stop to mark when deleting one distorts consumption  |
//! | `stops_after_gaps`  | (server only)      | The same for several stops deleted together              |
//! | `flags_after_restore` | (server only)    | Which of those marks a restore takes back                |
//! | `settle_deletions`  | (server only)      | The same with the deletions that came after it           |
//!
//! Every function takes the vehicle's stops (not deleted) in any order and sorts them itself, so
//! the order they come in never changes a result. Sums (litres, km, money) are exact; only
//! the values per 100 km are rounded, once, to 2 decimals (half away from zero).
//!
//! What measures stretches also takes [`FullAtPurchase`]: `None` for a vehicle of which nobody
//! says that it was bought with a full tank.

use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
};

use rust_decimal::Decimal;
use time::{Date, OffsetDateTime};

use crate::pricing::{price_per_l, round_half_away};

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

/// The vehicle was bought with a full tank and this reading: a measuring point before the first
/// stop, like a full stop whose litres nobody asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FullAtPurchase {
    /// `None`: not known.
    pub date: Option<Date>,
    pub odometer_km: Decimal,
}

/// The reading the first stretch starts with. None when a stop contradicts the purchase (it is
/// dated before it, or its reading is lower): then nobody knows what was in the tank.
pub(crate) fn start_reading<Id>(
    purchase: Option<FullAtPurchase>,
    stops: &[ConsumptionStop<Id>],
) -> Option<Decimal> {
    let purchase = purchase?;
    stops
        .iter()
        .all(|stop| {
            purchase.date.is_none_or(|date| stop.local_date >= date)
                && stop.odometer_km.is_none_or(|km| km >= purchase.odometer_km)
        })
        .then_some(purchase.odometer_km)
}

/// From one anchor to the next. Litres and cost are those of the stops after `start_id` up
/// to and including `end_id`; `distance_km` is the difference of the two odometers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment<Id> {
    /// `None`: the purchase with a full tank.
    pub start_id: Option<Id>,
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
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PeriodSummary {
    pub stop_count: usize,
    pub volume_l: Decimal,
    pub cost_vehicle: Decimal,
    /// Stops of the range that nothing was paid for (free fuel, a voucher), and their litres: they
    /// are in the numbers above, and in no price per litre.
    pub unpaid_stop_count: usize,
    pub unpaid_volume_l: Decimal,
    /// Non-void segments ending in the range.
    pub segment_count: usize,
    pub distance_km: Decimal,
    pub segment_volume_l: Decimal,
    pub segment_cost_vehicle: Decimal,
    pub l_per_100km: Option<Decimal>,
    pub cost_per_100km: Option<Decimal>,
}

impl PeriodSummary {
    /// A stop of the range.
    pub(crate) fn add_stop<Id>(&mut self, stop: &ConsumptionStop<Id>) {
        self.stop_count += 1;
        self.volume_l += stop.volume_l;
        self.cost_vehicle += stop.paid_total_vehicle;
        if stop.paid_total_vehicle.is_zero() {
            self.unpaid_stop_count += 1;
            self.unpaid_volume_l += stop.volume_l;
        }
    }

    /// The mean price paid per litre: everything paid by the litres it was paid for, 3 decimals.
    /// `None` when nothing was paid.
    #[must_use]
    pub fn paid_price_per_l(&self) -> Option<Decimal> {
        let volume = self.volume_l - self.unpaid_volume_l;
        (volume > Decimal::ZERO).then(|| price_per_l(self.cost_vehicle, volume))
    }

    /// A segment that ends in the range; a void one adds nothing.
    pub(crate) fn add_segment<Id>(&mut self, segment: &Segment<Id>) {
        if segment.void {
            return;
        }
        self.segment_count += 1;
        self.distance_km += segment.distance_km;
        self.segment_volume_l += segment.volume_l;
        self.segment_cost_vehicle += segment.cost_vehicle;
    }

    /// The values per 100 km, once everything is added.
    #[must_use]
    pub(crate) fn finish(mut self) -> Self {
        self.l_per_100km = per_100_km(self.segment_volume_l, self.distance_km);
        self.cost_per_100km = per_100_km(self.segment_cost_vehicle, self.distance_km);
        self
    }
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

/// [`stop_order`] for anything that has the three values: instant, odometer, `id`.
pub(crate) fn order_of<Id: Ord>(
    a: (OffsetDateTime, Option<Decimal>, &Id),
    b: (OffsetDateTime, Option<Decimal>, &Id),
) -> Ordering {
    a.0.cmp(&b.0)
        .then_with(|| odometer_order(a.1, b.1))
        .then_with(|| a.2.cmp(b.2))
}

/// The order of stops: `occurred_at`, then the odometer (unknown last), then `id`.
#[must_use]
pub fn stop_order<Id: Ord>(a: &ConsumptionStop<Id>, b: &ConsumptionStop<Id>) -> Ordering {
    order_of(
        (a.occurred_at, a.odometer_km, &a.id),
        (b.occurred_at, b.odometer_km, &b.id),
    )
}

/// The stops in [`stop_order`].
#[must_use]
pub fn sort_stops<Id: Ord>(stops: &[ConsumptionStop<Id>]) -> Vec<&ConsumptionStop<Id>> {
    let mut sorted: Vec<&ConsumptionStop<Id>> = stops.iter().collect();
    sorted.sort_by(|a, b| stop_order(a, b));
    sorted
}

/// All segments, oldest first. Stops before the first anchor and after the last one belong
/// to no segment (the open one closes at the next anchor). A purchase with a full tank is an
/// anchor before all stops.
#[must_use]
pub fn segments<Id: Ord + Clone>(
    stops: &[ConsumptionStop<Id>],
    purchase: Option<FullAtPurchase>,
) -> Vec<Segment<Id>> {
    let mut result = Vec::new();
    let mut start: Option<(Option<&ConsumptionStop<Id>>, Decimal)> =
        start_reading(purchase, stops).map(|odometer| (None, odometer));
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
                start_id: first.map(|stop| stop.id.clone()),
                end_id: stop.id.clone(),
                end_local_date: stop.local_date,
                distance_km: distance,
                volume_l: volume,
                cost_vehicle: cost,
                void: broken || distance <= Decimal::ZERO,
            });
        }
        start = Some((Some(stop), odometer));
        volume = Decimal::ZERO;
        cost = Decimal::ZERO;
        broken = false;
    }
    result
}

/// Every stop in [`stop_order`] with what it shows: an anchor the consumption of the segment
/// it ends, every other stop nothing.
#[must_use]
pub fn stop_consumptions<Id: Ord + Clone>(
    stops: &[ConsumptionStop<Id>],
    purchase: Option<FullAtPurchase>,
) -> Vec<StopResult<Id>> {
    let segments = segments(stops, purchase);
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

/// The stops from one anchor to the next (the end included), as they lie around stops that
/// are missing.
struct Stretch<'a, Id> {
    stops: Vec<&'a ConsumptionStop<Id>>,
    /// Those of `stops` with a missing stop right before them.
    after_gap: Vec<&'a ConsumptionStop<Id>>,
    /// The missing stops in it, also those after the last of its stops.
    missing: Vec<&'a ConsumptionStop<Id>>,
    /// It counts unless one of its stops is flagged: it has a start, and its distance is
    /// positive or not known yet.
    runs: bool,
}

/// Every stretch of `stops`, oldest first: the one before the first anchor (it has no start unless the
/// tank was full at purchase), the segments, and the one that is still open. `missing` are not
/// among `stops`.
fn stretches<'a, Id: Ord>(
    stops: &'a [ConsumptionStop<Id>],
    missing: &'a [ConsumptionStop<Id>],
    purchase: Option<FullAtPurchase>,
) -> Vec<Stretch<'a, Id>> {
    let mut all: Vec<(&ConsumptionStop<Id>, bool)> = stops
        .iter()
        .map(|stop| (stop, false))
        .chain(missing.iter().map(|stop| (stop, true)))
        .collect();
    all.sort_by(|(a, _), (b, _)| stop_order(a, b));
    let begin = |has_start| Stretch {
        stops: Vec::new(),
        after_gap: Vec::new(),
        missing: Vec::new(),
        runs: has_start,
    };
    let mut result = Vec::new();
    let mut start = start_reading(purchase, stops);
    let mut stretch = begin(start.is_some());
    let mut gap = false;
    for (stop, is_missing) in all {
        if is_missing {
            gap = true;
            stretch.missing.push(stop);
            continue;
        }
        stretch.stops.push(stop);
        if std::mem::take(&mut gap) {
            stretch.after_gap.push(stop);
        }
        if let Some(odometer) = stop.odometer_km.filter(|_| stop.is_full) {
            stretch.runs = start.is_some_and(|start| odometer > start);
            start = Some(odometer);
            result.push(std::mem::replace(&mut stretch, begin(true)));
        }
    }
    result.push(stretch);
    result
}

/// The stops to flag when all of `deleted` are deleted at once, oldest first: where a segment then
/// runs across the place of deleted stops and would count without their litres, every stop
/// right after such a place. Deleted stops next to each other are one place. Flagged
/// `missed_previous`, the returned stops void exactly those segments.
///
/// Nothing gets distorted where no anchor is left before the place (no segment runs there), no
/// stop after it (nothing to flag yet), or the segment is void without the deleted stops
/// anyway. A segment still open at the end counts: it closes with the next anchor. IDs that are
/// not among the stops are ignored.
#[must_use]
pub fn stops_after_gaps<Id: Ord + Clone>(
    stops: &[ConsumptionStop<Id>],
    deleted: &[Id],
    purchase: Option<FullAtPurchase>,
) -> Vec<Id> {
    let deleted: BTreeSet<&Id> = deleted.iter().collect();
    let (missing, left): (Vec<_>, Vec<_>) = stops
        .iter()
        .cloned()
        .partition(|stop| deleted.contains(&stop.id));
    stretches(&left, &missing, purchase)
        .iter()
        .filter(|stretch| stretch.runs && !stretch.stops.iter().any(|stop| stop.missed_previous))
        .flat_map(|stretch| stretch.after_gap.iter().map(|stop| stop.id.clone()))
        .collect()
}

/// [`stops_after_gaps`] for one stop: the stop to flag, if any.
#[must_use]
pub fn stop_after_gap<Id: Ord + Clone>(
    stops: &[ConsumptionStop<Id>],
    deleted: &Id,
    purchase: Option<FullAtPurchase>,
) -> Option<Id> {
    stops_after_gaps(stops, std::slice::from_ref(deleted), purchase).pop()
}

/// What happens to the flags of a deletion when some of its stops are restored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagChanges<Id> {
    /// Flags to take back.
    pub take_back: Vec<Id>,
    /// Restored stops to flag, because the flag that stood for a stop still missing before them
    /// does not lie in the same segment any more.
    pub set: Vec<Id>,
}

/// The flags after a restore. `stops`: all stops as they are now, `restored` among them; `missing`:
/// the stops of the same deletion that are still deleted; `flagged`: the stops that still
/// have the flag which that deletion set.
///
/// A flag goes as soon as no stop of the deletion is missing in its segment. When a restored full
/// stop splits a segment, it can leave a missing stop on the side without the flag: then the
/// restored stop after the missing one gets one. Nothing is flagged when the deletion set no
/// flag that is still there (the user said that nothing is missing, or changed those stops since).
#[must_use]
pub fn flags_after_restore<Id: Ord + Clone>(
    stops: &[ConsumptionStop<Id>],
    missing: &[ConsumptionStop<Id>],
    flagged: &[Id],
    restored: &[Id],
    purchase: Option<FullAtPurchase>,
) -> FlagChanges<Id> {
    let mut changes = FlagChanges {
        take_back: Vec::new(),
        set: Vec::new(),
    };
    if flagged.is_empty() {
        return changes;
    }
    for stretch in stretches(stops, missing, purchase) {
        if stretch.missing.is_empty() {
            let ours = stretch.stops.iter().filter(|s| flagged.contains(&s.id));
            changes.take_back.extend(ours.map(|s| s.id.clone()));
        } else if stretch.runs && !stretch.stops.iter().any(|s| s.missed_previous) {
            let back = stretch
                .after_gap
                .iter()
                .filter(|s| restored.contains(&s.id));
            changes.set.extend(back.map(|s| s.id.clone()));
        }
    }
    changes
}

/// Those of `later` (stops deleted after the deletion that set the flags `flagged`) that lie in a
/// segment which only these flags void. Nobody was asked about them, because the segment did
/// not count any more: the flags stand for them too, and have to stay until they are back.
/// `stops`: the stops before the restore.
fn covered_by_flags<Id: Ord + Clone>(
    stops: &[ConsumptionStop<Id>],
    later: &[ConsumptionStop<Id>],
    flagged: &[Id],
    purchase: Option<FullAtPurchase>,
) -> Vec<Id> {
    let flagged: BTreeSet<&Id> = flagged.iter().collect();
    stretches(stops, later, purchase)
        .iter()
        .filter(|stretch| {
            let mut marks = stretch
                .stops
                .iter()
                .filter(|s| s.missed_previous)
                .peekable();
            stretch.runs && marks.peek().is_some() && marks.all(|s| flagged.contains(&s.id))
        })
        .flat_map(|stretch| stretch.missing.iter().map(|stop| stop.id.clone()))
        .collect()
}

/// A deletion of which something is left: stops still deleted, or flags it set that nobody changed
/// since. Only the stops and flags that are left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deletion<Id> {
    pub missing: Vec<ConsumptionStop<Id>>,
    pub flagged: Vec<Id>,
}

/// What a restore does to the flags of all deletions since the oldest one it undoes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settled<Id> {
    pub take_back: Vec<Id>,
    pub set: Vec<Id>,
    /// Missing stops that belong to an earlier deletion from now on (its index), because its
    /// flags stand for them as well.
    pub joined: Vec<(Id, usize)>,
}

/// The flags after a restore, with every deletion that can have to do with them: `deletions` from
/// the oldest one with a `restored` stop to the newest, in this order. `stops`: all stops as
/// they are now, `restored` among them.
///
/// [`flags_after_restore`] for each deletion. Before that, the stops of later deletions that
/// nobody was asked about, because a flag of this one voided their segment, join it.
#[must_use]
pub fn settle_deletions<Id: Ord + Clone>(
    stops: &[ConsumptionStop<Id>],
    restored: &[Id],
    deletions: &[Deletion<Id>],
    purchase: Option<FullAtPurchase>,
) -> Settled<Id> {
    let back: BTreeSet<&Id> = restored.iter().collect();
    let before: Vec<_> = stops
        .iter()
        .filter(|stop| !back.contains(&stop.id))
        .cloned()
        .collect();
    let mut now = stops.to_vec();
    let mut missing: Vec<Vec<_>> = deletions.iter().map(|d| d.missing.clone()).collect();
    let mut settled = Settled {
        take_back: Vec::new(),
        set: Vec::new(),
        joined: Vec::new(),
    };
    for (at, deletion) in deletions.iter().enumerate() {
        if deletion.flagged.is_empty() {
            continue;
        }
        let mut may_get_one = restored.to_vec();
        let later: Vec<_> = missing[at + 1..].iter().flatten().cloned().collect();
        if !later.is_empty() {
            let covered: BTreeSet<Id> =
                covered_by_flags(&before, &later, &deletion.flagged, purchase)
                    .into_iter()
                    .collect();
            for stops in &mut missing[at + 1..] {
                stops.retain(|stop| !covered.contains(&stop.id));
            }
            let later: Vec<_> = later
                .into_iter()
                .filter(|stop| covered.contains(&stop.id))
                .collect();
            // Nobody was asked about these, so the stop after one may have no flag yet.
            for stretch in stretches(&now, &later, purchase) {
                may_get_one.extend(stretch.after_gap.iter().map(|stop| stop.id.clone()));
            }
            missing[at].extend(later);
            settled
                .joined
                .extend(covered.into_iter().map(|id| (id, at)));
        }
        let changes = flags_after_restore(
            &now,
            &missing[at],
            &deletion.flagged,
            &may_get_one,
            purchase,
        );
        for stop in &mut now {
            if changes.take_back.contains(&stop.id) {
                stop.missed_previous = false;
            } else if changes.set.contains(&stop.id) {
                stop.missed_previous = true;
            }
        }
        settled.take_back.extend(changes.take_back);
        settled.set.extend(changes.set);
    }
    settled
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
    purchase: Option<FullAtPurchase>,
) -> PeriodSummary {
    summary_in(stops, &segments(stops, purchase), from, to)
}

/// [`period_summary`] with the vehicle's [`segments`] at hand, for whoever needs several ranges.
pub(crate) fn summary_in<Id>(
    stops: &[ConsumptionStop<Id>],
    segments: &[Segment<Id>],
    from: Option<Date>,
    to: Option<Date>,
) -> PeriodSummary {
    let mut summary = PeriodSummary::default();
    for stop in stops.iter().filter(|s| in_range(s.local_date, from, to)) {
        summary.add_stop(stop);
    }
    for segment in segments
        .iter()
        .filter(|s| in_range(s.end_local_date, from, to))
    {
        summary.add_segment(segment);
    }
    summary.finish()
}

/// The way from one known odometer to the next.
#[derive(Debug, Clone)]
pub(crate) struct Way<'a, Id> {
    /// `None`: the purchase with a full tank.
    pub start: Option<&'a ConsumptionStop<Id>>,
    pub end: &'a ConsumptionStop<Id>,
    /// 0 when both are the same.
    pub distance_km: Decimal,
}

/// All ways, oldest first: what was driven, void segments and stops with a missing one before them
/// included. The one rule for kilometres. A stop without a reading ends no way, its kilometres are in the next one.
/// A reading below the one before (no stop is saved like that) ends none either, and the next way starts
/// from it: nobody knows what was driven up to there.
pub(crate) fn ways<Id: Ord>(
    stops: &[ConsumptionStop<Id>],
    purchase: Option<FullAtPurchase>,
) -> Vec<Way<'_, Id>> {
    let mut last = start_reading(purchase, stops).map(|km| (None, km));
    let mut found = Vec::new();
    for end in sort_stops(stops) {
        let Some(km) = end.odometer_km else { continue };
        if let Some((start, from)) = last.replace((Some(end), km))
            && km >= from
        {
            found.push(Way {
                start,
                end,
                distance_km: km - from,
            });
        }
    }
    found
}

/// The totals of one calendar year (local dates).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YearSummary {
    pub year: i32,
    /// Kilometres between known odometers, void segments included: they were driven, only their
    /// litres are not known. A distance over New Year belongs to the year of the later reading,
    /// like a segment to the year of its end. `None` without two readings. A purchase with a full tank
    /// is a reading too.
    pub driven_km: Option<Decimal>,
    /// [`period_summary`] from 1 January to 31 December.
    pub summary: PeriodSummary,
}

/// Every year that has a stop, newest first.
#[must_use]
pub fn year_summaries<Id: Ord + Clone>(
    stops: &[ConsumptionStop<Id>],
    purchase: Option<FullAtPurchase>,
) -> Vec<YearSummary> {
    // One pass over the stops, the ways and the segments, however many years there are.
    let mut years: BTreeMap<i32, (Option<Decimal>, PeriodSummary)> = BTreeMap::new();
    for stop in stops {
        let (_, summary) = years.entry(stop.local_date.year()).or_default();
        summary.add_stop(stop);
    }
    for way in ways(stops, purchase) {
        let (driven_km, _) = years.entry(way.end.local_date.year()).or_default();
        *driven_km = Some(driven_km.unwrap_or_default() + way.distance_km);
    }
    for segment in segments(stops, purchase) {
        let (_, summary) = years.entry(segment.end_local_date.year()).or_default();
        summary.add_segment(&segment);
    }
    years
        .into_iter()
        .rev()
        .map(|(year, (driven_km, summary))| YearSummary {
            year,
            driven_km,
            summary: summary.finish(),
        })
        .collect()
}
