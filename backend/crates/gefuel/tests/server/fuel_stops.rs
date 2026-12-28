//! Fuel stops through the API (architecture, sections 4, 5 and 7). The role
//! matrix of the routes is in `tests/server/vehicles.rs`; the calculations run the shared
//! vectors of `testdata/calc/` here once more, through the server.

use crate::common;

use std::{collections::BTreeSet, path::PathBuf, str::FromStr, time::Duration};

use axum::{
    Router,
    http::{Method, StatusCode},
};
use rust_decimal::Decimal;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use common::{Call, NewUser, Reply, app, burst, call, count, create_user, get_as, login};

const PASSWORD: &str = "correct horse battery";

async fn user(pool: &PgPool, name: &str) -> Uuid {
    create_user(pool, name, PASSWORD, NewUser::default()).await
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

async fn seed_member(pool: &PgPool, vehicle: Uuid, user: Uuid, role: &str) {
    sqlx::query("INSERT INTO vehicle_members (vehicle_id, user_id, role) VALUES ($1, $2, $3)")
        .bind(vehicle)
        .bind(user)
        .bind(role)
        .execute(pool)
        .await
        .unwrap();
}

/// An owner who is signed in, with one vehicle in CHF.
struct Setup {
    pool: PgPool,
    app: Router,
    token: String,
    owner: Uuid,
    vehicle: Uuid,
}

async fn setup(pool: PgPool) -> Setup {
    let owner = user(&pool, "owner").await;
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

fn stops(vehicle: Uuid) -> String {
    format!("/api/v1/vehicles/{vehicle}/fuel-stops")
}

fn id_of(reply: &Reply) -> Uuid {
    reply.json["id"].as_str().unwrap().parse().unwrap()
}

/// 40 L for 80.00 in the vehicle's currency on a day of March 2026.
#[allow(clippy::needless_pass_by_value)] // reads better with `json!` at the calls
fn stop(day: u8, odometer: Value) -> Value {
    json!({
        "occurred_at": format!("2026-03-{day:02}T08:00:00+01:00"), "odometer_km": odometer,
        "volume_l": "40", "price_entry": "total", "pump_total": "80.00"
    })
}

fn with(mut body: Value, changes: &Value) -> Value {
    for (key, value) in changes.as_object().unwrap() {
        body[key] = value.clone();
    }
    body
}

/// The body of an edit that changes nothing, from an answer.
fn edit_of(stop: &Value) -> Value {
    let mut body = json!({});
    for key in [
        "version",
        "occurred_at",
        "odometer_km",
        "trip_a_km",
        "trip_b_km",
        "is_full",
        "missed_previous",
        "volume_l",
        "price_entry",
        "coupon_per_l",
        "paid_entry",
        "currency",
        "fuel_type",
        "fuel_type_other",
        "station_name",
        "station_lat",
        "station_lon",
        "tags",
        "note",
    ] {
        body[key] = stop[key].clone();
    }
    let price = if stop["price_entry"] == "total" {
        "pump_total"
    } else {
        "pump_price_per_l"
    };
    body[price] = stop[price].clone();
    if stop["paid_entry"] == "typed" {
        body["paid_total"] = stop["paid_total"].clone();
    }
    body
}

impl Setup {
    fn post(&self, vehicle: Uuid, body: &Value) -> Call {
        call(Method::POST, &stops(vehicle))
            .token(&self.token)
            .json(body)
    }

    async fn create(&self, body: &Value) -> Reply {
        self.post(self.vehicle, body).send(&self.app).await
    }

    async fn created(&self, body: &Value) -> Value {
        let reply = self.create(body).await;
        reply.assert(StatusCode::CREATED);
        reply.json
    }

    fn path(&self, id: &Value) -> String {
        format!("{}/{}", stops(self.vehicle), id.as_str().unwrap())
    }

    async fn get(&self, id: &Value) -> Reply {
        get_as(&self.path(id), &self.token).send(&self.app).await
    }

    async fn put(&self, id: &Value, body: &Value) -> Reply {
        call(Method::PUT, &self.path(id))
            .token(&self.token)
            .json(body)
            .send(&self.app)
            .await
    }

    async fn delete(&self, id: &Value) -> Reply {
        call(Method::DELETE, &self.path(id))
            .token(&self.token)
            .send(&self.app)
            .await
    }

    /// Deletes with a query, e.g. `on_gap=ask`.
    async fn delete_with(&self, id: &Value, query: &str) -> Reply {
        let path = format!("{}/{}?{query}", stops(self.vehicle), id.as_str().unwrap());
        let request = call(Method::DELETE, &path).token(&self.token);
        request.send(&self.app).await
    }

    async fn restore(&self, id: &Value) -> Reply {
        call(Method::POST, &format!("{}/restore", self.path(id)))
            .token(&self.token)
            .send(&self.app)
            .await
    }

    /// (state, L/100 km) of a stop as it is now.
    async fn consumption(&self, id: &Value) -> (String, Value) {
        let reply = self.get(id).await;
        reply.assert(StatusCode::OK);
        let consumption = &reply.json["consumption"];
        (
            consumption["state"].as_str().unwrap().to_owned(),
            consumption["l_per_100km"].clone(),
        )
    }

    async fn set_currency(&self, version: i64, currency: &str) -> Reply {
        self.currency_call(self.vehicle, version, currency)
            .send(&self.app)
            .await
    }

    fn currency_call(&self, vehicle: Uuid, version: i64, currency: &str) -> Call {
        call(Method::PUT, &format!("/api/v1/vehicles/{vehicle}"))
            .token(&self.token)
            .json(&json!({
                "version": version, "name": "Vehicle", "vehicle_type": "car", "fuel_type": "petrol",
                "currency": currency
            }))
    }
}

fn field_codes(reply: &Reply) -> BTreeSet<(String, String)> {
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    codes(&reply.json["errors"])
}

fn codes(errors: &Value) -> BTreeSet<(String, String)> {
    errors
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["field"].as_str().unwrap().to_owned(),
                e["code"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn one(field: &str, code: &str) -> BTreeSet<(String, String)> {
    BTreeSet::from([(field.to_owned(), code.to_owned())])
}

fn vectors(name: &str) -> Vec<Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../testdata/calc");
    let text = std::fs::read_to_string(path.join(name)).unwrap();
    let file: Value = serde_json::from_str(&text).unwrap();
    file["cases"].as_array().unwrap().clone()
}

fn dec(value: &Value) -> Decimal {
    Decimal::from_str(
        value
            .as_str()
            .unwrap_or_else(|| panic!("no decimal: {value}")),
    )
    .unwrap()
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_stop_is_stored_and_answered_as_entered(pool: PgPool) {
    let s = setup(pool).await;
    let id = Uuid::now_v7();
    let reply = s
        .create(&json!({
            "id": id, "occurred_at": "2026-03-08T00:30:00+02:00", "odometer_km": "12345.60",
            "trip_a_km": "512.40", "trip_b_km": "0",
            "is_full": false, "missed_previous": true, "volume_l": "40.300",
            "price_entry": "total", "pump_total": "70.0", "coupon_per_l": "0.0500",
            "fuel_type": "other", "fuel_type_other": " E85 ", "station_name": " Main Street ",
            "station_lat": "47.123456",
            "station_lon": "-8.5", "tags": ["trip", " Trip ", "winter"], "note": "line 1\nline 2"
        }))
        .await;
    reply.assert(StatusCode::CREATED);
    let mut answer = reply.json.clone();
    for key in ["created_at", "updated_at"] {
        assert!(answer.as_object_mut().unwrap().remove(key).is_some());
    }
    assert_eq!(
        answer,
        json!({
            "id": id, "occurred_at": "2026-03-08T00:30:00+02:00", "local_date": "2026-03-08",
            "odometer_km": "12345.6", "trip_a_km": "512.4", "trip_b_km": "0", "is_full": false, "missed_previous": true,
            "volume_l": "40.3", "price_entry": "total", "pump_total": "70.00",
            "pump_price_per_l": "1.737", "coupon_per_l": "0.05", "paid_entry": "calculated",
            "paid_total": "67.99", "paid_price_per_l": "1.687", "currency": "CHF",
            "fx_rate": "1", "fx_source": "same", "fx_rate_date": null, "paid_total_vehicle": "67.99",
            "fuel_type": "other", "fuel_type_other": "E85", "station_name": "Main Street",
            "station_lat": "47.123456",
            "station_lon": "-8.5", "station_osm_id": null, "tags": ["trip", "winter"], "note": "line 1\nline 2",
            "consumption": { "state": "none", "l_per_100km": null }, "version": 1
        })
    );
    assert_eq!(s.get(&json!(id)).await.json, reply.json);

    // The defaults, and an ID made by the server.
    let reply = s.create(&stop(9, json!(null))).await;
    reply.assert(StatusCode::CREATED);
    assert_eq!(id_of(&reply).get_version_num(), 7);
    assert_eq!(reply.json["is_full"], true);
    assert_eq!(reply.json["missed_previous"], false);
    assert_eq!(reply.json["odometer_km"], Value::Null);
    assert_eq!(reply.json["currency"], "CHF");
    assert_eq!(reply.json["tags"], json!([]));

    // Unchanged values sent back are no change.
    let reply = s.put(&reply.json["id"], &edit_of(&reply.json)).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["version"], 1);

    let (created, updated): (Uuid, Uuid) =
        sqlx::query_as("SELECT created_by, updated_by FROM fuel_stops WHERE id = $1")
            .bind(id)
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!((created, updated), (s.owner, s.owner));
}

/// Table P of the architecture through the API.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn pricing_vectors_through_the_api(pool: PgPool) {
    let s = setup(pool).await;
    for case in vectors("pricing.json") {
        let input = &case["input"];
        // Currencies with 0, 2 and 3 decimals, on a vehicle in the same one.
        let currency = match input["currency_decimals"].as_u64().unwrap() {
            0 => "JPY",
            2 => "CHF",
            3 => "KWD",
            other => panic!("{other} decimals"),
        };
        let vehicle = seed_vehicle(&s.pool, s.owner, currency).await;
        let mut body = json!({ "occurred_at": "2026-03-08T08:00:00Z", "odometer_km": null });
        for (key, value) in input.as_object().unwrap() {
            if key != "currency_decimals" {
                body[key] = value.clone();
            }
        }
        let reply = s.post(vehicle, &body).send(&s.app).await;
        let what = format!("{}: {}", case["id"], reply.json);
        if let Some(expected) = case["expected"].as_object() {
            assert_eq!(reply.status, StatusCode::CREATED, "{what}");
            for (key, value) in expected {
                assert_eq!(dec(&reply.json[key]), dec(value), "{key} of {what}");
            }
            assert_eq!(
                reply.json["paid_total_vehicle"], reply.json["paid_total"],
                "{what}"
            );
        } else {
            assert_eq!(field_codes(&reply), codes(&case["errors"]), "{what}");
        }
    }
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

/// Table C of the architecture through the API: every case logged stop by
/// stop, newest first, then read as a list.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn consumption_vectors_through_the_api(pool: PgPool) {
    let s = setup(pool).await;
    for case in vectors("consumption.json") {
        let name = case["id"].as_str().unwrap();
        let vehicle = seed_vehicle(&s.pool, s.owner, "CHF").await;
        set_purchase(&s.pool, vehicle, &case["purchase"]).await;
        let mut inputs = case["stops"].as_array().unwrap().clone();
        // IDs that sort like the ones in the vectors: they break ties.
        inputs.sort_by_key(|stop| stop["id"].as_str().unwrap().to_owned());
        let ids: Vec<Uuid> = inputs.iter().map(|_| Uuid::now_v7()).collect();
        let mut refused = false;
        for (input, id) in inputs.iter().zip(&ids).rev() {
            let mut body = json!({
                "id": id, "price_entry": "total", "pump_total": input["paid_total_vehicle"],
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
            let reply = s.post(vehicle, &body).send(&s.app).await;
            if reply.code() == "odometer_out_of_order" {
                refused = true;
                break;
            }
            assert_eq!(reply.status, StatusCode::CREATED, "{name}: {}", reply.json);
            assert_eq!(reply.json["local_date"], input["local_date"], "{name}");
            assert_eq!(
                dec(&reply.json["paid_total_vehicle"]),
                dec(&input["paid_total_vehicle"]),
                "{name}"
            );
        }
        // C11 is the one the validation refuses.
        assert_eq!(refused, name == "C11", "{name}");
        if refused {
            continue;
        }
        let list = get_as(&stops(vehicle), &s.token).send(&s.app).await;
        list.assert(StatusCode::OK);
        let got: Vec<(String, Value)> = list.json["stops"]
            .as_array()
            .unwrap()
            .iter()
            .rev()
            .map(|stop| {
                let id: Uuid = stop["id"].as_str().unwrap().parse().unwrap();
                let index = ids.iter().position(|known| *known == id).unwrap();
                let consumption = match stop["consumption"]["state"].as_str().unwrap() {
                    "none" => Value::Null,
                    "void" => json!("void"),
                    "known" => stop["consumption"]["l_per_100km"].clone(),
                    other => panic!("{other}"),
                };
                (
                    inputs[index]["id"].as_str().unwrap().to_owned(),
                    consumption,
                )
            })
            .collect();
        let expected: Vec<(String, Value)> = case["expected"]["stops"]
            .as_array()
            .unwrap()
            .iter()
            .map(|stop| {
                (
                    stop["id"].as_str().unwrap().to_owned(),
                    stop["consumption"].clone(),
                )
            })
            .collect();
        assert_eq!(got, expected, "{name}");
    }
}

/// C9: edits, deletes and restores change the consumption of the stops after
/// them without any repair.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn consumption_follows_edits_deletes_and_restores(pool: PgPool) {
    let s = setup(pool).await;
    s.created(&stop(1, json!("10000"))).await;
    let middle = s.created(&stop(5, json!("10500"))).await;
    assert_eq!(middle["consumption"]["l_per_100km"], "8.00");
    let last = s.created(&stop(9, json!("11000"))).await;
    let known = |value: &str| ("known".to_owned(), json!(value));
    assert_eq!(s.consumption(&last["id"]).await, known("8.00"));

    // Full to partial: the segments merge (80 L over 1000 km).
    let body = with(edit_of(&middle), &json!({ "is_full": false }));
    let partial = s.put(&middle["id"], &body).await;
    partial.assert(StatusCode::OK);
    assert_eq!(partial.json["consumption"]["state"], "none");
    assert_eq!(s.consumption(&last["id"]).await, known("8.00"));
    // Unknown odometer: the litres still count.
    let body = with(
        edit_of(&partial.json),
        &json!({ "is_full": true, "odometer_km": null, "volume_l": "20" }),
    );
    let unknown = s.put(&middle["id"], &body).await;
    unknown.assert(StatusCode::OK);
    assert_eq!(s.consumption(&last["id"]).await, known("6.00"));
    // Flagged: the segment is void.
    let body = with(edit_of(&unknown.json), &json!({ "missed_previous": true }));
    s.put(&middle["id"], &body).await.assert(StatusCode::OK);
    let void = ("void".to_owned(), Value::Null);
    assert_eq!(s.consumption(&last["id"]).await, void);
    // Deleted: only the last stop's litres are left; restored: void again.
    s.delete(&middle["id"]).await.assert(StatusCode::NO_CONTENT);
    assert_eq!(s.consumption(&last["id"]).await, known("4.00"));
    s.restore(&middle["id"]).await.assert(StatusCode::OK);
    assert_eq!(s.consumption(&last["id"]).await, void);
}

/// Table F as far as it needs no stored ECB rates (those come in step 13).
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn exchange_rates(pool: PgPool) {
    let s = setup(pool).await;
    let foreign = |rate: Value, total: &str| {
        let mut body = with(
            stop(8, json!(null)),
            &json!({ "currency": "EUR", "pump_total": total }),
        );
        if !rate.is_null() {
            body["fx_rate"] = rate;
        }
        body
    };
    // F1: the same currency is always 1, even with a typed rate.
    let body = with(
        stop(8, json!(null)),
        &json!({ "currency": "CHF", "fx_rate": "0.95" }),
    );
    let same = s.created(&body).await;
    assert_eq!(
        (&same["fx_rate"], &same["fx_source"]),
        (&json!("1"), &json!("same"))
    );
    // F2 with a typed rate, F8, F9.
    for (rate, total, expected) in [
        ("0.9412", "60.00", "56.47"),
        ("0.95", "60.00", "57.00"),
        ("0.125", "1.00", "0.13"),
    ] {
        let stop = s.created(&foreign(json!(rate), total)).await;
        assert_eq!(stop["paid_total_vehicle"], expected);
        assert_eq!(stop["fx_rate"], rate);
        assert_eq!(stop["fx_source"], "manual");
        assert_eq!(stop["fx_rate_date"], Value::Null);
        assert_eq!(stop["paid_total"], total);
    }
    // The converted amount has the decimals of the vehicle's currency.
    let yen = seed_vehicle(&s.pool, s.owner, "JPY").await;
    let reply = s
        .post(yen, &foreign(json!("162.35"), "60.01"))
        .send(&s.app)
        .await;
    reply.assert(StatusCode::CREATED);
    assert_eq!(reply.json["paid_total_vehicle"], "9743");
    // F7: no rate known, so it must be typed.
    let reply = s.create(&foreign(Value::Null, "60.00")).await;
    assert_eq!(field_codes(&reply), one("fx_rate", "fx_rate_required"));
    for (rate, code) in [
        ("0", "not_positive"),
        ("-1", "not_positive"),
        ("0.123456789", "too_many_decimals"),
        ("10000000000", "too_large"),
        ("1,5", "invalid"),
        // In range itself, but not the amount it gives.
        ("0.00000001", "not_positive"),
        ("9999999999", "too_large"),
    ] {
        let reply = s.create(&foreign(json!(rate), "60.00")).await;
        assert_eq!(field_codes(&reply), one("fx_rate", code), "{rate}");
    }
}

/// The rate is fixed when the stop is saved; an edit changes it only when
/// another one is typed or the currency changes.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_edit_keeps_the_exchange_rate(pool: PgPool) {
    let s = setup(pool).await;
    let body = with(
        stop(8, json!(null)),
        &json!({ "currency": "EUR", "fx_rate": "0.95" }),
    );
    let stop = s.created(&body).await;
    // As if the server had found the rate (step 13).
    sqlx::query("UPDATE fuel_stops SET fx_source = 'ecb', fx_rate_date = '2026-03-06'")
        .execute(&s.pool)
        .await
        .unwrap();
    // Another amount and an earlier day: same rate, new amount in CHF.
    let body = with(
        edit_of(&stop),
        &json!({ "pump_total": "100", "occurred_at": "2026-03-01T08:00:00+01:00" }),
    );
    let reply = s.put(&stop["id"], &body).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["paid_total_vehicle"], "95.00");
    assert_eq!(reply.json["fx_source"], "ecb");
    assert_eq!(reply.json["fx_rate_date"], "2026-03-06");
    // Another currency needs its own rate.
    let body = with(edit_of(&reply.json), &json!({ "currency": "USD" }));
    let refused = s.put(&stop["id"], &body).await;
    assert_eq!(field_codes(&refused), one("fx_rate", "fx_rate_required"));
    // A typed one replaces the ECB rate.
    let body = with(edit_of(&reply.json), &json!({ "fx_rate": "0.90" }));
    let reply = s.put(&stop["id"], &body).await;
    assert_eq!(reply.json["paid_total_vehicle"], "90.00");
    assert_eq!(reply.json["fx_source"], "manual");
    assert_eq!(reply.json["fx_rate_date"], Value::Null);
    // Back to the vehicle's currency.
    let body = with(edit_of(&reply.json), &json!({ "currency": "CHF" }));
    let reply = s.put(&stop["id"], &body).await;
    assert_eq!(reply.json["fx_source"], "same");
    assert_eq!(reply.json["paid_total_vehicle"], "100.00");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn fields_are_checked_and_reported_together(pool: PgPool) {
    let s = setup(pool).await;
    let reply = s
        .create(&json!({
            "occurred_at": "yesterday", "volume_l": "x", "price_entry": "unit",
            "pump_total": "80", "coupon_per_l": "0.12345", "paid_entry": "typed",
            "currency": "XXX", "fx_rate": "1e3", "station_name": "x".repeat(101),
            "fuel_type": "diesel", "fuel_type_other": "E85", "station_lat": "91", "tags": ["x".repeat(31)], "note": "a\u{202e}b"
        }))
        .await;
    let expected: BTreeSet<(String, String)> = [
        ("occurred_at", "invalid"),
        ("odometer_km", "required"),
        ("volume_l", "invalid"),
        ("pump_total", "not_allowed"),
        ("pump_price_per_l", "required"),
        ("coupon_per_l", "too_many_decimals"),
        ("paid_total", "required"),
        ("currency", "unknown_currency"),
        ("fx_rate", "invalid"),
        ("fuel_type_other", "not_allowed"),
        ("station_name", "too_long"),
        ("station_lat", "out_of_range"),
        ("station_lon", "required"),
        ("tags", "too_long"),
        ("note", "invalid"),
    ]
    .into_iter()
    .map(|(field, code)| (field.to_owned(), code.to_owned()))
    .collect();
    assert_eq!(field_codes(&reply), expected);

    let tomorrow = time::OffsetDateTime::now_utc() + time::Duration::hours(25);
    let tomorrow = tomorrow
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    for (changes, field, code) in [
        (json!({ "id": Uuid::nil() }), "id", "invalid"),
        (
            json!({ "id": Uuid::from_u128(4 << 76 | 2 << 62) }),
            "id",
            "invalid",
        ),
        (
            json!({ "occurred_at": tomorrow }),
            "occurred_at",
            "out_of_range",
        ),
        (
            json!({ "odometer_km": "-1" }),
            "odometer_km",
            "out_of_range",
        ),
        (
            json!({ "odometer_km": "10000000" }),
            "odometer_km",
            "out_of_range",
        ),
        (
            json!({ "odometer_km": "1.25" }),
            "odometer_km",
            "too_many_decimals",
        ),
        (json!({ "paid_total": "80" }), "paid_total", "not_allowed"),
        // Without a fuel type of its own the stop has the vehicle's.
        (
            json!({ "fuel_type_other": "E85" }),
            "fuel_type_other",
            "not_allowed",
        ),
        (
            json!({ "fuel_type": "other", "fuel_type_other": "x".repeat(51) }),
            "fuel_type_other",
            "too_long",
        ),
        (
            json!({ "fuel_type": "other", "fuel_type_other": "E\u{202e}85" }),
            "fuel_type_other",
            "invalid",
        ),
        (
            json!({ "station_lat": "1", "station_lon": "180.1" }),
            "station_lon",
            "out_of_range",
        ),
        (
            json!({ "station_lat": "1.1234567", "station_lon": "1" }),
            "station_lat",
            "too_many_decimals",
        ),
    ] {
        let reply = s.create(&with(stop(8, json!(null)), &changes)).await;
        assert_eq!(field_codes(&reply), one(field, code), "{changes}");
    }
    // A float, an unknown enum value or an unknown field (a derived value,
    // too): the whole body.
    for changes in [
        json!({ "volume_l": 40.5 }),
        json!({ "price_entry": "both" }),
        json!({ "fuel_type": "electric" }),
        json!({ "paid_total_vehicle": "80" }),
    ] {
        let reply = s.create(&with(stop(8, json!(null)), &changes)).await;
        assert_eq!(field_codes(&reply), one("body", "invalid"), "{changes}");
    }
    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM fuel_stops")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(stored, 0);
}

/// Creating with a client ID: a repeat answers the stop, everything else has
/// a defined answer that tells nothing about other people's stops.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_create_can_be_repeated(pool: PgPool) {
    let s = setup(pool).await;
    let member = user(&s.pool, "member").await;
    seed_member(&s.pool, s.vehicle, member, "member").await;
    let strangers = user(&s.pool, "stranger").await;
    let strangers_vehicle = seed_vehicle(&s.pool, strangers, "CHF").await;
    let other_vehicle = seed_vehicle(&s.pool, s.owner, "CHF").await;
    let member_token = login(&s.app, "member", PASSWORD).await;
    let stranger_token = login(&s.app, "stranger", PASSWORD).await;

    let body = with(
        stop(8, json!("10000")),
        &json!({ "id": Uuid::now_v7(), "note": "secret", "fuel_type": "other", "fuel_type_other": "E85" }),
    );
    let first = s.created(&body).await;
    // The same request, also written differently, is a repeat.
    let same = with(
        body.clone(),
        &json!({ "volume_l": "40.00", "pump_total": "80", "is_full": true, "currency": "CHF",
                 "tags": [], "note": " secret ", "fuel_type_other": " E85" }),
    );
    for repeat in [&body, &same] {
        let reply = s.create(repeat).await;
        reply.assert(StatusCode::OK);
        assert_eq!(reply.json, first);
    }

    // Another body: the user's own stop exists.
    for change in [
        json!({ "volume_l": "41" }),
        json!({ "occurred_at": "2026-03-08T07:00:00+00:00" }),
        json!({ "note": "other" }),
        json!({ "fuel_type_other": "E10" }),
        json!({ "fuel_type_other": null }),
        json!({ "odometer_km": null }),
    ] {
        let reply = s.create(&with(body.clone(), &change)).await;
        reply.assert(StatusCode::CONFLICT);
        assert_eq!(reply.code(), "stop_exists", "{change}");
    }

    // Another vehicle or another user, whatever the body: taken, and no more.
    let mut answers = Vec::new();
    answers.push(s.post(other_vehicle, &body).send(&s.app).await);
    answers.push(
        call(Method::POST, &stops(s.vehicle))
            .token(&member_token)
            .json(&body)
            .send(&s.app)
            .await,
    );
    let foreign = |changes: Value| {
        call(Method::POST, &stops(strangers_vehicle))
            .token(&stranger_token)
            .json(&with(body.clone(), &changes))
    };
    answers.push(foreign(json!({})).send(&s.app).await);
    answers.push(foreign(json!({ "volume_l": "1" })).send(&s.app).await);

    // Edited by someone since: the original request is still a repeat and
    // gets the stop as it is now.
    let edit = with(edit_of(&first), &json!({ "volume_l": "42" }));
    s.put(&first["id"], &edit).await.assert(StatusCode::OK);
    let reply = s.create(&body).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["volume_l"], "42");
    assert_eq!(reply.json["version"], 2);

    // Deleted since: the creator is told so, the others see no difference.
    s.delete(&first["id"]).await.assert(StatusCode::NO_CONTENT);
    for repeat in [&body, &with(body.clone(), &json!({ "volume_l": "41" }))] {
        let reply = s.create(repeat).await;
        reply.assert(StatusCode::CONFLICT);
        assert_eq!(reply.code(), "stop_deleted");
    }
    answers.push(foreign(json!({})).send(&s.app).await);
    for reply in &answers {
        assert_eq!(
            reply.json,
            json!({ "type": "about:blank", "title": "Conflict", "status": 409, "code": "id_taken" })
        );
    }

    let (rows, created): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM fuel_stops),
                (SELECT count(*) FROM audit_log WHERE action = 'fuel_stop_created')",
    )
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!((rows, created), (1, 1));
}

/// A repeat succeeds even when newer stops would refuse the request today.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_repeat_is_not_checked_against_newer_stops(pool: PgPool) {
    let s = setup(pool).await;
    let body = with(stop(8, json!("10000")), &json!({ "id": Uuid::now_v7() }));
    let first = s.created(&body).await;
    let edit = with(edit_of(&first), &json!({ "odometer_km": "9000" }));
    s.put(&first["id"], &edit).await.assert(StatusCode::OK);
    s.created(&stop(9, json!("9500"))).await;
    let reply = s.create(&body).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["odometer_km"], "9000");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_same_create_at_the_same_time_stores_one_stop(pool: PgPool) {
    let s = setup(pool).await;
    let body = with(stop(8, json!("10000")), &json!({ "id": Uuid::now_v7() }));
    let calls = (0..6).map(|_| s.post(s.vehicle, &body)).collect();
    let replies = burst(&s.app, calls).await;
    assert_eq!(count(&replies, StatusCode::CREATED), 1);
    assert_eq!(count(&replies, StatusCode::OK), 5);

    // The same ID on two vehicles at once: the vehicles have different locks, the
    // primary key decides.
    for _ in 0..5 {
        let a = seed_vehicle(&s.pool, s.owner, "CHF").await;
        let b = seed_vehicle(&s.pool, s.owner, "CHF").await;
        let body = with(stop(8, json!("10000")), &json!({ "id": Uuid::now_v7() }));
        let replies = burst(&s.app, vec![s.post(a, &body), s.post(b, &body)]).await;
        assert_eq!(count(&replies, StatusCode::CREATED), 1);
        let refused = replies
            .iter()
            .find(|r| r.status == StatusCode::CONFLICT)
            .unwrap();
        assert_eq!(refused.code(), "id_taken");
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_edit_needs_the_current_version(pool: PgPool) {
    let s = setup(pool).await;
    let stop = s
        .created(&with(
            stop(8, json!("10000")),
            &json!({ "note": "private" }),
        ))
        .await;
    let edit = with(
        edit_of(&stop),
        &json!({ "volume_l": "41", "station_name": "North", "note": null,
                 "fuel_type": "other", "fuel_type_other": "HVO100" }),
    );
    let reply = s.put(&stop["id"], &edit).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["version"], 2);
    assert_eq!(reply.json["volume_l"], "41");
    assert_eq!(reply.json["pump_price_per_l"], "1.951");
    assert_eq!(reply.json["note"], Value::Null);
    let now = reply.json;

    // Someone who read version 1 gets the stop as it is now.
    let stale = with(edit_of(&stop), &json!({ "volume_l": "10" }));
    let reply = s.put(&stop["id"], &stale).await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "version_conflict");
    assert_eq!(reply.json["current"], now);
    // Two edits of the same version at once: one wins.
    let calls = ["42", "43"]
        .iter()
        .map(|volume| {
            call(Method::PUT, &s.path(&stop["id"]))
                .token(&s.token)
                .json(&with(edit_of(&now), &json!({ "volume_l": volume })))
        })
        .collect();
    let replies = burst(&s.app, calls).await;
    assert_eq!(count(&replies, StatusCode::OK), 1);
    assert_eq!(count(&replies, StatusCode::CONFLICT), 1);

    // The audit log has IDs and field names, never contents.
    let entries: Vec<(String, String, Uuid, Value)> = sqlx::query_as(
        "SELECT action, target_type, target_id, detail FROM audit_log
         WHERE action LIKE 'fuel_stop%' ORDER BY id LIMIT 2",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap();
    let id: Uuid = stop["id"].as_str().unwrap().parse().unwrap();
    assert_eq!(
        entries,
        [
            (
                "fuel_stop_created".to_owned(),
                "fuel_stop".to_owned(),
                id,
                json!({ "vehicle_id": s.vehicle })
            ),
            (
                "fuel_stop_updated".to_owned(),
                "fuel_stop".to_owned(),
                id,
                json!({
                    "vehicle_id": s.vehicle,
                    "fields": ["volume_l", "pump_price_per_l", "fuel_type", "fuel_type_other",
                               "station_name", "note"]
                })
            ),
        ]
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_deleted_stop_is_gone_until_restored(pool: PgPool) {
    let s = setup(pool).await;
    let stop = s.created(&stop(8, json!("10000"))).await;
    let id = &stop["id"];
    s.delete(id).await.assert(StatusCode::NO_CONTENT);
    s.get(id).await.assert(StatusCode::NOT_FOUND);
    s.put(id, &edit_of(&stop))
        .await
        .assert(StatusCode::NOT_FOUND);
    s.delete(id).await.assert(StatusCode::NOT_FOUND);
    let list = get_as(&stops(s.vehicle), &s.token).send(&s.app).await;
    assert_eq!(list.json["stops"], json!([]));
    assert_eq!(list.json["next_cursor"], Value::Null);
    assert_eq!(list.json["matching"]["stop_count"], 0);

    let restored = s.restore(id).await;
    restored.assert(StatusCode::OK);
    assert_eq!(restored.json["version"], 3);
    assert_eq!(restored.json["odometer_km"], "10000");
    // Again: nothing to do.
    let again = s.restore(id).await;
    again.assert(StatusCode::OK);
    assert_eq!(again.json, restored.json);
    s.restore(&json!(Uuid::now_v7()))
        .await
        .assert(StatusCode::NOT_FOUND);
    let actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit_log WHERE action LIKE 'fuel_stop%' ORDER BY id",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap();
    assert_eq!(
        actions,
        [
            "fuel_stop_created",
            "fuel_stop_deleted",
            "fuel_stop_restored"
        ]
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_odometer_fits_between_its_neighbours(pool: PgPool) {
    let s = setup(pool).await;
    let first = s.created(&stop(1, json!("10000"))).await;
    s.created(&stop(3, json!(null))).await;
    let last = s.created(&stop(9, json!("11000"))).await;
    let neighbour = |stop: &Value| {
        json!({
            "id": stop["id"], "occurred_at": stop["occurred_at"], "odometer_km": stop["odometer_km"]
        })
    };
    for km in ["9999.9", "11000.1"] {
        let reply = s.create(&stop(5, json!(km))).await;
        reply.assert(StatusCode::CONFLICT);
        assert_eq!(reply.code(), "odometer_out_of_order");
        assert_eq!(
            reply.json["neighbours"],
            json!({ "previous": neighbour(&first), "next": neighbour(&last) })
        );
    }
    let reply = s.create(&stop(10, json!("10999"))).await;
    assert_eq!(
        reply.json["neighbours"],
        json!({ "previous": neighbour(&last), "next": null })
    );
    // Equal readings and an unknown one are fine.
    let middle = s.created(&stop(5, json!("10000"))).await;
    s.created(&stop(6, json!("11000"))).await;
    s.created(&stop(7, json!(null))).await;

    // An edit is checked too: a wrong reading, or a day past a neighbour.
    for changes in [
        json!({ "odometer_km": "9000" }),
        json!({ "occurred_at": "2026-03-10T08:00:00+01:00" }),
    ] {
        let reply = s
            .put(&middle["id"], &with(edit_of(&middle), &changes))
            .await;
        reply.assert(StatusCode::CONFLICT);
        assert_eq!(reply.code(), "odometer_out_of_order", "{changes}");
    }
    assert_eq!(s.get(&middle["id"]).await.json, middle, "unchanged");
}

/// A stop added while another one was deleted can stand in its way.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_restore_checks_the_odometer_order(pool: PgPool) {
    let s = setup(pool).await;
    s.created(&stop(1, json!("10000"))).await;
    let deleted = s.created(&stop(5, json!("10500"))).await;
    s.delete(&deleted["id"])
        .await
        .assert(StatusCode::NO_CONTENT);
    let newer = s.created(&stop(6, json!("10400"))).await;
    let reply = s.restore(&deleted["id"]).await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "odometer_out_of_order");
    assert_eq!(reply.json["neighbours"]["next"]["id"], newer["id"]);
    s.get(&deleted["id"]).await.assert(StatusCode::NOT_FOUND);
    // With the other stop out of the way it works.
    s.delete(&newer["id"]).await.assert(StatusCode::NO_CONTENT);
    s.restore(&deleted["id"]).await.assert(StatusCode::OK);
}

fn mark(next: &Value) -> String {
    format!(
        "on_gap=mark&next_stop={}&next_version={}",
        next["id"].as_str().unwrap(),
        next["version"]
    )
}

/// Three full stops: 40 L over 500 km each.
async fn three_stops(s: &Setup) -> [Value; 3] {
    [
        s.created(&stop(1, json!("10000"))).await,
        s.created(&stop(5, json!("10500"))).await,
        s.created(&stop(9, json!("11000"))).await,
    ]
}

/// A deletion that would distort the consumption asks first, then deletes and marks together;
/// the restore takes both back.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_deletion_with_a_gap_asks_and_marks(pool: PgPool) {
    let s = setup(pool).await;
    let [_, middle, last] = three_stops(&s).await;
    let id = &middle["id"];

    let reply = s.delete_with(id, "on_gap=ask").await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "consumption_gap");
    let next = json!({ "id": last["id"], "version": 1, "local_date": "2026-03-09" });
    assert_eq!(reply.json["next_stop"], next);
    assert_eq!(s.get(id).await.json, middle, "nothing happened yet");
    assert_eq!(s.get(&last["id"]).await.json, last);

    s.delete_with(id, &mark(&next))
        .await
        .assert(StatusCode::NO_CONTENT);
    s.get(id).await.assert(StatusCode::NOT_FOUND);
    let marked = s.get(&last["id"]).await.json;
    assert_eq!(marked["missed_previous"], true);
    assert_eq!(marked["version"], 2);
    assert_eq!(marked["consumption"]["state"], "void");
    // Sent again after a lost answer: gone, as for every deletion.
    s.delete_with(id, &mark(&next))
        .await
        .assert(StatusCode::NOT_FOUND);

    s.restore(id).await.assert(StatusCode::OK);
    let back = s.get(&last["id"]).await.json;
    assert_eq!(back["missed_previous"], false);
    assert_eq!(back["version"], 3);
    assert_eq!(back["consumption"], last["consumption"]);

    let entries: Vec<(String, Uuid, Value)> = sqlx::query_as(
        "SELECT action, target_id::uuid, detail FROM audit_log
         WHERE action LIKE 'fuel_stop%' AND action <> 'fuel_stop_created' ORDER BY id",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap();
    let uuid = |stop: &Value| stop["id"].as_str().unwrap().parse::<Uuid>().unwrap();
    let plain = json!({ "vehicle_id": s.vehicle });
    let field = json!({ "vehicle_id": s.vehicle, "fields": ["missed_previous"] });
    assert_eq!(
        entries,
        [
            ("fuel_stop_deleted".into(), uuid(&middle), plain.clone()),
            ("fuel_stop_updated".into(), uuid(&last), field.clone()),
            ("fuel_stop_restored".into(), uuid(&middle), plain),
            ("fuel_stop_updated".into(), uuid(&last), field),
        ]
    );
}

/// Without a gap `ask` deletes at once; without `on_gap` everything is as before.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_deletion_without_a_question(pool: PgPool) {
    let s = setup(pool).await;
    let [first, middle, last] = three_stops(&s).await;
    for id in [&first["id"], &last["id"]] {
        s.delete_with(id, "on_gap=ask")
            .await
            .assert(StatusCode::NO_CONTENT);
        s.restore(id).await.assert(StatusCode::OK);
    }
    s.delete(&middle["id"]).await.assert(StatusCode::NO_CONTENT);
    let now = s.get(&last["id"]).await.json;
    assert_eq!(now["missed_previous"], false);
    assert_eq!(now["consumption"]["l_per_100km"], "4.00");

    let codes = |fields: &[(&str, &str)]| -> BTreeSet<(String, String)> {
        fields
            .iter()
            .map(|(field, code)| ((*field).to_owned(), (*code).to_owned()))
            .collect()
    };
    for (query, expected) in [
        ("on_gap=other", codes(&[("on_gap", "invalid")])),
        (
            "on_gap=mark",
            codes(&[("next_stop", "required"), ("next_version", "required")]),
        ),
        (
            "on_gap=ask&next_version=1",
            codes(&[("next_version", "not_allowed")]),
        ),
    ] {
        let reply = s.delete_with(&first["id"], query).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(field_codes(&reply), expected, "{query}");
    }
    s.get(&first["id"]).await.assert(StatusCode::OK);
}

/// The next stop is not the one the user was asked about any more: both or neither.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_mark_needs_the_stop_as_it_is_now(pool: PgPool) {
    let s = setup(pool).await;
    let [_, middle, last] = three_stops(&s).await;
    let id = &middle["id"];
    let asked = s.delete_with(id, "on_gap=ask").await.json["next_stop"].clone();

    // Changed since.
    let edit = with(edit_of(&last), &json!({ "note": "changed" }));
    let edited = s.put(&last["id"], &edit).await.json;
    let reply = s.delete_with(id, &mark(&asked)).await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "consumption_gap");
    assert_eq!(reply.json["next_stop"]["version"], 2);
    // Another stop is the next one now.
    let between = s.created(&stop(7, json!("10700"))).await;
    let reply = s
        .delete_with(id, &mark(&reply.json["next_stop"].clone()))
        .await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.json["next_stop"]["id"], between["id"]);
    s.get(id).await.assert(StatusCode::OK);
    let now = s.get(&last["id"]).await.json;
    assert_eq!(now["version"], 2, "not marked");

    // Marked by hand meanwhile: no gap is left, so the stop is only deleted, and the
    // restore leaves that mark alone.
    s.delete(&between["id"])
        .await
        .assert(StatusCode::NO_CONTENT);
    let edit = with(edit_of(&edited), &json!({ "missed_previous": true }));
    s.put(&last["id"], &edit).await.assert(StatusCode::OK);
    s.delete_with(id, &mark(&asked))
        .await
        .assert(StatusCode::NO_CONTENT);
    s.restore(id).await.assert(StatusCode::OK);
    let now = s.get(&last["id"]).await.json;
    assert_eq!(now["missed_previous"], true);
    assert_eq!(now["version"], 3);
}

/// The marked stop was changed after the deletion: its mark belongs to the user now.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_restore_keeps_a_mark_changed_since(pool: PgPool) {
    let s = setup(pool).await;
    let [_, middle, last] = three_stops(&s).await;
    let id = &middle["id"];
    let next = s.delete_with(id, "on_gap=ask").await.json["next_stop"].clone();
    s.delete_with(id, &mark(&next))
        .await
        .assert(StatusCode::NO_CONTENT);

    // A refused restore changes nothing, the mark included.
    let blocker = s.created(&stop(6, json!("10400"))).await;
    s.restore(id).await.assert(StatusCode::CONFLICT);
    let marked = s.get(&last["id"]).await.json;
    assert_eq!(marked["missed_previous"], true);
    assert_eq!(marked["version"], 2);
    s.delete(&blocker["id"])
        .await
        .assert(StatusCode::NO_CONTENT);

    let edit = with(edit_of(&marked), &json!({ "note": "changed" }));
    s.put(&last["id"], &edit).await.assert(StatusCode::OK);
    s.restore(id).await.assert(StatusCode::OK);
    let now = s.get(&last["id"]).await.json;
    assert_eq!(now["missed_previous"], true);
    assert_eq!(now["version"], 3);
}

/// Two creates that are fine one by one but not together.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn concurrent_creates_keep_the_odometer_order(pool: PgPool) {
    let s = setup(pool).await;
    for _ in 0..10 {
        let vehicle = seed_vehicle(&s.pool, s.owner, "CHF").await;
        let calls = vec![
            s.post(vehicle, &stop(5, json!("10500"))),
            s.post(vehicle, &stop(6, json!("10400"))),
        ];
        let replies = burst(&s.app, calls).await;
        assert_eq!(count(&replies, StatusCode::CREATED), 1);
        let refused = replies
            .iter()
            .find(|r| r.status == StatusCode::CONFLICT)
            .unwrap();
        assert_eq!(refused.code(), "odometer_out_of_order");
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_list_is_paged_newest_first(pool: PgPool) {
    let s = setup(pool).await;
    // 120 stops, two at every instant (told apart by odometer, then ID), and
    // one of another vehicle.
    sqlx::query(
        "INSERT INTO fuel_stops (vehicle_id, occurred_at, local_date, utc_offset_minutes, odometer_km,
             volume_l, price_entry, pump_total, pump_price_per_l, paid_total, currency, fx_rate,
             fx_source, paid_total_vehicle)
         SELECT $1, t.at, (t.at AT TIME ZONE 'UTC')::date, 0,
                CASE WHEN n % 7 = 0 THEN NULL ELSE 10000 + n * 100 END,
                40, 'total', 80, 2, 80, 'CHF', 1, 'same', 80
         FROM generate_series(1, 120) n,
              LATERAL (SELECT TIMESTAMPTZ '2025-01-01T00:00Z' + (n / 2) * interval '1 day') t(at)",
    )
    .bind(s.vehicle)
    .execute(&s.pool)
    .await
    .unwrap();
    let other = seed_vehicle(&s.pool, s.owner, "CHF").await;
    let foreign = s.post(other, &stop(8, json!(null))).send(&s.app).await;
    let expected: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM fuel_stops WHERE vehicle_id = $1
         ORDER BY occurred_at DESC, odometer_km DESC NULLS FIRST, id DESC",
    )
    .bind(s.vehicle)
    .fetch_all(&s.pool)
    .await
    .unwrap();

    let mut got: Vec<Uuid> = Vec::new();
    let mut sizes = Vec::new();
    let mut path = stops(s.vehicle);
    loop {
        let page = get_as(&path, &s.token).send(&s.app).await;
        page.assert(StatusCode::OK);
        let rows = page.json["stops"].as_array().unwrap();
        sizes.push(rows.len());
        got.extend(
            rows.iter()
                .map(|r| r["id"].as_str().unwrap().parse::<Uuid>().unwrap()),
        );
        let Some(cursor) = page.json["next_cursor"].as_str() else {
            break;
        };
        path = format!("{}?before={cursor}", stops(s.vehicle));
        // The cursor's stop may be deleted before the next page is read.
        if sizes.len() == 1 {
            s.delete(&json!(cursor))
                .await
                .assert(StatusCode::NO_CONTENT);
        }
    }
    assert_eq!(sizes, [50, 50, 20]);
    assert_eq!(got, expected);

    // No such stop on this vehicle: also for one that exists on another.
    for cursor in [
        "nope".to_owned(),
        Uuid::now_v7().to_string(),
        id_of(&foreign).to_string(),
    ] {
        let reply = get_as(&format!("{}?before={cursor}", stops(s.vehicle)), &s.token)
            .send(&s.app)
            .await;
        assert_eq!(field_codes(&reply), one("before", "invalid"));
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn stop_ids_of_another_vehicle_are_not_found(pool: PgPool) {
    let s = setup(pool).await;
    let other = seed_vehicle(&s.pool, s.owner, "CHF").await;
    let stop = s.post(other, &stop(8, json!("10000"))).send(&s.app).await;
    stop.assert(StatusCode::CREATED);
    let id = &stop.json["id"];
    s.get(id).await.assert(StatusCode::NOT_FOUND);
    let edit = with(edit_of(&stop.json), &json!({ "volume_l": "1" }));
    s.put(id, &edit).await.assert(StatusCode::NOT_FOUND);
    s.delete(id).await.assert(StatusCode::NOT_FOUND);
    s.restore(id).await.assert(StatusCode::NOT_FOUND);
    // Deleted on its own vehicle: still not restorable from this one.
    call(
        Method::DELETE,
        &format!("{}/{}", stops(other), id_of(&stop)),
    )
    .token(&s.token)
    .send(&s.app)
    .await
    .assert(StatusCode::NO_CONTENT);
    s.restore(id).await.assert(StatusCode::NOT_FOUND);
    let (deleted, volume): (bool, Decimal) =
        sqlx::query_as("SELECT deleted_at IS NOT NULL, volume_l FROM fuel_stops")
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert!(deleted);
    assert_eq!(volume, Decimal::from(40));
}

/// Section 7: members add, edit and delete stops, also those of others.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn members_change_the_stops_of_others(pool: PgPool) {
    let mut s = setup(pool).await;
    let member = user(&s.pool, "member").await;
    seed_member(&s.pool, s.vehicle, member, "member").await;
    let owners = s.created(&stop(8, json!("10000"))).await;
    s.token = login(&s.app, "member", PASSWORD).await;
    let edit = with(edit_of(&owners), &json!({ "volume_l": "41" }));
    s.put(&owners["id"], &edit).await.assert(StatusCode::OK);
    s.delete(&owners["id"]).await.assert(StatusCode::NO_CONTENT);
    s.restore(&owners["id"]).await.assert(StatusCode::OK);
    let (created, updated): (Uuid, Uuid) =
        sqlx::query_as("SELECT created_by, updated_by FROM fuel_stops")
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!((created, updated), (s.owner, member));

    // A member who becomes read-only, or is removed, changes nothing more;
    // the stops stay.
    sqlx::query("UPDATE vehicle_members SET role = 'read_only'")
        .execute(&s.pool)
        .await
        .unwrap();
    s.delete(&owners["id"]).await.assert(StatusCode::FORBIDDEN);
    let ask = s.delete_with(&owners["id"], "on_gap=ask").await;
    ask.assert(StatusCode::FORBIDDEN);
    s.get(&owners["id"]).await.assert(StatusCode::OK);
    sqlx::query("DELETE FROM vehicle_members")
        .execute(&s.pool)
        .await
        .unwrap();
    s.get(&owners["id"]).await.assert(StatusCode::NOT_FOUND);
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(member)
        .execute(&s.pool)
        .await
        .unwrap();
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM fuel_stops WHERE updated_by IS NULL")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(left, 1);
}

/// Stored rates point to the vehicle's currency: with stops it is locked, also
/// while they are deleted but can still be restored.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_currency_is_locked_while_the_vehicle_has_stops(pool: PgPool) {
    let s = setup(pool).await;
    let stop = s.created(&stop(8, json!("10000"))).await;
    let reply = s.set_currency(1, "EUR").await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "currency_locked");
    s.set_currency(1, "CHF").await.assert(StatusCode::OK);

    s.delete(&stop["id"]).await.assert(StatusCode::NO_CONTENT);
    let reply = s.set_currency(1, "EUR").await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "currency_locked");

    // Gone for good (tests/server/purge.rs has the job itself): free again.
    sqlx::query("DELETE FROM fuel_stops")
        .execute(&s.pool)
        .await
        .unwrap();
    s.set_currency(1, "EUR").await.assert(StatusCode::OK);
}

/// A stop in CHF and a change of the vehicle from CHF to EUR at the same time:
/// whoever comes second is refused (the stop then needs an exchange rate).
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_concurrent_stop_and_currency_change_exclude_each_other(pool: PgPool) {
    let s = setup(pool).await;
    let body = with(stop(8, json!("10000")), &json!({ "currency": "CHF" }));
    for round in 0..20 {
        let vehicle = seed_vehicle(&s.pool, s.owner, "CHF").await;
        let mut calls = vec![s.post(vehicle, &body), s.currency_call(vehicle, 1, "EUR")];
        if round % 2 == 1 {
            calls.reverse();
        }
        let mut replies = burst(&s.app, calls).await;
        if round % 2 == 1 {
            replies.reverse();
        }
        let (stop, change) = (&replies[0], &replies[1]);
        if stop.status == StatusCode::CREATED {
            change.assert(StatusCode::CONFLICT);
            assert_eq!(change.code(), "currency_locked");
        } else {
            assert_eq!(field_codes(stop), one("fx_rate", "fx_rate_required"));
            change.assert(StatusCode::OK);
        }
    }
    let wrong: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM fuel_stops s JOIN vehicles c ON c.id = s.vehicle_id
         WHERE s.fx_source = 'same' AND s.currency <> c.currency",
    )
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(wrong, 0);
}

/// The same, with the order fixed: the change waits for a stop that is being
/// saved and then sees it.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_currency_change_waits_for_a_stop_being_saved(pool: PgPool) {
    let s = setup(pool).await;
    // What a create does: lock the vehicle, insert, commit.
    let mut saving = s.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM vehicles WHERE id = $1 FOR UPDATE")
        .bind(s.vehicle)
        .execute(&mut *saving)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO fuel_stops (vehicle_id, occurred_at, local_date, utc_offset_minutes, volume_l,
             price_entry, pump_total, pump_price_per_l, paid_total, currency, fx_rate, fx_source,
             paid_total_vehicle)
         VALUES ($1, '2026-03-08T08:00Z', '2026-03-08', 0, 40, 'total', 80, 2, 80, 'CHF', 1,
                 'same', 80)",
    )
    .bind(s.vehicle)
    .execute(&mut *saving)
    .await
    .unwrap();
    let app = s.app.clone();
    let change = s.currency_call(s.vehicle, 1, "EUR");
    let change = tokio::spawn(async move { change.send(&app).await });
    // Until PostgreSQL reports it waiting for the lock (or it wrongly got through).
    for _ in 0..600 {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity
             WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(&s.pool)
        .await
        .unwrap();
        if waiting > 0 || change.is_finished() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(!change.is_finished(), "the change did not wait");
    saving.commit().await.unwrap();
    let reply = change.await.unwrap();
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "currency_locked");
}

/// Rounded up in cash, or a card fee: more paid than at the pump is stored as typed.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_amount_paid_may_be_above_the_total(pool: PgPool) {
    let s = setup(pool).await;
    s.created(&stop(1, json!("10000"))).await;
    let id = Uuid::now_v7();
    let body = with(
        stop(8, json!("10500")),
        &json!({ "id": id, "paid_entry": "typed", "paid_total": "81.50" }),
    );
    let reply = s.create(&body).await;
    reply.assert(StatusCode::CREATED);
    for (field, value) in [
        ("pump_total", "80.00"),
        ("pump_price_per_l", "2.000"),
        ("paid_total", "81.50"),
        ("paid_price_per_l", "2.038"),
        ("paid_total_vehicle", "81.50"),
    ] {
        assert_eq!(reply.json[field], value, "{field}");
    }
    // Litres and kilometres only: 40 L on 500 km.
    assert_eq!(reply.json["consumption"]["l_per_100km"], "8.00");
    let repeat = s.create(&body).await;
    repeat.assert(StatusCode::OK);
    assert_eq!(repeat.json, reply.json);

    // An edit of something else keeps it, and one can raise it.
    let edited = with(edit_of(&reply.json), &json!({ "note": "card fee" }));
    let reply = s.put(&json!(id), &edited).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["paid_total"], "81.50");
    let edited = with(edit_of(&reply.json), &json!({ "paid_total": "82" }));
    let reply = s.put(&json!(id), &edited).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["paid_total"], "82.00");

    // Money counts what was paid, price per litre the pump's.
    let path = format!("/api/v1/vehicles/{}/summary?today=2026-03-08", s.vehicle);
    let summary = get_as(&path, &s.token).send(&s.app).await;
    summary.assert(StatusCode::OK);
    assert_eq!(summary.json["last_30_days"]["paid_total"], "162.00");
    assert_eq!(summary.json["averages"]["cost_per_100km"], "16.40");
    for price in summary.json["recent_prices"].as_array().unwrap() {
        assert_eq!(price["price_per_l"], "2.000");
    }
}

/// Trip meters: an app of 0.6.1 does not know them and must neither delete them nor lose its
/// repeats.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn trip_meters_survive_an_app_that_does_not_know_them(pool: PgPool) {
    let s = setup(pool).await;
    let body = with(
        stop(8, json!("10000")),
        &json!({ "id": Uuid::now_v7(), "trip_a_km": "661.6", "trip_b_km": "1323.9" }),
    );
    let first = s.created(&body).await;
    let same = with(body.clone(), &json!({ "trip_a_km": "661.60" }));
    s.create(&same).await.assert(StatusCode::OK);
    for other in ["661.7", "0"] {
        let reply = s
            .create(&with(body.clone(), &json!({ "trip_a_km": other })))
            .await;
        assert_eq!(reply.code(), "stop_exists");
    }

    // An edit without the fields: they stay. `null` empties one and says nothing of the other.
    let mut old = with(edit_of(&first), &json!({ "note": "from 0.6.1" }));
    for field in ["trip_a_km", "trip_b_km"] {
        old.as_object_mut().unwrap().remove(field);
    }
    let reply = s.put(&first["id"], &old).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["note"], "from 0.6.1");
    assert_eq!(reply.json["trip_a_km"], "661.6");
    let emptied = with(old, &json!({ "version": 2, "trip_a_km": null }));
    let reply = s.put(&first["id"], &emptied).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["trip_a_km"], Value::Null);
    assert_eq!(reply.json["trip_b_km"], "1323.9");
    let changed: Value = sqlx::query_scalar::<_, String>(
        "SELECT detail::text FROM audit_log WHERE action = 'fuel_stop_updated' ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&s.pool)
    .await
    .unwrap()
    .parse()
    .unwrap();
    assert_eq!(changed["fields"], json!(["trip_a_km"]), "{changed}");

    // The hash 0.6.1 stored for this very request: without trips nothing new is in it.
    let plain = with(
        stop(9, json!("10500")),
        &json!({ "id": Uuid::now_v7(), "note": "n", "tags": ["a"] }),
    );
    let stored = s.created(&plain).await;
    let hash: String =
        sqlx::query_scalar("SELECT encode(create_hash, 'hex') FROM fuel_stops WHERE id = $1::uuid")
            .bind(stored["id"].as_str().unwrap())
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(
        hash,
        "304747448480dff43868b0eb4bd7bc1af30fd46a8956fadd7b03898afd726c29"
    );

    for (km, code) in [
        ("1000000", "out_of_range"),
        ("-1", "out_of_range"),
        ("1.25", "too_many_decimals"),
        ("x", "invalid"),
    ] {
        let reply = s
            .create(&with(
                stop(10, json!("11000")),
                &json!({ "trip_a_km": km, "trip_b_km": "999999.9" }),
            ))
            .await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(field_codes(&reply), one("trip_a_km", code));
    }
}

/// Free fuel (vectors P12): its litres count, nothing was paid. It gets a price and loses it again by an edit; in
/// another currency it needs a rate like any stop.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_stop_can_be_free(pool: PgPool) {
    let s = setup(pool).await;
    s.created(&stop(1, json!("10000"))).await;
    let free = with(stop(8, json!("10500")), &json!({ "pump_total": "0" }));
    let free = s.created(&free).await;
    for (field, value) in [
        ("pump_total", "0.00"),
        ("pump_price_per_l", "0.000"),
        ("paid_total", "0.00"),
        ("paid_price_per_l", "0.000"),
        ("paid_total_vehicle", "0.00"),
    ] {
        assert_eq!(free[field], value, "{field}");
    }
    assert_eq!(free["consumption"]["l_per_100km"], "8.00");
    let edited = with(edit_of(&free), &json!({ "pump_total": "60" }));
    let priced = s.put(&free["id"], &edited).await;
    priced.assert(StatusCode::OK);
    assert_eq!(priced.json["paid_total"], "60.00");
    let back = with(edit_of(&priced.json), &json!({ "pump_total": "0.00" }));
    let back = s.put(&free["id"], &back).await;
    assert_eq!(back.assert(StatusCode::OK).json["paid_total"], "0.00");

    // "Paid 0" says the same twice and is stored in one way, so it is also the same request.
    let id = json!({ "id": Uuid::now_v7(), "pump_total": "0" });
    let once = with(stop(9, json!(null)), &id);
    s.created(&once).await;
    let twice = with(once, &json!({ "paid_entry": "typed", "paid_total": "0" }));
    let reply = s.create(&twice).await;
    assert_eq!(
        reply.assert(StatusCode::OK).json["paid_entry"],
        "calculated"
    );
    let edited = with(
        edit_of(&reply.json),
        &json!({ "paid_entry": "typed", "paid_total": "0.00" }),
    );
    let edited = s.put(&reply.json["id"], &edited).await;
    edited.assert(StatusCode::OK);
    assert_eq!(edited.json, reply.json, "nothing changed");
    let paid = with(
        stop(9, json!(null)),
        &json!({ "pump_total": "0", "paid_entry": "typed", "paid_total": "5" }),
    );
    assert_eq!(
        field_codes(&s.create(&paid).await),
        one("paid_total", "not_allowed")
    );

    // What is wrong with a field that cannot be read, or is missing, is told once.
    let odd = json!({ "pump_total": "0", "coupon_per_l": "x", "paid_entry": "typed" });
    let reply = s.create(&with(stop(9, json!(null)), &odd)).await;
    assert_eq!(reply.json["errors"].as_array().unwrap().len(), 2);
    let expected = [("coupon_per_l", "invalid"), ("paid_total", "required")];
    let expected = expected.map(|(field, code)| (field.to_owned(), code.to_owned()));
    assert_eq!(field_codes(&reply), BTreeSet::from(expected));

    let abroad = json!({ "pump_total": "0", "currency": "EUR" });
    let abroad = with(stop(9, json!(null)), &abroad);
    let reply = s.create(&abroad).await;
    assert_eq!(field_codes(&reply), one("fx_rate", "fx_rate_required"));
    let abroad = s
        .created(&with(abroad, &json!({ "fx_rate": "0.95" })))
        .await;
    assert_eq!(abroad["paid_total_vehicle"], "0.00");
}

/// A voucher paid for all of it: the pump price stays one, and nothing was paid.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_voucher_can_pay_everything(pool: PgPool) {
    let s = setup(pool).await;
    s.created(&stop(1, json!("10000"))).await;
    let voucher = json!({ "paid_entry": "typed", "paid_total": "0" });
    let voucher = s.created(&with(stop(8, json!("10500")), &voucher)).await;
    assert_eq!(
        (
            &voucher["pump_total"],
            &voucher["paid_total"],
            &voucher["paid_total_vehicle"]
        ),
        (&json!("80.00"), &json!("0.00"), &json!("0.00"))
    );
    assert_eq!(voucher["paid_price_per_l"], "0.000");
    let path = format!("/api/v1/vehicles/{}", s.vehicle);
    let summary = get_as(&format!("{path}/summary?today=2026-03-08"), &s.token);
    let summary = summary.send(&s.app).await.json;
    assert_eq!(summary["averages"]["cost_per_100km"], "0.00");
    let prices = summary["recent_prices"].as_array().unwrap();
    assert_eq!(prices.len(), 2);
    assert_eq!(prices[1]["price_per_l"], "2.000");
    let csv = get_as(&format!("{path}/export.csv"), &s.token);
    let csv = String::from_utf8(csv.send(&s.app).await.body).unwrap();
    let line = csv.lines().last().unwrap();
    assert!(
        line.contains(",CHF,80.00,2.000,,0.00,total,typed,"),
        "{line}"
    );
}

/// The last line of defence: what the app must never write.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_database_refuses_impossible_stops(pool: PgPool) {
    let s = setup(pool).await;
    s.created(&with(
        stop(8, json!("10000")),
        &json!({ "tags": ["a"], "coupon_per_l": "0.05" }),
    ))
    .await;
    for change in [
        "local_date = local_date + 1",
        "utc_offset_minutes = 900",
        "odometer_km = -1",
        "trip_a_km = -1",
        "trip_b_km = -0.1",
        "volume_l = 0",
        "price_entry = 'both'",
        "paid_total = pump_total + 1", // calculated; a typed one may be above
        "coupon_per_l = NULL",
        "paid_entry = 'guessed'",
        "currency = 'chf'",
        "fx_rate = 2",
        "fx_source = 'ecb'",
        "fx_rate_date = local_date",
        "paid_total_vehicle = 0",
        "pump_total = 0",
        "pump_price_per_l = 0",
        "pump_total = -1, pump_price_per_l = -1",
        "paid_total = -1, paid_total_vehicle = -1, paid_entry = 'typed'",
        // Free, but with a coupon; free, but paid.
        "pump_total = 0, pump_price_per_l = 0, paid_total = 0, paid_total_vehicle = 0",
        "pump_total = 0, pump_price_per_l = 0, coupon_per_l = NULL, paid_entry = 'typed'",
        "pump_total = 0, pump_price_per_l = 0, coupon_per_l = NULL, paid_entry = 'typed', paid_total = 0,
             paid_total_vehicle = 0",
        // A voucher for all of it, but something was paid in the vehicle's currency.
        "paid_total = 0, paid_entry = 'typed'",
        "fuel_type = 'electric'",
        "fuel_type_other = 'E85'",
        "fuel_type = 'petrol', fuel_type_other = 'E85'",
        "fuel_type = 'other', fuel_type_other = ''",
        "fuel_type = 'other', fuel_type_other = repeat('x', 51)",
        "station_lat = 47",
        "station_name = ''",
        "tags = '{\"\"}'",
        "tags = '{\" a\"}'",
        "tags = ARRAY[NULL]::text[]",
        "tags = array_fill('a'::text, ARRAY[11])",
        "tags = '{{a,b}}'",
        "note = ''",
        "version = 0",
        "id = gen_random_uuid()",
        "create_hash = ''",
    ] {
        let error = sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE fuel_stops SET {change}"
        )))
        .execute(&s.pool)
        .await
        .expect_err(change);
        assert_eq!(
            error
                .as_database_error()
                .and_then(sqlx::error::DatabaseError::code)
                .as_deref(),
            Some("23514"),
            "{change}: {error}"
        );
    }
    // A voucher for all of it, and free fuel.
    for change in [
        "paid_total = 0, paid_total_vehicle = 0, paid_entry = 'typed'",
        "pump_total = 0, pump_price_per_l = 0, paid_entry = 'calculated', coupon_per_l = NULL",
    ] {
        let sql = format!("UPDATE fuel_stops SET {change}");
        let done = sqlx::query(sqlx::AssertSqlSafe(sql)).execute(&s.pool).await;
        assert_eq!(done.unwrap().rows_affected(), 1, "{change}");
    }
}

/// The station of the map a stop was taken over from: any name goes with it, and an app
/// that does not know the field keeps it as long as the place stays.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_stop_keeps_the_osm_id_of_its_station(pool: PgPool) {
    let s = setup(pool).await;
    let at = json!({ "station_name": "Village pump", "station_lat": "47.1", "station_lon": "8.1",
                     "station_osm_id": "node/123" });
    let mut now = s.created(&with(stop(8, json!("10000")), &at)).await;
    assert_eq!(now["station_osm_id"], "node/123");

    // What each edit sends besides the stop as it is, and the ID afterwards.
    for (changes, id) in [
        (json!({ "station_name": "Other name" }), json!("node/123")),
        (json!({ "station_lat": "47.100" }), json!("node/123")),
        (json!({ "station_lat": "47.2" }), Value::Null),
        (json!({ "station_osm_id": "way/9" }), json!("way/9")),
        (json!({ "station_name": null }), Value::Null),
        (
            json!({ "station_name": "A", "station_osm_id": "relation/7" }),
            json!("relation/7"),
        ),
        (json!({ "station_osm_id": null }), Value::Null),
    ] {
        let reply = s.put(&now["id"], &with(edit_of(&now), &changes)).await;
        reply.assert(StatusCode::OK);
        assert_eq!(reply.json["station_osm_id"], id, "{changes}");
        now = reply.json;
    }

    for (osm_id, code) in [
        ("123", "invalid"),
        ("node/", "invalid"),
        ("node/0", "invalid"),
        ("node/1'", "invalid"),
        ("area/1", "invalid"),
        ("node/1234567890123456789", "invalid"),
    ] {
        let body = with(
            stop(9, json!("10500")),
            &json!({ "station_name": "A", "station_osm_id": osm_id }),
        );
        let reply = s.post(s.vehicle, &body).send(&s.app).await;
        assert_eq!(field_codes(&reply), one("station_osm_id", code), "{osm_id}");
    }
    let body = with(
        stop(9, json!("10500")),
        &json!({ "station_osm_id": "node/1" }),
    );
    let reply = s.post(s.vehicle, &body).send(&s.app).await;
    assert_eq!(field_codes(&reply), one("station_osm_id", "not_allowed"));
}
