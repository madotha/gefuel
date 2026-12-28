//! The summary of a vehicle and its month totals through the API. The role
//! matrix of both routes is in `tests/server/vehicles.rs`; the averages run the shared
//! vectors of `testdata/calc/` here once more, through the server.

use crate::common;

use std::path::PathBuf;

use axum::{
    Router,
    http::{Method, StatusCode},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use common::{NewUser, Reply, app, call, create_user, get_as, login};

const PASSWORD: &str = "correct horse battery";

/// An owner who is signed in, with one vehicle in CHF.
struct Setup {
    pool: PgPool,
    app: Router,
    token: String,
    owner: Uuid,
    vehicle: Uuid,
}

async fn seed_vehicle(pool: &PgPool, owner: Uuid, currency: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO vehicles (owner_id, name, fuel_type, currency)
         VALUES ($1, 'Vehicle', 'petrol', $2) RETURNING id",
    )
    .bind(owner)
    .bind(currency)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn setup(pool: PgPool) -> Setup {
    let owner = create_user(&pool, "owner", PASSWORD, NewUser::default()).await;
    let vehicle = seed_vehicle(&pool, owner, "CHF").await;
    let app = app(pool.clone());
    let token = login(&app, "owner", PASSWORD).await;
    Setup {
        pool,
        app,
        token,
        owner,
        vehicle,
    }
}

impl Setup {
    async fn get(&self, vehicle: Uuid, path: &str) -> Reply {
        get_as(&format!("/api/v1/vehicles/{vehicle}/{path}"), &self.token)
            .send(&self.app)
            .await
    }

    async fn summary(&self, today: &str) -> Value {
        let reply = self
            .get(self.vehicle, &format!("summary?today={today}"))
            .await;
        reply.assert(StatusCode::OK);
        reply.json
    }

    async fn months(&self) -> Value {
        let reply = self.get(self.vehicle, "fuel-stops/months").await;
        reply.assert(StatusCode::OK);
        reply.json
    }

    async fn created(&self, vehicle: Uuid, body: &Value) -> Value {
        let reply = call(
            Method::POST,
            &format!("/api/v1/vehicles/{vehicle}/fuel-stops"),
        )
        .token(&self.token)
        .json(body)
        .send(&self.app)
        .await;
        reply.assert(StatusCode::CREATED);
        reply.json
    }

    /// 40 L for 80.00 CHF at 08:00 on a date, with other fields on top.
    async fn stop(&self, date: &str, odometer: Option<&str>, changes: Value) -> Value {
        let mut body = json!({
            "occurred_at": format!("{date}T08:00:00+01:00"), "odometer_km": odometer,
            "volume_l": "40", "price_entry": "total", "pump_total": "80.00"
        });
        for (key, value) in changes.as_object().unwrap() {
            body[key] = value.clone();
        }
        self.created(self.vehicle, &body).await
    }

    async fn delete(&self, stop: &Value) {
        call(
            Method::DELETE,
            &format!(
                "/api/v1/vehicles/{}/fuel-stops/{}",
                self.vehicle,
                stop["id"].as_str().unwrap()
            ),
        )
        .token(&self.token)
        .send(&self.app)
        .await
        .assert(StatusCode::NO_CONTENT);
    }
}

fn error(reply: &Reply) -> (&str, &str) {
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    (
        reply.json["errors"][0]["field"].as_str().unwrap(),
        reply.json["errors"][0]["code"].as_str().unwrap(),
    )
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_vehicle_without_stops(pool: PgPool) {
    let s = setup(pool).await;
    assert_eq!(
        s.summary("2026-03-08").await,
        json!({
            "currency": "CHF", "stop_count": 0, "last_stop": null, "last_odometer": null,
            "last_coupon_per_l": null, "last_coupon_currency": null,
            "averages": {
                "from": null, "to": "2026-03-08", "full_period": false, "distance_km": "0",
                "segment_count": 0, "l_per_100km": null, "cost_per_100km": null
            },
            "last_30_days": { "paid_total": "0.00", "stop_count": 0 },
            "recent_prices": []
        })
    );
    assert_eq!(s.months().await, json!([]));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_vehicle_with_one_stop(pool: PgPool) {
    let s = setup(pool).await;
    let stop = s
        .stop(
            "2026-03-02",
            Some("10000.5"),
            json!({ "coupon_per_l": "0.05" }),
        )
        .await;
    let summary = s.summary("2026-03-08").await;
    assert_eq!(
        summary,
        json!({
            "currency": "CHF", "stop_count": 1, "last_stop": stop,
            "last_odometer": {
                "odometer_km": "10000.5", "occurred_at": "2026-03-02T08:00:00+01:00",
                "stop_id": stop["id"]
            },
            "last_coupon_per_l": "0.05", "last_coupon_currency": "CHF",
            "averages": {
                "from": "2026-03-02", "to": "2026-03-08", "full_period": false,
                "distance_km": "0", "segment_count": 0, "l_per_100km": null,
                "cost_per_100km": null
            },
            // The amount paid, but the price at the pump.
            "last_30_days": { "paid_total": "78.00", "stop_count": 1 },
            "recent_prices": [{
                "stop_id": stop["id"], "local_date": "2026-03-02", "price_per_l": "2.000",
                "currency": "CHF"
            }]
        })
    );
    assert_eq!(
        s.months().await,
        json!([{ "month": "2026-03", "stop_count": 1, "paid_total": "78.00" }])
    );
}

/// The tank was full at purchase, as a vector says; `null`: nothing is known.
async fn set_purchase(pool: &PgPool, vehicle: Uuid, purchase: &Value) {
    sqlx::query(
        "UPDATE vehicles SET purchase_full_tank = $2, purchase_odometer_km = $3::numeric,
                             purchase_date = $4::date WHERE id = $1",
    )
    .bind(vehicle)
    .bind(!purchase.is_null())
    .bind(purchase["odometer_km"].as_str())
    .bind(purchase["date"].as_str())
    .execute(pool)
    .await
    .unwrap();
}

/// C12 to C14 and every other vector with a period.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn consumption_vectors_through_the_summary(pool: PgPool) {
    let s = setup(pool).await;
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../testdata/calc/consumption.json");
    let file: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut checked = Vec::new();
    for case in file["cases"].as_array().unwrap() {
        let name = case["id"].as_str().unwrap();
        let Some(periods) = case["periods"].as_array() else {
            continue;
        };
        let vehicle = seed_vehicle(&s.pool, s.owner, "CHF").await;
        set_purchase(&s.pool, vehicle, &case["purchase"]).await;
        for input in case["stops"].as_array().unwrap() {
            let mut body = json!({
                "price_entry": "total", "pump_total": input["paid_total_vehicle"],
                "missed_previous": input["missed_previous"].as_bool().unwrap_or(false)
            });
            for key in ["occurred_at", "odometer_km", "is_full", "volume_l"] {
                body[key] = input[key].clone();
            }
            // C16: a stop in another currency; only the converted amount counts.
            if input.get("paid_total").is_some() {
                body["currency"] = json!("CZK");
                body["pump_total"] = input["paid_total"].clone();
                body["fx_rate"] = json!("0.03841633");
            }
            s.created(vehicle, &body).await;
        }
        for period in periods {
            // No vector has a stretch that ends before its period, so 12 months
            // up to the same day give the same averages.
            let today = period["to"].as_str().unwrap_or("2026-02-28");
            let reply = s.get(vehicle, &format!("summary?today={today}")).await;
            reply.assert(StatusCode::OK);
            let (got, expected) = (&reply.json["averages"], &period["expected"]);
            for key in ["segment_count", "l_per_100km", "cost_per_100km"] {
                assert_eq!(got[key], expected[key], "{name}: {key} up to {today}");
            }
            let km = expected["distance_km"].as_str().unwrap();
            assert_eq!(got["distance_km"], km.trim_end_matches(".0"), "{name}");
        }
        checked.push(name.to_owned());
    }
    for name in ["C12", "C13", "C14", "C16", "B1"] {
        assert!(checked.iter().any(|c| c == name), "{name} was not checked");
    }
}

/// Averages cover 12 months, both ends included, by the date a stretch ends.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn averages_cover_the_last_12_months(pool: PgPool) {
    let s = setup(pool).await;
    s.stop("2025-02-01", Some("10000"), json!({})).await;
    s.stop("2025-03-08", Some("10400"), json!({})).await; // 10.00
    s.stop("2025-06-01", Some("10900"), json!({ "volume_l": "30" }))
        .await; // 6.00

    let averages = |today: &'static str| {
        let s = &s;
        async move { s.summary(today).await["averages"].clone() }
    };
    // The first stretch ends exactly 12 months ago: 70 L over 900 km.
    assert_eq!(
        averages("2026-03-08").await,
        json!({
            "from": "2025-03-08", "to": "2026-03-08", "full_period": true, "distance_km": "900",
            "segment_count": 2, "l_per_100km": "7.78", "cost_per_100km": "17.78"
        })
    );
    // A day later it is out.
    assert_eq!(
        averages("2026-03-09").await,
        json!({
            "from": "2025-03-09", "to": "2026-03-09", "full_period": true, "distance_km": "500",
            "segment_count": 1, "l_per_100km": "6.00", "cost_per_100km": "16.00"
        })
    );
    // Nothing measured in the last 12 months, but older data.
    let none = averages("2026-06-02").await;
    assert_eq!(none["segment_count"], 0);
    assert_eq!(none["l_per_100km"], Value::Null);
    assert_eq!(none["full_period"], true);
    // Less than 12 months since the first stop; it turns full on the day.
    let short = averages("2026-01-31").await;
    assert_eq!(short["from"], "2025-02-01");
    assert_eq!(short["full_period"], false);
    let full = averages("2026-02-01").await;
    assert_eq!(full["from"], "2025-02-01");
    assert_eq!(full["full_period"], true);
}

/// Partial fills count in the stretch around them, a missed stop voids its
/// stretch, an unknown odometer is no measuring point.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn partial_void_and_unknown_stops(pool: PgPool) {
    let s = setup(pool).await;
    s.stop("2026-03-01", Some("10000"), json!({})).await;
    s.stop(
        "2026-03-02",
        Some("10300"),
        json!({ "is_full": false, "volume_l": "20" }),
    )
    .await;
    s.stop("2026-03-03", Some("10800"), json!({ "volume_l": "36" }))
        .await; // 56 L over 800 km
    s.stop(
        "2026-03-04",
        Some("12000"),
        json!({ "missed_previous": true }),
    )
    .await; // void
    let last = s
        .stop("2026-03-05", None, json!({ "volume_l": "30" }))
        .await;

    let summary = s.summary("2026-03-08").await;
    assert_eq!(summary["averages"]["l_per_100km"], "7.00");
    assert_eq!(summary["averages"]["cost_per_100km"], "20.00");
    assert_eq!(summary["averages"]["distance_km"], "800");
    assert_eq!(summary["averages"]["segment_count"], 1);
    // The money counts all the same.
    assert_eq!(
        summary["last_30_days"],
        json!({ "paid_total": "400.00", "stop_count": 5 })
    );
    // The last stop is the unknown one, the last reading the one before.
    assert_eq!(summary["last_stop"]["id"], last["id"]);
    assert_eq!(summary["last_stop"]["consumption"]["state"], "none");
    assert_eq!(summary["last_odometer"]["odometer_km"], "12000");
}

/// Prices and the last stop keep the stop's currency, totals and averages use
/// the vehicle's.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn mixed_currencies(pool: PgPool) {
    let s = setup(pool).await;
    let eur = |total: &str| json!({ "currency": "EUR", "fx_rate": "0.94", "pump_total": total, "coupon_per_l": "0.1" });
    s.stop("2026-03-01", Some("10000"), json!({})).await;
    s.stop("2026-03-02", Some("10500"), eur("60.00")).await; // paid 56.00 EUR = 52.64 CHF
    s.stop(
        "2026-03-03",
        Some("11000"),
        json!({ "pump_total": "72.00" }),
    )
    .await;

    let summary = s.summary("2026-03-08").await;
    assert_eq!(summary["currency"], "CHF");
    assert_eq!(
        summary["last_30_days"],
        json!({ "paid_total": "204.64", "stop_count": 3 })
    );
    // 124.64 CHF over 1000 km.
    assert_eq!(summary["averages"]["cost_per_100km"], "12.46");
    assert_eq!(summary["last_coupon_per_l"], "0.1");
    assert_eq!(summary["last_coupon_currency"], "EUR");
    let prices = |summary: &Value| -> Vec<(String, String)> {
        summary["recent_prices"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                (
                    p["price_per_l"].as_str().unwrap().to_owned(),
                    p["currency"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    };
    let pair = |price: &str, currency: &str| (price.to_owned(), currency.to_owned());
    assert_eq!(
        prices(&summary),
        [pair("2.000", "CHF"), pair("1.800", "CHF")]
    );
    assert_eq!(
        s.months().await,
        json!([{ "month": "2026-03", "stop_count": 3, "paid_total": "204.64" }])
    );

    let last = s.stop("2026-03-04", Some("11500"), eur("64.00")).await;
    let summary = s.summary("2026-03-08").await;
    assert_eq!(summary["last_stop"], last);
    assert_eq!(summary["last_stop"]["currency"], "EUR");
    assert_eq!(summary["last_stop"]["paid_total"], "60.00");
    assert_eq!(
        prices(&summary),
        [pair("1.500", "EUR"), pair("1.600", "EUR")]
    );
}

/// Months, the 30 days and the price line go by the date as entered, not UTC;
/// the order of entry does not matter.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn periods_go_by_the_local_date(pool: PgPool) {
    let s = setup(pool).await;
    let at = |at: &str, total: &str| json!({ "occurred_at": at, "pump_total": total });
    // 31 March 23:30 UTC, but 1 April at the place; and the other way round.
    s.stop("", None, at("2026-04-01T00:30:00+01:00", "10.00"))
        .await;
    s.stop("", None, at("2026-02-28T22:00:00-05:00", "20.00"))
        .await;
    s.stop("", None, at("2025-12-31T23:59:59+01:00", "40.00"))
        .await;
    s.stop("", None, at("2026-01-01T00:00:00+01:00", "80.00"))
        .await;
    assert_eq!(
        s.months().await,
        json!([
            { "month": "2026-04", "stop_count": 1, "paid_total": "10.00" },
            { "month": "2026-02", "stop_count": 1, "paid_total": "20.00" },
            { "month": "2026-01", "stop_count": 1, "paid_total": "80.00" },
            { "month": "2025-12", "stop_count": 1, "paid_total": "40.00" }
        ])
    );
    for (today, paid, count) in [
        ("2026-03-29", "20.00", 1), // 28 February is day 30
        ("2026-03-30", "0.00", 0),
        ("2026-03-31", "0.00", 0), // the stop of 1 April is not there yet
        ("2026-04-01", "10.00", 1),
        ("2026-01-29", "120.00", 2),
    ] {
        assert_eq!(
            s.summary(today).await["last_30_days"],
            json!({ "paid_total": paid, "stop_count": count }),
            "{today}"
        );
    }
    let dates: Vec<Value> = s.summary("2026-04-01").await["recent_prices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["local_date"].clone())
        .collect();
    assert_eq!(
        dates,
        ["2025-12-31", "2026-01-01", "2026-02-28", "2026-04-01"]
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn six_prices_and_no_deleted_stops(pool: PgPool) {
    let s = setup(pool).await;
    let mut stops = Vec::new();
    for n in 1..=8_u32 {
        let changes = json!({ "pump_total": format!("{}.00", 40 + 4 * n) });
        let date = format!("2026-03-{n:02}");
        stops.push(
            s.stop(&date, Some(&(10_000 + 500 * n).to_string()), changes)
                .await,
        );
    }
    s.delete(&stops[7]).await;
    s.delete(&stops[4]).await;
    let summary = s.summary("2026-03-08").await;
    assert_eq!(summary["stop_count"], 6);
    assert_eq!(summary["last_stop"]["id"], stops[6]["id"]);
    assert_eq!(summary["last_odometer"]["stop_id"], stops[6]["id"]);
    let ids: Vec<&Value> = summary["recent_prices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| &p["stop_id"])
        .collect();
    let expected: Vec<&Value> = [0, 1, 2, 3, 5, 6].map(|n: usize| &stops[n]["id"]).into();
    assert_eq!(ids, expected);
    // Stop 6 now closes the 1000 km since stop 4.
    assert_eq!(summary["averages"]["segment_count"], 5);
    assert_eq!(summary["averages"]["distance_km"], "3000");
    // 48 + 52 + 56 + 64 + 68 and the first one's 44.
    assert_eq!(
        s.months().await,
        json!([{ "month": "2026-03", "stop_count": 6, "paid_total": "332.00" }])
    );

    // Eight stops: the six newest.
    for n in 9..=10_u32 {
        let date = format!("2026-03-{n:02}");
        s.stop(&date, None, json!({})).await;
    }
    let summary = s.summary("2026-03-10").await;
    let prices = summary["recent_prices"].as_array().unwrap();
    assert_eq!(prices.len(), 6);
    assert_eq!(prices[0]["stop_id"], stops[2]["id"]);
    assert_eq!(prices[5]["local_date"], "2026-03-10");
}

/// Free fuel counts with its litres and with nothing paid, and says nothing about prices, also not which currency
/// they are in.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn free_fuel_counts_as_litres_and_not_as_a_price(pool: PgPool) {
    let s = setup(pool).await;
    let first = s.stop("2026-03-01", Some("10000"), json!({})).await;
    let second = s.stop("2026-03-03", Some("10500"), json!({})).await;
    let free = json!({ "pump_total": "0", "currency": "EUR", "fx_rate": "0.95" });
    let free = s.stop("2026-03-05", Some("11000"), free).await;
    let summary = s.summary("2026-03-08").await;
    assert_eq!(summary["last_stop"]["id"], free["id"]);
    // 80 L and 80.00 on 1000 km.
    let averages = &summary["averages"];
    assert_eq!(
        (&averages["l_per_100km"], &averages["cost_per_100km"]),
        (&json!("8.00"), &json!("8.00"))
    );
    assert_eq!(
        summary["last_30_days"],
        json!({ "paid_total": "160.00", "stop_count": 3 })
    );
    let prices = summary["recent_prices"].as_array().unwrap();
    let prices: Vec<_> = prices.iter().map(|price| &price["stop_id"]).collect();
    assert_eq!(prices, [&first["id"], &second["id"]]);

    // Nothing but free fuel.
    s.delete(&first).await;
    s.delete(&second).await;
    let purchase = "UPDATE vehicles SET purchase_full_tank = true, purchase_odometer_km = 10500";
    sqlx::query(purchase).execute(&s.pool).await.unwrap();
    let summary = s.summary("2026-03-08").await;
    assert_eq!(summary["recent_prices"], json!([]));
    assert_eq!(summary["averages"]["cost_per_100km"], "0.00");
    let years = s.get(s.vehicle, "years").await;
    assert_eq!(
        years.assert(StatusCode::OK).json["years"][0]["paid_total"],
        "0.00"
    );
    let costs = s.get(s.vehicle, "costs/years").await;
    costs.assert(StatusCode::OK);
    s.get(s.vehicle, "history/months")
        .await
        .assert(StatusCode::OK);
}

/// Amounts have the decimals of the vehicle's currency.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_currency_without_decimals(pool: PgPool) {
    let s = setup(pool).await;
    let vehicle = seed_vehicle(&s.pool, s.owner, "JPY").await;
    s.created(
        vehicle,
        &json!({
            "occurred_at": "2026-03-08T08:00:00Z", "odometer_km": null, "volume_l": "30",
            "price_entry": "total", "pump_total": "5224"
        }),
    )
    .await;
    let reply = s.get(vehicle, "summary?today=2026-03-08").await;
    assert_eq!(reply.json["last_30_days"]["paid_total"], "5224");
    let reply = s.get(vehicle, "fuel-stops/months").await;
    assert_eq!(reply.json[0]["paid_total"], "5224");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn today_is_checked(pool: PgPool) {
    let s = setup(pool).await;
    for (query, code) in [
        ("", "required"),
        ("?today=", "invalid"),
        ("?today=2026-02-30", "invalid"),
        ("?today=2026-03-08&today=2026-03-09", "invalid"),
        ("?today=2026-03-08&other=1", "invalid"),
        ("?today=1885-12-31", "out_of_range"),
        ("?today=9999-12-31", "out_of_range"),
    ] {
        let reply = s.get(s.vehicle, &format!("summary{query}")).await;
        assert_eq!(error(&reply), ("today", code), "{query}");
    }
}

/// Money and litres go by the stop's year, consumption and kilometres by the year in which the
/// stretch ends; a stretch with a missing stop was driven, but is not measured.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn numbers_per_year(pool: PgPool) {
    let s = setup(pool).await;
    let years = async || {
        let reply = s.get(s.vehicle, "years").await;
        reply.assert(StatusCode::OK);
        reply.json
    };
    assert_eq!(years().await, json!({ "currency": "CHF", "years": [] }));

    let litres = |volume: &str, total: &str| json!({ "volume_l": volume, "pump_total": total });
    // The only stop of its year: nothing driven, nothing measured.
    s.stop("2023-12-01", Some("10000"), litres("40", "80.00"))
        .await;
    // Over two New Years: all of it counts in 2025.
    s.stop("2025-01-10", Some("10500"), litres("30", "60.00"))
        .await;
    // A short, thirsty stretch: 40 L on 1000 km together, not the mean of 6 and 2 L.
    s.stop("2025-12-31", Some("11000"), litres("10", "20.00"))
        .await;
    s.stop(
        "2026-01-01",
        Some("11200"),
        json!({ "volume_l": "20", "pump_total": "50.00", "is_full": false }),
    )
    .await;
    s.stop(
        "2026-02-01",
        Some("11900"),
        json!({ "volume_l": "40", "pump_total": "70.00", "missed_previous": true }),
    )
    .await;
    s.stop("2026-03-01", Some("12150.5"), litres("15.03", "30.05"))
        .await;
    let gone = s.stop("2026-03-02", Some("13000"), json!({})).await;
    s.delete(&gone).await;

    assert_eq!(
        years().await,
        json!({ "currency": "CHF", "years": [
            {
                "year": 2026, "stop_count": 3, "volume_l": "75.03", "paid_total": "150.05",
                "driven_km": "1150.5", "l_per_100km": "6.00", "cost_per_100km": "12.00"
            },
            {
                "year": 2025, "stop_count": 2, "volume_l": "40", "paid_total": "80.00",
                "driven_km": "1000", "l_per_100km": "4.00", "cost_per_100km": "8.00"
            },
            {
                "year": 2023, "stop_count": 1, "volume_l": "40", "paid_total": "80.00",
                "driven_km": null, "l_per_100km": null, "cost_per_100km": null
            }
        ]})
    );
}

/// Bought with a full tank at 9000 km: the way to the first full stop counts in the years, the
/// averages and the list, and deleting that stop asks about the next one. Without the switch
/// nothing of it is there.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_full_tank_at_purchase_counts_everywhere(pool: PgPool) {
    let s = setup(pool).await;
    let first = s.stop("2025-12-20", Some("9500"), json!({})).await;
    s.stop("2026-01-10", Some("10000"), json!({ "volume_l": "30" }))
        .await;
    let numbers = async || {
        let years = s.get(s.vehicle, "years").await.json["years"].clone();
        let list = s.get(s.vehicle, "fuel-stops").await.json;
        let averages = s.summary("2026-01-31").await["averages"].clone();
        json!([
            years[1]["driven_km"],
            years[1]["l_per_100km"],
            years[0]["driven_km"],
            list["stops"][1]["consumption"]["l_per_100km"],
            averages["distance_km"],
            averages["l_per_100km"]
        ])
    };
    let ask = async || {
        let id = first["id"].as_str().unwrap();
        let path = format!("/api/v1/vehicles/{}/fuel-stops/gaps", s.vehicle);
        let body = json!({ "stops": [{ "id": id, "version": 1 }] });
        let reply = call(Method::POST, &path).token(&s.token).json(&body);
        let reply = reply.send(&s.app).await;
        reply.assert(StatusCode::OK);
        reply.json["next_stops"].as_array().unwrap().len()
    };
    let purchase = json!({ "odometer_km": "9000", "date": "2025-12-01" });
    let without = json!([null, null, "500", null, "500", "6.00"]);
    assert_eq!((numbers().await, ask().await), (without.clone(), 0));
    set_purchase(&s.pool, s.vehicle, &purchase).await;
    let with = json!(["500", "8.00", "500", "8.00", "1000", "7.00"]);
    assert_eq!((numbers().await, ask().await), (with, 1));
    // The reading alone, as before 0.9.0, changes nothing.
    sqlx::query("UPDATE vehicles SET purchase_full_tank = false")
        .execute(&s.pool)
        .await
        .unwrap();
    assert_eq!((numbers().await, ask().await), (without, 0));
}
