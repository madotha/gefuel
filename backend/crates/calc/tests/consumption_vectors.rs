//! Runs the shared consumption vectors in `testdata/calc/consumption.json`, and the property
//! test that the order stops come in never changes a result. The TypeScript implementation
//! does the same (`frontend/src/lib/calc/consumption.test.ts`).

use std::path::PathBuf;
use std::str::FromStr;

use gefuel_calc::{
    ConsumptionStop, DatedCost, FullAtPurchase, StopConsumption, cost_years, period_summary,
    segments, stop_consumptions, year_summaries,
};
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{Value, json};
use time::format_description::well_known::{Iso8601, Rfc3339};
use time::{Date, Duration, OffsetDateTime};

#[derive(Deserialize)]
struct Vectors {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    name: String,
    purchase: Option<PurchaseInput>,
    stops: Vec<StopInput>,
    expected: Value,
    #[serde(default)]
    periods: Vec<Period>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PurchaseInput {
    date: Option<String>,
    odometer_km: String,
}

impl Case {
    fn purchase(&self) -> Option<FullAtPurchase> {
        self.purchase.as_ref().map(|purchase| FullAtPurchase {
            date: purchase.date.as_deref().map(date),
            odometer_km: dec(&purchase.odometer_km),
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StopInput {
    id: String,
    occurred_at: String,
    local_date: String,
    odometer_km: Option<String>,
    is_full: bool,
    #[serde(default)]
    missed_previous: bool,
    volume_l: String,
    /// In the stop's currency: deliberately not passed on.
    #[allow(dead_code)]
    paid_total: Option<String>,
    paid_total_vehicle: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Period {
    from: Option<String>,
    to: Option<String>,
    expected: Value,
}

type Stop = ConsumptionStop<String>;

fn dec(text: &str) -> Decimal {
    Decimal::from_str(text).unwrap_or_else(|_| panic!("bad decimal in vectors: {text}"))
}

fn date(text: &str) -> Date {
    Date::parse(text, &Iso8601::DATE).unwrap_or_else(|_| panic!("bad date in vectors: {text}"))
}

fn to_stop(input: &StopInput) -> Stop {
    ConsumptionStop {
        id: input.id.clone(),
        occurred_at: OffsetDateTime::parse(&input.occurred_at, &Rfc3339)
            .unwrap_or_else(|_| panic!("bad instant in vectors: {}", input.occurred_at)),
        local_date: date(&input.local_date),
        odometer_km: input.odometer_km.as_deref().map(dec),
        is_full: input.is_full,
        missed_previous: input.missed_previous,
        volume_l: dec(&input.volume_l),
        paid_total_vehicle: dec(&input.paid_total_vehicle),
    }
}

fn opt(value: Option<Decimal>) -> Value {
    value.map_or(Value::Null, |v| Value::String(v.to_string()))
}

/// Segments and per-stop values in the shape of `expected`.
fn run(stops: &[Stop], purchase: Option<FullAtPurchase>) -> Value {
    let segments: Vec<Value> = segments(stops, purchase)
        .iter()
        .map(|s| {
            json!({
                "start": s.start_id,
                "end": s.end_id,
                "end_local_date": s.end_local_date.to_string(),
                "distance_km": s.distance_km.to_string(),
                "volume_l": s.volume_l.to_string(),
                "cost_vehicle": s.cost_vehicle.to_string(),
                "void": s.void,
                "l_per_100km": opt(s.l_per_100km()),
                "cost_per_100km": opt(s.cost_per_100km()),
            })
        })
        .collect();
    let per_stop: Vec<Value> = stop_consumptions(stops, purchase)
        .iter()
        .map(|r| {
            let consumption = match r.consumption {
                StopConsumption::None => Value::Null,
                StopConsumption::Void => json!("void"),
                StopConsumption::Value(v) => json!(v.to_string()),
            };
            json!({ "id": r.id, "consumption": consumption })
        })
        .collect();
    json!({ "segments": segments, "stops": per_stop })
}

fn summary(
    stops: &[Stop],
    from: Option<Date>,
    to: Option<Date>,
    purchase: Option<FullAtPurchase>,
) -> Value {
    let s = period_summary(stops, from, to, purchase);
    json!({
        "stop_count": s.stop_count,
        "volume_l": s.volume_l.to_string(),
        "cost_vehicle": s.cost_vehicle.to_string(),
        "segment_count": s.segment_count,
        "distance_km": s.distance_km.to_string(),
        "segment_volume_l": s.segment_volume_l.to_string(),
        "segment_cost_vehicle": s.segment_cost_vehicle.to_string(),
        "l_per_100km": opt(s.l_per_100km),
        "cost_per_100km": opt(s.cost_per_100km),
    })
}

/// Everything the functions return, for comparing orders.
fn everything(stops: &[Stop], purchase: Option<FullAtPurchase>) -> Value {
    let mut all = run(stops, purchase);
    all["summary"] = summary(stops, None, None, purchase);
    if let Some(first) = stops.iter().map(|s| s.local_date).min() {
        let middle = first + Duration::days(5);
        all["early"] = summary(stops, None, Some(middle), purchase);
        all["late"] = summary(stops, Some(middle + Duration::days(1)), None, purchase);
    }
    all
}

fn load() -> Vec<Case> {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../testdata/calc/consumption.json");
    let text = std::fs::read_to_string(&path).expect("read testdata/calc/consumption.json");
    let vectors: Vectors = serde_json::from_str(&text).expect("parse consumption.json");
    vectors.cases
}

#[test]
fn consumption_vectors() {
    let cases = load();
    for id in [
        "C1", "C2", "C3a", "C3b", "C4", "C5", "C6", "C7a", "C7b", "C7c", "C8", "C9a", "C9b", "C9c",
        "C10", "C11", "C12", "C13", "C14", "C15a", "C16", "C17", "B1", "B2", "B3", "B4", "B5",
        "B6",
    ] {
        assert!(
            cases.iter().any(|c| c.id == id),
            "table C case {id} is missing"
        );
    }
    let mut failures = Vec::new();
    for case in &cases {
        let stops: Vec<Stop> = case.stops.iter().map(to_stop).collect();
        let got = run(&stops, case.purchase());
        if got != case.expected {
            failures.push(format!("{} ({}): got {got}", case.id, case.name));
        }
        for period in &case.periods {
            let got = summary(
                &stops,
                period.from.as_deref().map(date),
                period.to.as_deref().map(date),
                case.purchase(),
            );
            if got != period.expected {
                failures.push(format!(
                    "{} ({}) period {:?}..{:?}: got {got}",
                    case.id, case.name, period.from, period.to
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "failing vectors:\n{}",
        failures.join("\n")
    );
}

/// `SplitMix64`: a small deterministic generator, so a failure is reproducible.
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next_u64() % n
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = usize::try_from(self.below(i as u64 + 1)).unwrap();
            items.swap(i, j);
        }
    }
}

/// Every permutation (Heap's algorithm), for short lists.
fn permutations<T: Clone>(items: &[T]) -> Vec<Vec<T>> {
    fn heap<T: Clone>(k: usize, items: &mut [T], out: &mut Vec<Vec<T>>) {
        if k <= 1 {
            out.push(items.to_vec());
            return;
        }
        for i in 0..k {
            heap(k - 1, items, out);
            let j = if k.is_multiple_of(2) { i } else { 0 };
            items.swap(j, k - 1);
        }
    }
    let mut out = Vec::new();
    heap(items.len(), &mut items.to_vec(), &mut out);
    out
}

fn assert_order_free(stops: &[Stop], purchase: Option<FullAtPurchase>, label: &str, rng: &mut Rng) {
    let want = everything(stops, purchase);
    let orders = if stops.len() <= 6 {
        permutations(stops)
    } else {
        (0..200)
            .map(|_| {
                let mut order = stops.to_vec();
                rng.shuffle(&mut order);
                order
            })
            .collect()
    };
    for order in orders {
        let got = everything(&order, purchase);
        let ids: Vec<&str> = order.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(got, want, "{label}: order {ids:?} changed the result");
    }
}

#[test]
fn insertion_order_never_changes_the_vectors() {
    let mut rng = Rng(1);
    for case in load() {
        let stops: Vec<Stop> = case.stops.iter().map(to_stop).collect();
        assert_order_free(&stops, case.purchase(), &case.id, &mut rng);
    }
}

#[test]
fn insertion_order_never_changes_random_stops() {
    let mut rng = Rng(2026);
    let start = OffsetDateTime::parse("2026-01-05T08:00:00+01:00", &Rfc3339).unwrap();
    for round in 0..300 {
        let count = rng.below(10);
        let stops: Vec<Stop> = (0..count)
            .map(|i| {
                // Few distinct times and odometers, so ties are common.
                let day = i64::try_from(rng.below(6)).unwrap();
                let odometer = match rng.below(5) {
                    0 => None,
                    n => Some(Decimal::new(100_000 + i64::try_from(n * 3_000).unwrap(), 1)),
                };
                let at = start + Duration::days(day);
                ConsumptionStop {
                    id: format!("r{}", rng.below(1_000_000) * 100 + i),
                    occurred_at: at,
                    local_date: at.date(),
                    odometer_km: odometer,
                    is_full: rng.below(4) != 0,
                    missed_previous: rng.below(6) == 0,
                    volume_l: Decimal::new(i64::try_from(5_000 + rng.below(50_000)).unwrap(), 3),
                    paid_total_vehicle: Decimal::new(
                        i64::try_from(1_000 + rng.below(100_000)).unwrap(),
                        3,
                    ),
                }
            })
            .collect();
        assert_order_free(&stops, None, &format!("random round {round}"), &mut rng);
    }
}

/// Costs stand beside the numbers about fuel and never change them: with none, a year's total is what
/// was paid for fuel; with some, only the total grows.
#[test]
fn costs_leave_the_numbers_of_every_vector_alone() {
    for case in load() {
        let stops: Vec<Stop> = case.stops.iter().map(to_stop).collect();
        let fuel = year_summaries(&stops, case.purchase());
        let costs: Vec<DatedCost<u8>> = stops
            .iter()
            .map(|stop| DatedCost {
                local_date: stop.local_date,
                category: 0,
                amount_vehicle: Some(Decimal::TEN),
            })
            .collect();
        for (costs, each) in [(&[][..], Decimal::ZERO), (&costs[..], Decimal::TEN)] {
            let years = cost_years(&stops, costs, case.purchase());
            let beside: Vec<_> = years.iter().filter_map(|y| y.fuel.clone()).collect();
            assert_eq!(beside, fuel, "{}", case.id);
            for (year, fuel) in years.iter().zip(&fuel) {
                let paid = fuel.summary.cost_vehicle;
                let other = Decimal::from(fuel.summary.stop_count) * each;
                assert_eq!(year.period.fuel, paid, "{}", case.id);
                assert_eq!(year.period.total(), paid + other, "{}", case.id);
            }
        }
    }
}
