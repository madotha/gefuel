//! The four statistics behind the overview through the API. The rules (periods, buckets, the line, medians,
//! comparisons) have their tables in `calc/tests/stats.rs`; the roles and the archive are in the access matrix
//! (`vehicles.rs`). Here: what an answer holds for stops that went through the server. All data is made up.

use crate::common;

use axum::{
    Router,
    http::{Method, StatusCode},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use common::{NewUser, Reply, app, call, create_user, get_as, login};

const PASSWORD: &str = "correct horse battery";
const TODAY: &str = "2026-03-08";
const NAMES: [&str; 7] = [
    "consumption",
    "fuel-costs",
    "price",
    "stops",
    "distance",
    "savings",
    "stations",
];

struct Setup {
    pool: PgPool,
    app: Router,
    token: String,
    vehicle: Uuid,
}

/// An owner who is signed in, with one vehicle in CHF.
async fn setup(pool: PgPool) -> Setup {
    let owner = create_user(&pool, "owner", PASSWORD, NewUser::default()).await;
    let vehicle = sqlx::query_scalar(
        "INSERT INTO vehicles (owner_id, name, fuel_type, currency)
         VALUES ($1, 'Vehicle', 'petrol', 'CHF') RETURNING id",
    )
    .bind(owner)
    .fetch_one(&pool)
    .await
    .unwrap();
    let app = app(pool.clone());
    let token = login(&app, "owner", PASSWORD).await;
    Setup {
        pool,
        app,
        token,
        vehicle,
    }
}

impl Setup {
    async fn reply(&self, path: &str) -> Reply {
        get_as(
            &format!("/api/v1/vehicles/{}/{path}", self.vehicle),
            &self.token,
        )
        .send(&self.app)
        .await
    }

    async fn get(&self, path: &str) -> Value {
        let reply = self.reply(path).await;
        reply.assert(StatusCode::OK);
        reply.json
    }

    /// `period`: `&period=3m`, `&year=2025` or nothing.
    async fn stats(&self, name: &str, period: &str) -> Value {
        self.get(&format!("stats/{name}?today={TODAY}{period}"))
            .await
    }

    /// A full tank at 08:00, with other fields on top; its ID.
    async fn stop(
        &self,
        date: &str,
        odometer: Option<&str>,
        litres: &str,
        total: &str,
        changes: Value,
    ) -> Value {
        let mut body = json!({
            "occurred_at": format!("{date}T08:00:00+01:00"), "odometer_km": odometer,
            "volume_l": litres, "price_entry": "total", "pump_total": total
        });
        for (key, value) in changes.as_object().unwrap() {
            body[key] = value.clone();
        }
        let reply = call(
            Method::POST,
            &format!("/api/v1/vehicles/{}/fuel-stops", self.vehicle),
        )
        .token(&self.token)
        .json(&body)
        .send(&self.app)
        .await;
        reply.assert(StatusCode::CREATED);
        reply.json["id"].clone()
    }

    /// Ten stops, `a` to `j`. The last 12 months hold `c` to `j`: 254 L for CHF 451, 10 L of them free.
    ///
    /// | Stop | Stretch it ends |
    /// |---|---|
    /// | b | 500 km, 35 L, CHF 70 (before the last 12 months) |
    /// | c | 600 km, 36 L, CHF 72 |
    /// | d | 600 km, 42 L, CHF 63 |
    /// | f | 800 km, 56 L with the partial fill `e`, CHF 102 |
    /// | g | 500 km, a stop is missing |
    /// | h | 800 km, 50 L, EUR 100 = CHF 94 |
    async fn seed(&self) -> Vec<Value> {
        let partial = |more: Value| {
            let mut changes = json!({ "is_full": false });
            for (key, value) in more.as_object().unwrap() {
                changes[key] = value.clone();
            }
            changes
        };
        #[rustfmt::skip]
        let stops = [
            ("2024-10-01", Some("10000"), "40", "80", json!({})),
            ("2025-01-10", Some("10500"), "35", "70", json!({})),
            ("2025-05-10", Some("11100"), "36", "72", json!({})),
            ("2025-07-10", Some("11700"), "42", "63", json!({})),
            ("2025-08-10", Some("12000"), "20", "30", partial(json!({ "station_name": "Alpha" }))),
            ("2025-09-10", Some("12500"), "36", "72", json!({})),
            ("2025-12-10", Some("13000"), "40", "80", json!({ "missed_previous": true })),
            ("2026-02-01", Some("13800"), "50", "100", json!({ "currency": "EUR", "fx_rate": "0.94" })),
            ("2026-03-01", Some("13900"), "10", "0", partial(json!({}))),
            ("2026-03-05", None, "20", "44", partial(json!({ "coupon_per_l": "0.2", "station_name": "Beta" }))),
        ];
        let mut ids = Vec::new();
        for (date, odometer, litres, total, changes) in stops {
            ids.push(self.stop(date, odometer, litres, total, changes).await);
        }
        ids
    }
}

fn totals_of_12_months() -> Value {
    json!({
        "stop_count": 8, "volume_l": "254", "paid_total": "451.00",
        // 451 / 244 L: the free litres are left out.
        "paid_price_per_l": "1.848", "unpaid_stop_count": 1,
        // 184 L and CHF 331 over 2800 km.
        "segment_count": 4, "distance_km": "2800", "l_per_100km": "6.57", "cost_per_100km": "11.82"
    })
}

fn totals_of_the_12_months_before() -> Value {
    json!({
        "stop_count": 2, "volume_l": "75", "paid_total": "150.00", "paid_price_per_l": "2.000",
        "unpaid_stop_count": 0, "segment_count": 1, "distance_km": "500", "l_per_100km": "7.00",
        "cost_per_100km": "14.00"
    })
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn consumption(pool: PgPool) {
    let s = setup(pool).await;
    let ids = s.seed().await;
    // Without a period: 12 months.
    let mut found = s.stats("consumption", "").await;
    let buckets = found["buckets"].take();
    let stretch = |stop: usize, start: usize, date, km, litres, value, line: Option<&str>| {
        json!({
            "stop_id": ids[stop], "start_stop_id": ids[start], "local_date": date, "distance_km": km,
            "volume_l": litres, "l_per_100km": value, "line_l_per_100km": line
        })
    };
    let c = stretch(2, 1, "2025-05-10", "600", "36", "6.00", None);
    let f = stretch(5, 3, "2025-09-10", "800", "56", "7.00", Some("6.70"));
    assert_eq!(
        found,
        json!({
            "currency": "CHF",
            "period": {
                "name": "12m", "year": null, "today": TODAY,
                "span": { "from": "2025-03-08", "to": "2026-03-08" },
                "compared": { "from": "2024-03-07", "to": "2025-03-07" },
                "running": false, "grain": "months",
                "stops": { "from": "2024-10-01", "to": "2026-03-05" },
                "years": [2026, 2025, 2024]
            },
            "totals": totals_of_12_months(),
            "compared": totals_of_the_12_months_before(),
            "verdict": "too_little",
            "buckets": null,
            "stretches": [
                c,
                stretch(3, 2, "2025-07-10", "600", "42", "7.00", Some("6.65")),
                f,
                stretch(7, 6, "2026-02-01", "800", "50", "6.25", Some("6.73")),
            ],
            // d and f are equal: the newest.
            "lowest": c, "highest": f,
            "summer": { "segment_count": 3, "distance_km": "2000", "l_per_100km": "6.70" },
            "winter": { "segment_count": 1, "distance_km": "800", "l_per_100km": null },
            "not_measured": [{
                "stop_id": ids[6], "local_date": "2025-12-10", "distance_km": "500",
                "reason": "missed_stop"
            }],
            "stops_before_first": 0, "stops_open": 2
        })
    );
    let buckets = buckets.as_array().unwrap();
    assert_eq!(buckets.len(), 13);
    // Cut at the first day of the period; without a stop.
    assert_eq!(
        buckets[0],
        json!({
            "key": "2025-03", "from": "2025-03-08", "to": "2025-03-31", "state": "over",
            "stop_count": 0, "volume_l": "0", "paid_total": "0.00", "paid_price_per_l": null,
            "unpaid_stop_count": 0, "segment_count": 0, "distance_km": "0", "l_per_100km": null,
            "cost_per_100km": null
        })
    );
    assert_eq!(
        (&buckets[6]["key"], &buckets[6]["l_per_100km"]),
        (&json!("2025-09"), &json!("7.00"))
    );
    assert_eq!(
        (&buckets[12]["to"], &buckets[12]["state"]),
        (&json!(TODAY), &json!("running"))
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn fuel_costs(pool: PgPool) {
    let s = setup(pool).await;
    let ids = s.seed().await;
    let found = s.stats("fuel-costs", "&period=12m").await;
    assert_eq!(found["totals"], totals_of_12_months());
    assert_eq!(found["compared"], totals_of_the_12_months_before());
    assert_eq!(found["cost_per_100km_verdict"], "too_little");
    // 451 / 12.
    assert_eq!(
        (&found["month_count"], &found["per_month"]),
        (&json!(12), &json!("37.58"))
    );
    assert_eq!(found["entries"], json!([]));

    // Three months: stop by stop, in the vehicle's currency; 214 / 3.
    let found = s.stats("fuel-costs", "&period=3m").await;
    assert_eq!(found["period"]["grain"], "entries");
    let entry = |stop: usize, date, litres, paid| json!({ "stop_id": ids[stop], "local_date": date, "volume_l": litres, "paid_total": paid });
    assert_eq!(
        found["entries"],
        json!([
            entry(6, "2025-12-10", "40", "80.00"),
            entry(7, "2026-02-01", "50", "94.00"),
            entry(8, "2026-03-01", "10", "0.00"),
            entry(9, "2026-03-05", "20", "40.00"),
        ])
    );
    assert_eq!(found["buckets"], json!([]));
    assert_eq!(found["totals"]["paid_total"], "214.00");
    assert_eq!(found["per_month"], "71.33");
    assert_eq!(found["compared"]["paid_total"], "70.00");

    // A year: its twelve months, compared up to the same day.
    let found = s.stats("fuel-costs", "&year=2026").await;
    let period = &found["period"];
    assert_eq!(
        (&period["name"], &period["year"], &period["running"]),
        (&Value::Null, &json!(2026), &json!(true))
    );
    assert_eq!(
        period["compared"],
        json!({ "from": "2025-01-01", "to": "2025-03-08" })
    );
    assert_eq!(found["buckets"].as_array().unwrap().len(), 12);
    assert_eq!(found["buckets"][3]["state"], "ahead");

    // All: years, and nothing to compare with.
    let found = s.stats("fuel-costs", "&period=all").await;
    let years: Vec<_> = found["buckets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|bucket| (bucket["key"].clone(), bucket["paid_total"].clone()))
        .collect();
    let year = |key: &str, paid: &str| (json!(key), json!(paid));
    assert_eq!(
        years,
        [
            year("2024", "80.00"),
            year("2025", "387.00"),
            year("2026", "134.00")
        ]
    );
    assert_eq!(
        (
            &found["period"]["compared"],
            &found["compared"],
            &found["cost_per_100km_verdict"]
        ),
        (&Value::Null, &Value::Null, &Value::Null)
    );

    // Before the first stop: dates and no number.
    let found = s.stats("fuel-costs", "&year=2023").await;
    assert_eq!(
        found["period"]["span"],
        json!({ "from": "2023-01-01", "to": "2023-12-31" })
    );
    assert_eq!(found["totals"], Value::Null);
    assert_eq!(found["buckets"][11]["state"], "before_first");
    // The year after it has nothing to be compared with.
    let found = s.stats("fuel-costs", "&year=2024").await;
    assert_eq!(found["totals"]["paid_total"], "80.00");
    assert_eq!(found["period"]["compared"]["to"], "2023-12-31");
    assert_eq!(
        (&found["compared"], &found["cost_per_100km_verdict"]),
        (&Value::Null, &Value::Null)
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn price(pool: PgPool) {
    let s = setup(pool).await;
    let ids = s.seed().await;
    let found = s.stats("price", "").await;
    let price = |stop: usize, date, pump, paid| json!({ "stop_id": ids[stop], "local_date": date, "pump_price_per_l": pump, "paid_price_per_l": paid });
    let last = price(9, "2026-03-05", "2.200", "2.000");
    let mark = |stop: usize, date, price, station| json!({ "stop_id": ids[stop], "local_date": date, "price_per_l": price, "station_name": station });
    let lowest = mark(4, "2025-08-10", "1.500", "Alpha");
    assert_eq!(
        found,
        json!({
            "currency": "CHF", "fuel_type": "petrol", "fuel_type_other": null,
            "period": {
                "name": "12m", "year": null, "today": TODAY,
                "span": { "from": "2025-03-08", "to": "2026-03-08" }, "compared": null,
                "running": false, "grain": "entries",
                "stops": { "from": "2024-10-01", "to": "2026-03-05" },
                "years": [2026, 2025, 2024]
            },
            "last": last,
            "prices": [
                price(2, "2025-05-10", "2.000", "2.000"),
                price(3, "2025-07-10", "1.500", "1.500"),
                price(4, "2025-08-10", "1.500", "1.500"),
                price(5, "2025-09-10", "2.000", "2.000"),
                price(6, "2025-12-10", "2.000", "2.000"),
                last,
            ],
            "pump": { "lowest": lowest, "highest": mark(9, "2026-03-05", "2.200", "Beta") },
            "paid": { "lowest": lowest, "highest": mark(9, "2026-03-05", "2.000", "Beta") },
            "left_out": { "free": 1, "other_currency": 1, "other_fuel": 0 },
            "unpaid_stop_count": 0
        })
    );

    // Abroad with another fuel, typed in two ways; then a voucher for the whole amount.
    let abroad = |name: &str, more: Value| {
        let mut changes = json!({
            "currency": "EUR", "fx_rate": "0.94", "fuel_type": "other", "fuel_type_other": name
        });
        for (key, value) in more.as_object().unwrap() {
            changes[key] = value.clone();
        }
        changes
    };
    s.stop("2026-03-06", None, "40", "60", abroad("e85", json!({})))
        .await;
    let voucher = json!({ "paid_entry": "typed", "paid_total": "0" });
    let id = s
        .stop("2026-03-07", None, "40", "56", abroad("E85", voucher))
        .await;
    let found = s.stats("price", "").await;
    assert_eq!(
        (
            &found["currency"],
            &found["fuel_type"],
            &found["fuel_type_other"]
        ),
        (&json!("EUR"), &json!("other"), &json!("E85"))
    );
    // The stop of February is in EUR, too, but with the vehicle's petrol; six are in CHF.
    assert_eq!(found["prices"].as_array().unwrap().len(), 2);
    assert_eq!(
        found["left_out"],
        json!({ "free": 1, "other_currency": 6, "other_fuel": 1 })
    );
    assert_eq!(
        found["last"],
        json!({ "stop_id": id, "local_date": "2026-03-07", "pump_price_per_l": "1.400", "paid_price_per_l": null })
    );
    assert_eq!(found["pump"]["lowest"]["price_per_l"], "1.400");
    // Two prices at the pump, one of them paid.
    assert_eq!(found["paid"], json!({ "lowest": null, "highest": null }));
    assert_eq!(found["unpaid_stop_count"], 1);
}

/// A stop names its fuel only when it is not the vehicle's: one that names none is of the vehicle's fuel.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn price_of_one_fuel(pool: PgPool) {
    let s = setup(pool).await;
    s.stop("2025-12-01", None, "40", "80", json!({})).await;
    let premium = json!({ "fuel_type": "other", "fuel_type_other": "E85" });
    s.stop("2026-01-01", None, "40", "60", premium).await;
    let shape = |found: &Value| {
        (
            found["fuel_type"].clone(),
            found["fuel_type_other"].clone(),
            found["prices"].as_array().unwrap().len(),
            found["left_out"]["other_fuel"].clone(),
        )
    };
    // The last one is E85: the petrol before it is not in its line.
    let found = shape(&s.stats("price", "").await);
    assert_eq!(found, (json!("other"), json!("E85"), 1, json!(1)));
    s.stop("2026-02-01", None, "40", "84", json!({})).await;
    let found = shape(&s.stats("price", "").await);
    assert_eq!(found, (json!("petrol"), Value::Null, 2, json!(1)));

    // The vehicle's fuel is changed: its stops that name none are of the new one, as everywhere in the app.
    let vehicle = async |fuel: &str, name: Option<&str>| {
        sqlx::query("UPDATE vehicles SET fuel_type = $2, fuel_type_other = $3 WHERE id = $1")
            .bind(s.vehicle)
            .bind(fuel)
            .bind(name)
            .execute(&s.pool)
            .await
            .unwrap();
    };
    vehicle("other", Some("e85")).await;
    let found = shape(&s.stats("price", "").await);
    assert_eq!(found, (json!("other"), json!("e85"), 3, json!(0)));
    // "Other" without a name says nothing about E85: not the same.
    vehicle("other", None).await;
    let found = shape(&s.stats("price", "").await);
    assert_eq!(found, (json!("other"), Value::Null, 2, json!(1)));
}

/// Sold on 10 December: "all" and the months end there, the 12 months are still those of the overview.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_archived_vehicle(pool: PgPool) {
    let s = setup(pool).await;
    s.stop("2025-06-10", Some("10000"), "40", "80", json!({}))
        .await;
    s.stop("2025-09-10", Some("10600"), "40", "70", json!({}))
        .await;
    sqlx::query(
        "UPDATE vehicles SET archived_on = '2025-12-10', archived_at = now(), archive_reason = 'sold'",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    let all = s.stats("fuel-costs", "&period=all").await;
    assert_eq!(
        all["period"]["span"],
        json!({ "from": "2025-06-10", "to": "2025-12-10" })
    );
    let buckets = all["buckets"].as_array().unwrap();
    assert_eq!((buckets.len(), &buckets[6]["state"]), (7, &json!("over")));
    // 150 / 7 months.
    assert_eq!(
        (&all["month_count"], &all["per_month"]),
        (&json!(7), &json!("21.43"))
    );
    let year = s.stats("fuel-costs", "").await;
    assert_eq!(
        year["period"]["span"],
        json!({ "from": "2025-03-08", "to": TODAY })
    );
    assert_eq!(year["buckets"][9]["state"], "over");
    assert_eq!(year["buckets"][10]["state"], "after_archive");
    assert_eq!(year["month_count"], 7);
    let price = s.stats("price", "&period=all").await;
    assert_eq!(price["period"]["span"], all["period"]["span"]);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn stops(pool: PgPool) {
    let s = setup(pool).await;
    let ids = s.seed().await;
    let found = s.stats("stops", "").await;
    assert_eq!(found["totals"], totals_of_12_months());
    assert_eq!(found["compared"]["stop_count"], 2);
    // 4, 28, 31, 31, 53, 61, 120: not the way to g, before which a stop is missing.
    assert_eq!(found["days_between"], json!({ "value": "31", "count": 7 }));
    // 10, 20, 20, 36, 36, 40, 42, 50.
    assert_eq!(
        found["litres_per_stop"],
        json!({ "value": "36", "count": 8 })
    );
    // 100, 300, 500, 600, 600, 800: j has no reading.
    assert_eq!(found["km_per_tank"], json!({ "value": "550", "count": 6 }));
    assert_eq!(found["stops_after_missing"], 1);
    assert_eq!(found["buckets"][12]["stop_count"], 2);
    assert_eq!(found["entries"], json!([]));
    let found = s.stats("stops", "&period=3m").await;
    assert_eq!(found["entries"][3]["stop_id"], ids[9]);
}

/// By visits and never by price; what is one station has its tables in `src/stations.rs`.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn stations(pool: PgPool) {
    let s = setup(pool).await;
    s.seed().await;
    let place = |name: &str, lat: &str, more: Value| {
        let mut changes = json!({ "station_name": name, "station_lat": lat, "station_lon": "8" });
        for (key, value) in more.as_object().unwrap() {
            changes[key] = value.clone();
        }
        changes
    };
    // Two of one name 11 km apart; the second is the cheapest and stands last.
    s.stop(
        "2025-04-01",
        None,
        "10",
        "20",
        place("Gamma", "47", json!({})),
    )
    .await;
    let abroad = json!({ "currency": "EUR", "fx_rate": "0.5", "fuel_type": "diesel" });
    s.stop("2025-04-02", None, "10", "30", place("gamma", "47", abroad))
        .await;
    let newest = s
        .stop(
            "2025-04-03",
            None,
            "10",
            "0",
            place("Gamma", "47", json!({})),
        )
        .await;
    s.stop(
        "2025-04-04",
        None,
        "10",
        "10",
        place("Gamma", "47.1", json!({})),
    )
    .await;
    // Before the period.
    s.stop(
        "2024-11-01",
        None,
        "10",
        "10",
        place("Delta", "46", json!({})),
    )
    .await;
    let found = s.stats("stations", "").await;
    let period = &found["period"];
    assert_eq!(
        (
            &period["grain"],
            &period["compared"],
            &period["span"]["from"]
        ),
        (&json!("entries"), &Value::Null, &json!("2025-03-08"))
    );
    let list = found["stations"].as_array().unwrap();
    let names: Vec<_> = list
        .iter()
        .map(|one| {
            (
                one["name"].as_str().unwrap(),
                one["visits"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        names,
        [("Gamma", 3), ("Beta", 1), ("Alpha", 1), ("Gamma", 1)]
    );
    // 20 and 15 in the vehicle's currency; the last price is that of the second visit, the third was free.
    assert_eq!(
        list[0],
        json!({
            "name": "Gamma", "lat": "47", "lon": "8", "osm_id": null, "visits": 3,
            "last_visit": "2025-04-03", "last_stop_id": newest, "last_price_per_l": "3.000", "last_currency": "EUR",
            "last_price_date": "2025-04-02", "last_fuel_type": "diesel", "last_fuel_type_other": null,
            "volume_l": "30", "paid_total": "35.00"
        })
    );
    assert_eq!(
        found["totals"],
        json!({ "station_count": 4, "visits": 6, "volume_l": "80", "paid_total": "115.00" })
    );
    let nothing = json!({ "station_count": 0, "visits": 0, "volume_l": "0", "paid_total": "0.00" });
    assert_eq!(found["left_out"], nothing);
    // 12 stops, 6 of them name one.
    assert_eq!(found["stops_without_station"], 6);
    assert_eq!(
        (&found["currency"], found.get("compared")),
        (&json!("CHF"), None)
    );

    // More than fit: the rest is counted.
    sqlx::query(
        "INSERT INTO fuel_stops (vehicle_id, occurred_at, local_date, utc_offset_minutes, volume_l,
                                 price_entry, pump_total, pump_price_per_l, paid_total, currency, fx_rate,
                                 fx_source, paid_total_vehicle, station_name)
         SELECT $1, TIMESTAMPTZ '2023-01-01 09:00Z' + n * INTERVAL '1 day', DATE '2023-01-01' + n, 0, 10,
                'total', 20, 2, 20, 'CHF', 1, 'same', 20, 'Station ' || n
         FROM generate_series(0, 104) AS n",
    )
    .bind(s.vehicle)
    .execute(&s.pool)
    .await
    .unwrap();
    let found = s.stats("stations", "&year=2023").await;
    assert_eq!(found["stations"].as_array().unwrap().len(), 100);
    assert_eq!(found["stations"][0]["name"], "Station 104");
    assert_eq!(found["totals"]["station_count"], 105);
    assert_eq!(
        found["left_out"],
        json!({ "station_count": 5, "visits": 5, "volume_l": "50", "paid_total": "100.00" })
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn savings(pool: PgPool) {
    let s = setup(pool).await;
    // Nothing yet: not offered.
    assert_eq!(s.stats("savings", "").await["possible"], false);
    s.seed().await;
    let found = s.stats("savings", "&year=2026").await;
    assert_eq!(
        (&found["possible"], &found["currency"]),
        (&json!(true), &json!("CHF"))
    );
    // Only the last stop: 20 L with 0.20 off.
    let sum = json!({
        "saved_total": "4.00", "discount_total": "4.00", "discount_stop_count": 1, "rest_total": "0.00",
        "rest_stop_count": 0, "voucher_total": "0.00", "paid_total": "134.00", "pump_total": "138.00",
        "saved_percent": "2.9", "stop_count": 3
    });
    assert_eq!(found["totals"], sum);
    let months = found["buckets"].as_array().unwrap();
    assert_eq!(months.len(), 12);
    assert_eq!(
        (
            &months[2]["key"],
            &months[2]["state"],
            &months[2]["saved_total"]
        ),
        (&json!("2026-03"), &json!("running"), &json!("4.00"))
    );
    // The log goes back to October 2024: a sum of nothing is one.
    assert_eq!(found["compared"]["saved_total"], "0.00");
    assert_eq!(s.stats("savings", "").await["compared"], Value::Null);

    // Abroad: 2.00 off and 0.10 by rounding, in EUR at 0.94; and a voucher for everything.
    let abroad = json!({ "currency": "EUR", "fx_rate": "0.94", "coupon_per_l": "0.05",
                         "paid_entry": "typed", "paid_total": "57.90" });
    let abroad = s.stop("2026-03-06", None, "40", "60", abroad).await;
    let voucher = json!({ "paid_entry": "typed", "paid_total": "0" });
    let voucher = s.stop("2026-03-07", None, "40", "84", voucher).await;
    let found = s.stats("savings", "&period=3m").await;
    let entries = found["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 6);
    let entry = |id, date, discount, rest, paid| json!({ "stop_id": id, "local_date": date, "discount": discount, "rest": rest, "paid_total": paid });
    // 56.40 at the pump, 54.52 calculated, 54.43 paid.
    assert_eq!(
        entries[4],
        entry(abroad, "2026-03-06", "1.88", "0.09", "54.43")
    );
    assert_eq!(
        entries[5],
        entry(voucher, "2026-03-07", "0.00", "84.00", "0.00")
    );
    assert_eq!(found["buckets"], json!([]));
    let sum = &found["totals"];
    assert_eq!(
        (
            &sum["saved_total"],
            &sum["rest_total"],
            &sum["voucher_total"],
            &sum["rest_stop_count"]
        ),
        (&json!("89.97"), &json!("84.09"), &json!("84.00"), &json!(2))
    );
}

/// Quarters, a stop without a reading, and an estimate that also knows the readings of costs.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn distance(pool: PgPool) {
    let s = setup(pool).await;
    let ids = s.seed().await;
    let found = s.stats("distance", "").await;
    let bucket = |key: &str, from: &str, to: &str, state: &str, km: Option<&str>, ways: usize| json!({ "key": key, "from": from, "to": to, "state": state, "driven_km": km, "way_count": ways });
    assert_eq!(
        found,
        json!({
            "period": {
                "name": "12m", "year": null, "today": TODAY,
                "span": { "from": "2025-03-08", "to": "2026-03-08" },
                "compared": { "from": "2024-03-07", "to": "2025-03-07" },
                "running": false, "grain": "quarters",
                "stops": { "from": "2024-10-01", "to": "2026-03-05" },
                "years": [2026, 2025, 2024]
            },
            // 3400 km in the 415 days from 10 January 2025 to 1 March 2026.
            "totals": { "driven_km": "3400", "way_count": 7, "from": "2025-01-10", "to": "2026-03-01",
                        "km_per_day": "8.2" },
            // The readings begin in October 2024.
            "compared_km": null,
            "buckets": [
                bucket("2025-Q1", "2025-03-08", "2025-03-31", "over", None, 0),
                bucket("2025-Q2", "2025-04-01", "2025-06-30", "over", Some("600"), 1),
                bucket("2025-Q3", "2025-07-01", "2025-09-30", "over", Some("1400"), 3),
                bucket("2025-Q4", "2025-10-01", "2025-12-31", "over", Some("500"), 1),
                bucket("2026-Q1", "2026-01-01", "2026-03-08", "running", Some("900"), 2),
            ],
            "entries": [],
            "stops_without_reading": 1,
            "first_reading": "2024-10-01",
            // Back to the latest reading that is 90 days older: 1400 km in the 172 days from 10 September to 1 March.
            "year_estimate": { "driven_km": "2971",
                               "from_readings": { "from": "2025-09-10", "to": "2026-03-01" } },
            "archive_km": null
        })
    );
    let found = s.stats("distance", "&period=3m").await;
    let way = |start: usize, stop: usize, date, km| json!({ "stop_id": ids[stop], "start_stop_id": ids[start], "local_date": date, "driven_km": km });
    assert_eq!(
        found["entries"],
        json!([
            way(5, 6, "2025-12-10", "500"),
            way(6, 7, "2026-02-01", "800"),
            way(7, 8, "2026-03-01", "100"),
        ])
    );
    let found = s.stats("distance", "&year=2026").await;
    assert_eq!(found["compared_km"], "500");

    // The workshop's reading moves the estimate as it does for the plans, and no kilometres here.
    call(
        Method::POST,
        &format!("/api/v1/vehicles/{}/costs", s.vehicle),
    )
    .token(&s.token)
    .json(&json!({
        "id": Uuid::now_v7(), "occurred_at": "2026-03-07T12:00:00+01:00",
        "category": "service", "amount": "10", "odometer_km": "14067"
    }))
    .send(&s.app)
    .await
    .assert(StatusCode::CREATED);
    let found = s.stats("distance", "").await;
    assert_eq!(found["totals"]["driven_km"], "3400");
    // 1567 km in 178 days.
    assert_eq!(
        found["year_estimate"],
        json!({ "driven_km": "3213", "from_readings": { "from": "2025-09-10", "to": "2026-03-07" } })
    );

    // Sold: what was driven after the last stop is told apart, and nothing is estimated.
    sqlx::query(
        "UPDATE vehicles SET archived_on = '2026-03-08', archived_at = now(), archive_reason = 'sold',
                             archive_odometer_km = 14100.5",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    let found = s.stats("distance", "").await;
    assert_eq!(
        (
            &found["totals"]["driven_km"],
            &found["archive_km"],
            &found["year_estimate"]
        ),
        (&json!("3400"), &json!("200.5"), &Value::Null)
    );
}

/// The page behind a tile begins with the number of the tile, also when costs are switched off.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn tile_and_page_agree(pool: PgPool) {
    let s = setup(pool).await;
    s.seed().await;
    let summary = s.get(&format!("summary?today={TODAY}")).await;
    let averages = &summary["averages"];
    assert_eq!(averages["l_per_100km"], "6.57");
    for name in ["consumption", "fuel-costs"] {
        let totals = &s.stats(name, "").await["totals"];
        for key in [
            "l_per_100km",
            "cost_per_100km",
            "segment_count",
            "distance_km",
        ] {
            assert_eq!(totals[key], averages[key], "{name}: {key}");
        }
    }
    let last = &s.stats("price", "").await["last"];
    let tile = summary["recent_prices"].as_array().unwrap().last().unwrap();
    assert_eq!(
        (&last["stop_id"], &last["pump_price_per_l"]),
        (&tile["stop_id"], &tile["price_per_l"])
    );
    // A year as the page "Costs" has it.
    let years = s.get("years").await;
    let year = &s.stats("stops", "&year=2025").await["totals"];
    for key in ["stop_count", "volume_l", "paid_total", "l_per_100km"] {
        assert_eq!(year[key], years["years"][1][key], "{key}");
    }

    let before = s.stats("fuel-costs", "").await;
    sqlx::query("UPDATE instance_settings SET costs_enabled = false")
        .execute(&s.pool)
        .await
        .unwrap();
    assert_eq!(s.stats("fuel-costs", "").await, before);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_vehicle_without_stops_and_with_one(pool: PgPool) {
    let s = setup(pool).await;
    for name in NAMES {
        for period in ["", "&period=3m", "&period=all", "&year=2026"] {
            let found = s.stats(name, period).await;
            let context = format!("{name}{period}");
            assert_eq!(found["period"]["stops"], Value::Null, "{context}");
            assert_eq!(found["period"]["years"], json!([]), "{context}");
            if name == "price" {
                assert_eq!(
                    (&found["currency"], &found["last"], &found["prices"]),
                    (&Value::Null, &Value::Null, &json!([])),
                    "{context}"
                );
            } else if name == "stations" {
                assert_eq!(found["stations"], json!([]), "{context}");
                assert_eq!(found["totals"]["station_count"], 0, "{context}");
            } else {
                assert_eq!(found["totals"], Value::Null, "{context}");
                let compared = if name == "distance" {
                    "compared_km"
                } else {
                    "compared"
                };
                assert_eq!(found[compared], Value::Null, "{context}");
            }
            if period == "&period=all" {
                assert_eq!(found["period"]["span"], Value::Null, "{context}");
            }
        }
    }
    let empty = s.stats("consumption", "").await;
    assert_eq!(
        (&empty["verdict"], &empty["lowest"], &empty["stretches"]),
        (&Value::Null, &Value::Null, &json!([]))
    );

    let id = s
        .stop("2026-03-02", Some("10000"), "40", "80", json!({}))
        .await;
    let found = s.stats("consumption", "").await;
    assert_eq!(found["totals"]["stop_count"], 1);
    assert_eq!(found["totals"]["l_per_100km"], Value::Null);
    assert_eq!(
        (&found["stops_before_first"], &found["stops_open"]),
        (&json!(1), &json!(0))
    );
    assert_eq!(found["compared"], Value::Null);
    let found = s.stats("fuel-costs", "").await;
    assert_eq!(
        (
            &found["totals"]["paid_total"],
            &found["month_count"],
            &found["per_month"]
        ),
        (&json!("80.00"), &json!(1), &Value::Null)
    );
    let found = s.stats("price", "").await;
    assert_eq!(found["last"]["stop_id"], id);
    assert_eq!(found["pump"], json!({ "lowest": null, "highest": null }));
    let found = s.stats("stops", "&period=all").await;
    assert_eq!(found["totals"]["stop_count"], 1);
    assert_eq!(
        found["litres_per_stop"],
        json!({ "value": null, "count": 1 })
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn what_can_be_asked(pool: PgPool) {
    let s = setup(pool).await;
    let cases: [(&str, &[(&str, &str)]); 12] = [
        ("", &[("today", "required")]),
        ("today=8.3.2026", &[("today", "invalid")]),
        ("today=2999-01-01", &[("today", "out_of_range")]),
        ("today=2026-03-08&week=3", &[("today", "invalid")]),
        ("today=2026-03-08&period=1m", &[("period", "invalid")]),
        ("today=2026-03-08&period=", &[("period", "invalid")]),
        ("today=2026-03-08&year=26x", &[("year", "invalid")]),
        ("today=2026-03-08&year=1885", &[("year", "out_of_range")]),
        ("today=2026-03-08&year=10000", &[("year", "out_of_range")]),
        (
            "today=2026-03-08&period=12m&year=2025",
            &[("period", "not_allowed")],
        ),
        (
            "today=2026-03-08&period=year&year=x",
            &[("year", "invalid"), ("period", "invalid")],
        ),
        ("period=1m", &[("today", "required"), ("period", "invalid")]),
    ];
    for (query, expected) in cases {
        let reply = s.reply(&format!("stats/consumption?{query}")).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        let found: Vec<_> = reply.json["errors"]
            .as_array()
            .unwrap()
            .iter()
            .map(|error| {
                (
                    error["field"].as_str().unwrap(),
                    error["code"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(found, expected, "{query}");
    }
    for name in NAMES {
        let reply = s.reply(&format!("stats/{name}")).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let unknown = s.reply(&format!("stats/weather?today={TODAY}")).await;
    unknown.assert(StatusCode::NOT_FOUND);
    assert_eq!(unknown.code(), "not_found");
}
