//! Runs the shared currency vectors in `testdata/calc/fx.json`; the TypeScript
//! implementation runs the same file (`frontend/src/lib/calc/fx.test.ts`).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::str::FromStr;

use gefuel_calc::{EurRate, convert_to_vehicle, resolve_fx};
use rust_decimal::Decimal;
use serde::Deserialize;
use time::Date;
use time::format_description::well_known::Iso8601;

#[derive(Deserialize)]
struct Vectors {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    name: String,
    input: Input,
    expected: Option<BTreeMap<String, Option<String>>>,
    errors: Option<Vec<ExpectedError>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    stop_currency: String,
    vehicle_currency: String,
    local_date: String,
    paid_total: String,
    vehicle_decimals: u32,
    typed_rate: Option<String>,
    rates: Vec<RateRow>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RateRow {
    rate_date: String,
    currency: String,
    eur_rate: String,
}

#[derive(Deserialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct ExpectedError {
    field: String,
    code: String,
}

fn dec(text: &str) -> Decimal {
    Decimal::from_str(text).unwrap_or_else(|_| panic!("bad decimal in vectors: {text}"))
}

fn date(text: &str) -> Date {
    Date::parse(text, &Iso8601::DATE).unwrap_or_else(|_| panic!("bad date in vectors: {text}"))
}

#[test]
fn fx_vectors() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../testdata/calc/fx.json");
    let text = std::fs::read_to_string(&path).expect("read testdata/calc/fx.json");
    let vectors: Vectors = serde_json::from_str(&text).expect("parse fx.json");
    for id in ["F1", "F2", "F3", "F4", "F5", "F6", "F7a", "F7b", "F8", "F9"] {
        assert!(
            vectors.cases.iter().any(|c| c.id == id),
            "table F case {id} is missing"
        );
    }

    let mut failures = Vec::new();
    for case in &vectors.cases {
        let input = &case.input;
        let rates: Vec<EurRate> = input
            .rates
            .iter()
            .map(|r| EurRate {
                rate_date: date(&r.rate_date),
                currency: r.currency.clone(),
                eur_rate: dec(&r.eur_rate),
            })
            .collect();
        let got = match resolve_fx(
            &input.stop_currency,
            &input.vehicle_currency,
            date(&input.local_date),
            input.typed_rate.as_deref().map(dec),
            &rates,
        ) {
            Ok(fx) => Ok(BTreeMap::from([
                ("fx_rate".to_owned(), Some(fx.rate.to_string())),
                ("fx_source".to_owned(), Some(fx.source.as_str().to_owned())),
                (
                    "fx_rate_date".to_owned(),
                    fx.rate_date.map(|d| d.to_string()),
                ),
                (
                    "paid_total_vehicle".to_owned(),
                    Some(
                        convert_to_vehicle(dec(&input.paid_total), fx.rate, input.vehicle_decimals)
                            .to_string(),
                    ),
                ),
            ])),
            Err(error) => Err(vec![ExpectedError {
                field: error.field.as_str().to_owned(),
                code: error.code.as_str().to_owned(),
            }]),
        };
        let ok = match (&case.expected, &case.errors, &got) {
            (Some(expected), None, Ok(values)) => expected == values,
            (None, Some(expected), Err(errors)) => expected == errors,
            _ => false,
        };
        if !ok {
            failures.push(format!("{} ({}): got {got:?}", case.id, case.name));
        }
    }
    assert!(
        failures.is_empty(),
        "failing vectors:\n{}",
        failures.join("\n")
    );
}
