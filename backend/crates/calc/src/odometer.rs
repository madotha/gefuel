//! Odometer order of a vehicle's stops (architecture section 5, "Odometer order").
//!
//! API, mirrored one to one in `frontend/src/lib/calc/odometer.ts`:
//!
//! | Rust                    | TypeScript            | Does                                            |
//! |-------------------------|-----------------------|-------------------------------------------------|
//! | `check_odometer_order`  | `checkOdometerOrder`  | A stop's odometer lies between its neighbours'  |
//! | `odometer_conflicts`    | `odometerConflicts`   | The same for every stop of a list, in one pass  |
//!
//! The neighbours are the nearest earlier and the nearest later stop (by `occurred_at`) with
//! a known odometer. Equal readings are allowed (two fills without driving in between). Stops
//! at the same instant never conflict: they are ordered by their odometer.

use rust_decimal::Decimal;
use time::OffsetDateTime;

/// What the order check needs of a fuel stop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OdometerStop<Id> {
    pub id: Id,
    pub occurred_at: OffsetDateTime,
    /// `None`: unknown (never compared).
    pub odometer_km: Option<Decimal>,
}

/// The odometer does not fit between these neighbours (both are given, whichever of them is
/// contradicted; `None`: there is no such stop).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OdometerOutOfOrder<Id> {
    pub previous: Option<OdometerStop<Id>>,
    pub next: Option<OdometerStop<Id>>,
}

/// Checks `stop` against the vehicle's other stops (not deleted, in any order). An entry with the
/// ID of `stop` itself is skipped, so an edit can pass all stops of the vehicle.
pub fn check_odometer_order<Id: Ord + Clone>(
    stops: &[OdometerStop<Id>],
    stop: &OdometerStop<Id>,
) -> Result<(), OdometerOutOfOrder<Id>> {
    let Some(odometer) = stop.odometer_km else {
        return Ok(());
    };
    let known = || {
        stops
            .iter()
            .filter(|other| other.id != stop.id && other.odometer_km.is_some())
    };
    let key = |other: &&OdometerStop<Id>| (other.occurred_at, other.odometer_km, other.id.clone());
    let previous = known()
        .filter(|other| other.occurred_at < stop.occurred_at)
        .max_by_key(key);
    let next = known()
        .filter(|other| other.occurred_at > stop.occurred_at)
        .min_by_key(key);
    let too_low = previous.is_some_and(|other| other.odometer_km > Some(odometer));
    let too_high = next.is_some_and(|other| other.odometer_km < Some(odometer));
    if too_low || too_high {
        return Err(OdometerOutOfOrder {
            previous: previous.cloned(),
            next: next.cloned(),
        });
    }
    Ok(())
}

/// Every stop whose odometer does not fit, by time, with what [`check_odometer_order`] says of it
/// against all the others. For many stops at once (an import): sorted once, then one pass. `stops`
/// in any order, each ID once.
#[must_use]
pub fn odometer_conflicts<Id: Ord + Clone>(
    stops: &[OdometerStop<Id>],
) -> Vec<(Id, OdometerOutOfOrder<Id>)> {
    let mut known: Vec<&OdometerStop<Id>> = stops
        .iter()
        .filter(|stop| stop.odometer_km.is_some())
        .collect();
    known.sort_by(|a, b| {
        (a.occurred_at, a.odometer_km, &a.id).cmp(&(b.occurred_at, b.odometer_km, &b.id))
    });
    let mut conflicts = Vec::new();
    let mut previous: Option<&OdometerStop<Id>> = None;
    let mut rest = known.as_slice();
    while let Some(first) = rest.first() {
        // Within one instant the readings rise: the highest one before, the lowest one after.
        let same = rest.partition_point(|stop| stop.occurred_at == first.occurred_at);
        let (group, later) = rest.split_at(same);
        let next = later.first().copied();
        for stop in group {
            let too_low = previous.is_some_and(|other| other.odometer_km > stop.odometer_km);
            let too_high = next.is_some_and(|other| other.odometer_km < stop.odometer_km);
            if too_low || too_high {
                conflicts.push((
                    stop.id.clone(),
                    OdometerOutOfOrder {
                        previous: previous.cloned(),
                        next: next.cloned(),
                    },
                ));
            }
        }
        previous = group.last().copied();
        rest = later;
    }
    conflicts
}
