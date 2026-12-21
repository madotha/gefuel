//! Runs the shared odometer order vectors in `testdata/calc/odometer.json`; the TypeScript
//! implementation runs the same file (`frontend/src/lib/calc/odometer.test.ts`).

use std::path::PathBuf;
use std::str::FromStr;

use gefuel_calc::{OdometerStop, check_odometer_order};
use rust_decimal::Decimal;
use serde::Deserialize;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

#[derive(Deserialize)]
struct Vectors {
    cases: Vec<Case>,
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

#[derive(Deserialize, Debug, PartialEq, Eq)]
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

#[test]
fn odometer_vectors() {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../testdata/calc/odometer.json");
    let text = std::fs::read_to_string(&path).expect("read testdata/calc/odometer.json");
    let vectors: Vectors = serde_json::from_str(&text).expect("parse odometer.json");
    assert!(vectors.cases.len() >= 14, "table O is complete");
    for case in &vectors.cases {
        assert_ne!(case.ok, case.conflict.is_some(), "{}: one outcome", case.id);
        let mut stops: Vec<_> = case.stops.iter().map(stop).collect();
        for order in ["as listed", "reversed"] {
            let got = check_odometer_order(&stops, &stop(&case.stop))
                .err()
                .map(|e| Conflict {
                    previous: e.previous.map(|s| s.id),
                    next: e.next.map(|s| s.id),
                });
            assert_eq!(got, case.conflict, "{} ({}), {order}", case.id, case.name);
            stops.reverse();
        }
    }
}
