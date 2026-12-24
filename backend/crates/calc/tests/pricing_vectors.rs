//! Runs the shared pricing vectors in `testdata/calc/pricing.json`; the TypeScript
//! implementation runs the same file (`frontend/src/lib/calc/pricing.test.ts`).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::str::FromStr;

use gefuel_calc::{
    PaidEntry, PriceEntry, PricingInput, compute_pricing, paid_total_with_coupon,
    pump_total_before_coupon, savings,
};
use rust_decimal::Decimal;
use serde::Deserialize;

#[derive(Deserialize)]
struct Vectors {
    cases: Vec<Case>,
    savings: Vec<SavingsCase>,
    before_coupon: Vec<BeforeCouponCase>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BeforeCouponCase {
    id: String,
    name: String,
    input: BeforeCouponInput,
    expected: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BeforeCouponInput {
    volume_l: String,
    coupon_per_l: Option<String>,
    after: String,
    currency_decimals: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SavingsCase {
    id: String,
    name: String,
    input: SavingsInput,
    expected: ExpectedSavings,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SavingsInput {
    volume_l: String,
    pump_total: String,
    coupon_per_l: Option<String>,
    paid_total: String,
    currency_decimals: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedSavings {
    discount: String,
    rest: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    name: String,
    input: Input,
    expected: Option<BTreeMap<String, String>>,
    errors: Option<Vec<ExpectedError>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    volume_l: String,
    price_entry: String,
    pump_total: Option<String>,
    pump_price_per_l: Option<String>,
    coupon_per_l: Option<String>,
    paid_entry: Option<String>,
    paid_total: Option<String>,
    currency_decimals: u32,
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

fn to_input(input: &Input) -> PricingInput {
    let price = match input.price_entry.as_str() {
        "total" => PriceEntry::Total(dec(input.pump_total.as_deref().unwrap())),
        "unit" => PriceEntry::Unit(dec(input.pump_price_per_l.as_deref().unwrap())),
        other => panic!("unknown price_entry {other}"),
    };
    let paid = match input.paid_entry.as_deref().unwrap_or("calculated") {
        "calculated" => PaidEntry::Calculated,
        "typed" => PaidEntry::Typed(dec(input.paid_total.as_deref().unwrap())),
        other => panic!("unknown paid_entry {other}"),
    };
    PricingInput {
        volume_l: dec(&input.volume_l),
        price,
        coupon_per_l: input.coupon_per_l.as_deref().map(dec),
        paid,
        currency_decimals: input.currency_decimals,
    }
}

fn vectors() -> Vectors {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../testdata/calc/pricing.json");
    let text = std::fs::read_to_string(&path).expect("read testdata/calc/pricing.json");
    serde_json::from_str(&text).expect("parse pricing.json")
}

#[test]
fn savings_vectors() {
    let cases = vectors().savings;
    assert!(cases.len() >= 8, "table R has at least 8 cases");
    for SavingsCase {
        id,
        name,
        input,
        expected,
    } in cases
    {
        let got = savings(
            dec(&input.pump_total),
            dec(&input.volume_l),
            input.coupon_per_l.as_deref().map(dec),
            dec(&input.paid_total),
            input.currency_decimals,
        );
        assert_eq!(
            (got.discount.to_string(), got.rest.to_string()),
            (expected.discount, expected.rest),
            "{id} ({name})"
        );
    }
}

#[test]
fn before_coupon_vectors() {
    let cases = vectors().before_coupon;
    assert!(cases.len() >= 7, "table B has at least 7 cases");
    for case in cases {
        let input = case.input;
        let (volume, after) = (dec(&input.volume_l), dec(&input.after));
        let coupon = input.coupon_per_l.as_deref().map(dec);
        let decimals = input.currency_decimals;
        let total = pump_total_before_coupon(after, volume, coupon, decimals);
        assert_eq!(
            total.to_string(),
            case.expected,
            "{} ({})",
            case.id,
            case.name
        );
        let back = paid_total_with_coupon(total, volume, coupon, decimals);
        assert_eq!(back, after, "{} ({})", case.id, case.name);
    }
}

#[test]
fn pricing_vectors() {
    let vectors = vectors();
    assert!(
        vectors.cases.len() >= 11,
        "the P table has at least 11 cases"
    );

    let mut failures = Vec::new();
    for case in &vectors.cases {
        let got = match compute_pricing(&to_input(&case.input)) {
            Ok(p) => Ok(BTreeMap::from([
                ("pump_total".to_owned(), p.pump_total.to_string()),
                (
                    "pump_price_per_l".to_owned(),
                    p.pump_price_per_l.to_string(),
                ),
                ("paid_total".to_owned(), p.paid_total.to_string()),
                (
                    "paid_price_per_l".to_owned(),
                    p.paid_price_per_l.to_string(),
                ),
            ])),
            Err(errors) => Err(errors
                .iter()
                .map(|e| ExpectedError {
                    field: e.field.as_str().to_owned(),
                    code: e.code.as_str().to_owned(),
                })
                .collect::<Vec<_>>()),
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
