//! `tiles` in the summary: the shape of each entry, that every number is that of the page the tile opens, and who gets it. The
//! rules (what is missing when) have their tables in `calc/tests/tiles.rs`. All data is made up.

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
const ALL: &str = "consumption,fuel_per_100,since_last,last_30_days,price,fuel_month,per_tank,\
                   year_compare,costs_year,cost_per_km,distance,savings,stations";

struct Setup {
    pool: PgPool,
    app: Router,
    token: String,
    vehicle: Uuid,
}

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
    async fn reply(&self, token: &str, path: &str) -> Reply {
        get_as(&format!("/api/v1/vehicles/{}/{path}", self.vehicle), token)
            .send(&self.app)
            .await
    }

    async fn get(&self, path: &str) -> Value {
        let reply = self.reply(&self.token, path).await;
        reply.assert(StatusCode::OK);
        reply.json
    }

    async fn tiles(&self, today: &str) -> Value {
        self.get(&format!("summary?today={today}&tiles={ALL}"))
            .await["tiles"]
            .take()
    }

    async fn post(&self, path: &str, body: &Value) -> Reply {
        call(
            Method::POST,
            &format!("/api/v1/vehicles/{}/{path}", self.vehicle),
        )
        .token(&self.token)
        .json(body)
        .send(&self.app)
        .await
    }

    async fn stop(&self, date: &str, odometer: Option<&str>, total: &str, changes: Value) {
        let mut body = json!({
            "occurred_at": format!("{date}T08:00:00+01:00"), "odometer_km": odometer,
            "volume_l": "40", "price_entry": "total", "pump_total": total
        });
        for (key, value) in changes.as_object().unwrap() {
            body[key] = value.clone();
        }
        let reply = self.post("fuel-stops", &body).await;
        reply.assert(StatusCode::CREATED);
    }

    async fn cost(&self, date: &str, amount: Option<&str>) {
        let body = json!({
            "id": Uuid::now_v7(), "occurred_at": format!("{date}T12:00:00+01:00"),
            "category": "insurance", "amount": amount
        });
        self.post("costs", &body).await.assert(StatusCode::CREATED);
    }

    /// Of every kind: abroad, free, with a voucher for the whole amount, after a missing one, another fuel.
    async fn seed(&self) {
        for (date, odometer, total, changes) in [
            ("2024-10-01", Some("10000"), "80", json!({})),
            ("2025-01-10", Some("10500"), "70", json!({})),
            ("2025-05-10", Some("11100"), "72", json!({})),
            ("2025-07-10", Some("11700"), "63", json!({})),
            (
                "2025-09-10",
                Some("12500"),
                "72",
                json!({ "fuel_type": "diesel" }),
            ),
            (
                "2025-12-10",
                Some("13000"),
                "80",
                json!({ "missed_previous": true }),
            ),
            (
                "2026-01-20",
                Some("13800"),
                "100",
                json!({ "currency": "EUR", "fx_rate": "0.94", "station_name": "Beta" }),
            ),
            ("2026-02-10", Some("14100"), "0", json!({})),
            (
                "2026-02-20",
                Some("14300"),
                "84",
                json!({ "paid_entry": "typed", "paid_total": "0" }),
            ),
            (
                "2026-03-05",
                None,
                "88",
                json!({ "is_full": false, "coupon_per_l": "0.2", "station_name": "Beta" }),
            ),
        ] {
            self.stop(date, odometer, total, changes).await;
        }
    }
}

/// The tiles beside the answers of `/stats/...` and `/costs/years` for the same day.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn tile_and_page_agree(pool: PgPool) {
    let s = setup(pool).await;
    s.seed().await;
    s.cost("2024-12-01", Some("45")).await;
    s.cost("2025-06-01", Some("99.95")).await;
    s.cost("2026-01-15", Some("600")).await;
    s.cost("2026-01-16", None).await;
    let mut numbers = 0;
    for today in [
        "2024-10-01",
        "2025-02-28",
        "2025-12-31",
        "2026-01-01",
        "2026-03-08",
    ] {
        let tiles = s.tiles(today).await;
        let page = async |name: &str, period: &str| {
            s.get(&format!("stats/{name}?today={today}{period}")).await
        };
        let mut same = |tile: &Value, page: &Value, what: &str| {
            assert_eq!(tile, page, "{what} on {today}");
            numbers += usize::from(!tile.is_null());
        };

        let found = page("consumption", "").await;
        let tile = &tiles["consumption"];
        same(
            &tile["value"],
            &found["totals"]["l_per_100km"],
            "consumption",
        );
        for base in ["segment_count", "distance_km"] {
            same(&tile[base], &found["totals"][base], base);
        }
        let found = page("fuel-costs", "").await;
        same(
            &tiles["fuel_per_100"]["value"],
            &found["totals"]["cost_per_100km"],
            "fuel_per_100",
        );
        let tile = &tiles["fuel_month"];
        same(&tile["value"], &found["per_month"], "fuel_month");
        same(&tile["month_count"], &found["month_count"], "months");
        let bars: Vec<Value> = found["buckets"].as_array().unwrap()[1..]
            .iter()
            .filter(|bucket| bucket["state"] != "before_first")
            .map(|bucket| {
                json!({ "month": bucket["key"], "paid_total": bucket["paid_total"],
                        "running": bucket["state"] == "running" })
            })
            .collect();
        same(&tile["points"], &json!(bars), "bars");

        let found = page("stops", "").await;
        let tile = &tiles["per_tank"];
        same(&tile["value"], &found["km_per_tank"]["value"], "per_tank");
        same(&tile["count"], &found["km_per_tank"]["count"], "ways");

        let found = page("savings", &format!("&year={}", &today[..4])).await;
        let tile = &tiles["savings"];
        for (own, of_page) in [
            ("value", "saved_total"),
            ("discount_total", "discount_total"),
            ("rest_total", "rest_total"),
            ("saved_percent", "saved_percent"),
        ] {
            same(&tile[own], &found["totals"][of_page], own);
        }

        let found = page("stations", "").await;
        let tile = &tiles["stations"];
        let first = &found["stations"][0];
        same(&tile["value"], &first["name"], "station");
        for key in [
            "visits",
            "last_visit",
            "last_price_per_l",
            "last_price_date",
        ] {
            same(&tile["station"][key], &first[key], key);
        }
        same(
            &tile["station_count"],
            &found["totals"]["station_count"],
            "stations",
        );

        let found = page("distance", "").await;
        let tile = &tiles["distance"];
        same(&tile["value"], &found["totals"]["driven_km"], "distance");
        let since = &tile["period"]["since"];
        if !since.is_null() {
            same(since, &found["first_reading"], "since");
        }

        // The line of the tile is as long as there are prices, so it is the end of "all".
        let found = page("price", "&period=all").await;
        let tile = &tiles["price"];
        same(&tile["value"], &found["last"]["pump_price_per_l"], "price");
        same(&tile["currency"], &found["currency"], "currency");
        let line: Vec<_> = found["prices"]
            .as_array()
            .unwrap()
            .iter()
            .rev()
            .take(6)
            .rev()
            .collect();
        let points = tile["points"].as_array().unwrap();
        assert_eq!(points.len(), line.len());
        for (point, price) in points.iter().zip(line) {
            same(&point["stop_id"], &price["stop_id"], "stop");
            same(&point["price_per_l"], &price["pump_price_per_l"], "point");
        }

        let year = &today[..4];
        let found = page("fuel-costs", &format!("&year={year}")).await;
        let tile = &tiles["year_compare"];
        same(
            &tile["value"],
            &found["totals"]["paid_total"],
            "year_compare",
        );
        // The page shows no sum beside it when the log began inside that span; the tile gets none.
        let began = found["period"]["stops"]["from"].as_str().unwrap();
        if began <= found["period"]["compared"]["from"].as_str().unwrap() {
            same(
                &tile["compared"]["paid_total"],
                &found["compared"]["paid_total"],
                "before",
            );
            same(
                &tile["compared"]["to"],
                &found["period"]["compared"]["to"],
                "up to",
            );
        } else {
            same(&tile["compared"], &Value::Null, "before");
            same(&tile["missing"], &json!("year_before"), "why");
        }

        let calendar_year: i32 = year.parse().unwrap();
        let found = s.get("costs/years").await;
        let years = found["years"].as_array().unwrap();
        let found = years
            .iter()
            .find(|one| one["year"] == calendar_year)
            .unwrap();
        let tile = &tiles["costs_year"];
        same(&tile["value"], &found["total"], "costs_year");
        same(&tile["fuel_total"], &found["fuel_total"], "of it fuel");
        same(&tile["other_total"], &found["other_total"], "of it other");
        let tile = &tiles["cost_per_km"];
        same(&tile["value"], &found["cost_per_km"], "cost_per_km");
        same(
            &tile["driven_km"],
            &found["fuel"]["driven_km"],
            "kilometres",
        );
        // One number for the kilometres of a year.
        let of_year = page("distance", &format!("&year={year}")).await;
        same(
            &of_year["totals"]["driven_km"],
            &tile["driven_km"],
            "kilometres of the year",
        );

        // And what the old overview shows of the same answer.
        let old = s.get(&format!("summary?today={today}")).await;
        same(
            &tiles["consumption"]["value"],
            &old["averages"]["l_per_100km"],
            "averages",
        );
        same(
            &tiles["last_30_days"]["value"],
            &old["last_30_days"]["paid_total"],
            "30 days",
        );
    }
    assert!(numbers > 100, "{numbers} numbers compared");
}

/// Every entry as the page gets it.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_shape_of_the_entries(pool: PgPool) {
    let s = setup(pool).await;
    // No stop: every tile is there and says what it needs, or that it is not for this vehicle.
    let tiles = s.tiles("2026-03-08").await;
    assert_eq!(tiles.as_object().unwrap().len(), ALL.split(',').count());
    for (id, tile) in tiles.as_object().unwrap() {
        let (state, missing) = match id.as_str() {
            "costs_year" | "cost_per_km" => ("not_possible", "costs"),
            "savings" => ("not_possible", "savings"),
            _ => ("too_little", "stop"),
        };
        assert_eq!(
            (&tile["state"], &tile["missing"]),
            (&json!(state), &json!(missing)),
            "{id}"
        );
        assert_eq!(tile["value"], Value::Null, "{id}");
    }

    s.stop("2024-12-01", Some("10000"), "80", json!({})).await;
    s.stop("2026-01-10", Some("10500"), "70", json!({})).await;
    s.stop("2026-03-01", Some("11100"), "75", json!({})).await;
    let tiles = s.tiles("2026-03-08").await;
    let year = json!({ "from": "2025-03-08", "to": "2026-03-08", "since": null });
    let mean = |value: &str| {
        json!({ "state": "ok", "missing": null, "period": year, "value": value,
                "segment_count": 2, "distance_km": "1100" })
    };
    assert_eq!(tiles["consumption"], mean("7.27"));
    assert_eq!(tiles["fuel_per_100"], mean("13.18"));
    assert_eq!(
        tiles["since_last"],
        json!({ "state": "ok", "missing": null, "value": 7,
                "period": { "from": "2026-03-01", "to": "2026-03-08", "since": null } })
    );
    assert_eq!(
        tiles["last_30_days"],
        json!({ "state": "ok", "missing": null, "value": "75.00", "stop_count": 1,
                "period": { "from": "2026-02-07", "to": "2026-03-08", "since": null } })
    );
    let price = &tiles["price"];
    assert_eq!(
        (&price["value"], &price["currency"]),
        (&json!("1.875"), &json!("CHF"))
    );
    assert_eq!(price["points"][0]["local_date"], "2024-12-01");
    let months = &tiles["fuel_month"];
    // 145 by 12; April 2025 to March 2026.
    assert_eq!(
        (&months["value"], &months["month_count"]),
        (&json!("12.08"), &json!(12))
    );
    assert_eq!(months["points"].as_array().unwrap().len(), 12);
    assert_eq!(
        (&months["points"][0], &months["points"][11]),
        (
            &json!({ "month": "2025-04", "paid_total": "0.00", "running": false }),
            &json!({ "month": "2026-03", "paid_total": "75.00", "running": true })
        )
    );
    assert_eq!(
        tiles["per_tank"],
        json!({ "state": "too_little", "missing": "stops", "period": year, "value": null, "count": 2 })
    );
    // 600 and the 500 km up to January, of which a part was driven before the period.
    assert_eq!(
        tiles["distance"],
        json!({ "state": "ok", "missing": null, "period": year, "value": "1100", "way_count": 2 })
    );
    assert_eq!(
        tiles["stations"],
        json!({ "state": "too_little", "missing": "station", "period": year, "value": null,
                "station": null, "station_count": 0 })
    );
    assert_eq!(
        (&tiles["savings"]["state"], &tiles["savings"]["value"]),
        (&json!("not_possible"), &Value::Null)
    );
    assert_eq!(
        tiles["year_compare"],
        json!({ "state": "ok", "missing": null, "value": "145.00", "stop_count": 2,
                "period": { "from": "2026-01-01", "to": "2026-12-31", "since": null },
                "compared": { "from": "2025-01-01", "to": "2025-03-08", "paid_total": "0.00",
                              "stop_count": 0 } })
    );
    // Whatever is known of the year: a vehicle without costs has no such tile.
    assert_eq!(
        (
            &tiles["cost_per_km"]["state"],
            &tiles["cost_per_km"]["value"]
        ),
        (&json!("not_possible"), &Value::Null)
    );

    // The first discount brings its tile: 2 of 40.
    let changes = json!({ "coupon_per_l": "0.05" });
    s.stop("2023-03-02", Some("9000"), "40", changes).await;
    let tile = &s.tiles("2026-03-08").await["savings"];
    let year = json!({ "from": "2026-01-01", "to": "2026-12-31", "since": null });
    assert_eq!(
        tile,
        &json!({ "state": "ok", "missing": null, "period": year, "value": "0.00",
                 "discount_total": "0.00", "rest_total": "0.00", "saved_percent": "0.0" })
    );
    let tile = &s.tiles("2023-12-31").await["savings"];
    assert_eq!(
        (
            &tile["value"],
            &tile["saved_percent"],
            &tile["period"]["since"]
        ),
        (&json!("2.00"), &json!("5.0"), &json!("2023-03-02"))
    );

    // The first cost brings them.
    s.cost("2026-02-01", Some("300")).await;
    let tiles = s.tiles("2026-03-08").await;
    let year = json!({ "from": "2026-01-01", "to": "2026-12-31", "since": null });
    assert_eq!(
        tiles["costs_year"],
        json!({ "state": "ok", "missing": null, "period": year, "value": "445.00", "year": 2026,
                "fuel_total": "145.00", "other_total": "300.00" })
    );
    assert_eq!(
        tiles["cost_per_km"],
        json!({ "state": "ok", "missing": null, "period": year, "value": "0.40", "year": 2026,
                "driven_km": "1100" })
    );
}

/// An app of another release: without `tiles` the answer is the old one, and an unknown ID costs nothing else.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn old_and_new_apps_get_what_they_ask_for(pool: PgPool) {
    let s = setup(pool).await;
    s.seed().await;
    let old = s.get("summary?today=2026-03-08").await;
    assert_eq!(old.get("tiles"), None);
    for (asked, ids) in [
        ("", vec![]),
        ("from_the_future", vec![]),
        (
            "price,from_the_future,per_tank,price",
            vec!["per_tank", "price"],
        ),
        (
            "fuel_per_100,last_30_days",
            vec!["fuel_per_100", "last_30_days"],
        ),
    ] {
        let mut new = s
            .get(&format!("summary?today=2026-03-08&tiles={asked}"))
            .await;
        let tiles = new.as_object_mut().unwrap().remove("tiles").unwrap();
        let mut found: Vec<_> = tiles.as_object().unwrap().keys().collect();
        found.sort();
        assert_eq!(found, ids, "{asked}");
        assert_eq!(new, old, "everything else stays");
    }
}

/// The tiles are about the vehicle: every role gets the same, nobody else gets any, and the archive changes nothing.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn who_sees_the_vehicle_sees_its_tiles(pool: PgPool) {
    let s = setup(pool).await;
    s.seed().await;
    s.cost("2026-01-15", Some("600")).await;
    let path = format!("summary?today=2026-03-08&tiles={ALL}");
    let mut own = s.get(&path).await["tiles"].take();
    let mut tokens = Vec::new();
    for role in ["member", "read_only"] {
        let user = create_user(&s.pool, role, PASSWORD, NewUser::default()).await;
        sqlx::query("INSERT INTO vehicle_members (vehicle_id, user_id, role) VALUES ($1, $2, $3)")
            .bind(s.vehicle)
            .bind(user)
            .bind(role)
            .execute(&s.pool)
            .await
            .unwrap();
        tokens.push(login(&s.app, role, PASSWORD).await);
    }
    create_user(&s.pool, "stranger", PASSWORD, NewUser::default()).await;
    let stranger = login(&s.app, "stranger", PASSWORD).await;

    let everybody = async |own: &serde_json::Value| {
        for token in &tokens {
            let reply = s.reply(token, &path).await;
            reply.assert(StatusCode::OK);
            assert_eq!(&reply.json["tiles"], own);
        }
        let reply = s.reply(&stranger, &path).await;
        reply.assert(StatusCode::NOT_FOUND);
        assert_eq!(reply.json.get("tiles"), None);
    };
    everybody(&own).await;

    let today = time::OffsetDateTime::now_utc().date().to_string();
    let version: i32 = sqlx::query_scalar("SELECT version FROM vehicles WHERE id = $1")
        .bind(s.vehicle)
        .fetch_one(&s.pool)
        .await
        .unwrap();
    let sold = json!({ "version": version, "reason": "sold", "date": today });
    s.post("archive", &sold).await.assert(StatusCode::OK);
    // Its last month is over, not "so far".
    for point in own["fuel_month"]["points"].as_array_mut().unwrap() {
        point["running"] = json!(false);
    }
    assert_eq!(s.get(&path).await["tiles"], own);
    everybody(&own).await;
}
