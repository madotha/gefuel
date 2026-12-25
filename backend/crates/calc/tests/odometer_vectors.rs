//! Runs the shared odometer order vectors in `testdata/calc/odometer.json`; the TypeScript
//! implementation runs the same file (`frontend/src/lib/calc/odometer.test.ts`).

use std::path::PathBuf;
use std::str::FromStr;

use gefuel_calc::{OdometerOutOfOrder, OdometerStop, check_odometer_order, odometer_conflicts};
use rust_decimal::Decimal;
use serde::Deserialize;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

#[derive(Deserialize)]
struct Vectors {
    cases: Vec<Case>,
    lists: Vec<List>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct List {
    id: String,
    name: String,
    stops: Vec<Stop>,
    conflicts: Vec<Listed>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Listed {
    id: String,
    previous: Option<String>,
    next: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    name: String,
    stops: Vec<Stop>,
    stop: Stop,
    #[serde(default)]
    ok: bool,
    conflict: Option<Conflict>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stop {
    id: String,
    occurred_at: String,
    odometer_km: Option<String>,
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Conflict {
    previous: Option<String>,
    next: Option<String>,
}

fn stop(input: &Stop) -> OdometerStop<String> {
    OdometerStop {
        id: input.id.clone(),
        occurred_at: OffsetDateTime::parse(&input.occurred_at, &Rfc3339).unwrap(),
        odometer_km: input
            .odometer_km
            .as_deref()
            .map(|km| Decimal::from_str(km).unwrap()),
    }
}

impl From<OdometerOutOfOrder<String>> for Conflict {
    fn from(found: OdometerOutOfOrder<String>) -> Self {
        Self {
            previous: found.previous.map(|s| s.id),
            next: found.next.map(|s| s.id),
        }
    }
}

fn load() -> Vectors {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../testdata/calc/odometer.json");
    let text = std::fs::read_to_string(&path).expect("read testdata/calc/odometer.json");
    serde_json::from_str(&text).expect("parse odometer.json")
}

fn listed(stops: &[OdometerStop<String>]) -> Vec<(String, Conflict)> {
    odometer_conflicts(stops)
        .into_iter()
        .map(|(id, found)| (id, found.into()))
        .collect()
}

#[test]
fn odometer_vectors() {
    let vectors = load();
    assert!(vectors.cases.len() >= 14, "table O is complete");
    for case in &vectors.cases {
        assert_ne!(case.ok, case.conflict.is_some(), "{}: one outcome", case.id);
        let mut stops: Vec<_> = case.stops.iter().map(stop).collect();
        for order in ["as listed", "reversed"] {
            let got = check_odometer_order(&stops, &stop(&case.stop))
                .err()
                .map(Conflict::from);
            assert_eq!(got, case.conflict, "{} ({}), {order}", case.id, case.name);
            // The check of a whole list says the same of this stop.
            let mut all = stops.clone();
            all.retain(|other| other.id != case.stop.id);
            all.push(stop(&case.stop));
            let in_list = listed(&all)
                .into_iter()
                .find(|(id, _)| *id == case.stop.id)
                .map(|(_, found)| found);
            assert_eq!(in_list, case.conflict, "{}, {order}: in a list", case.id);
            stops.reverse();
        }
    }
}

#[test]
fn odometer_lists() {
    for list in load().lists {
        let label = format!("{} ({})", list.id, list.name);
        let expected: Vec<(String, Conflict)> = list
            .conflicts
            .into_iter()
            .map(|c| {
                let (previous, next) = (c.previous, c.next);
                (c.id, Conflict { previous, next })
            })
            .collect();
        let mut stops: Vec<_> = list.stops.iter().map(stop).collect();
        assert_eq!(listed(&stops), expected, "{label}");
        stops.reverse();
        assert_eq!(listed(&stops), expected, "{label}, reversed");
        for one in &stops {
            let alone = check_odometer_order(&stops, one).err().map(Conflict::from);
            let found = expected.iter().find(|(id, _)| *id == one.id);
            assert_eq!(alone.as_ref(), found.map(|(_, c)| c), "{label}: {}", one.id);
        }
    }
}
