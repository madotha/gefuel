//! The stations of a vehicle (`GET /vehicles/{id}/stations`) through the API. The role
//! matrix is in `tests/server/vehicles.rs`; the grouping rules themselves have unit tests in
//! `src/stations.rs`, here they are checked with real stops.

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

struct Setup {
    pool: PgPool,
    app: Router,
    token: String,
    owner: Uuid,
    vehicle: Uuid,
}

async fn seed_vehicle(pool: &PgPool, owner: Uuid, name: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO vehicles (owner_id, name, fuel_type, currency)
         VALUES ($1, $2, 'petrol', 'CHF') RETURNING id",
    )
    .bind(owner)
    .bind(name)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn setup(pool: PgPool) -> Setup {
    let owner = create_user(&pool, "owner", PASSWORD, NewUser::default()).await;
    let vehicle = seed_vehicle(&pool, owner, "Vehicle").await;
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
    async fn stations_of(&self, vehicle: Uuid, query: &str) -> Reply {
        get_as(
            &format!("/api/v1/vehicles/{vehicle}/stations{query}"),
            &self.token,
        )
        .send(&self.app)
        .await
    }

    async fn stations(&self, query: &str) -> Value {
        let reply = self.stations_of(self.vehicle, query).await;
        reply.assert(StatusCode::OK);
        let mut stations = reply.json;
        // Another one every time: `the_stops_of_a_station` looks at it.
        for station in stations.as_array_mut().unwrap() {
            assert!(
                station
                    .as_object_mut()
                    .unwrap()
                    .remove("last_stop_id")
                    .is_some()
            );
        }
        stations
    }

    async fn history(&self, query: &str) -> Value {
        let path = format!("/api/v1/vehicles/{}/history{query}", self.vehicle);
        let reply = get_as(&path, &self.token).send(&self.app).await;
        reply.assert(StatusCode::OK);
        reply.json
    }

    /// A stop on a day of March 2026 (no odometer), with the station's name and place.
    async fn stop_on(
        &self,
        vehicle: Uuid,
        day: u8,
        name: &str,
        pin: Option<(&str, &str)>,
    ) -> Value {
        let mut body = json!({
            "occurred_at": format!("2026-03-{day:02}T08:00:00+01:00"), "odometer_km": null,
            "volume_l": "40", "price_entry": "total", "pump_total": "80.00",
            "station_name": name
        });
        if let Some((lat, lon)) = pin {
            body["station_lat"] = json!(lat);
            body["station_lon"] = json!(lon);
        }
        let reply = call(
            Method::POST,
            &format!("/api/v1/vehicles/{vehicle}/fuel-stops"),
        )
        .token(&self.token)
        .json(&body)
        .send(&self.app)
        .await;
        reply.assert(StatusCode::CREATED);
        reply.json
    }

    async fn stop(&self, day: u8, name: &str, pin: Option<(&str, &str)>) -> Value {
        self.stop_on(self.vehicle, day, name, pin).await
    }
}

fn entry(name: &str, visits: u64, last: &str, pin: Option<(&str, &str)>) -> Value {
    json!({
        "name": name, "visits": visits, "last_visit": last,
        "lat": pin.map(|p| p.0), "lon": pin.map(|p| p.1), "osm_id": null,
        "last_price_per_l": "2.000", "last_currency": "CHF", "last_price_date": last, "last_fuel_type": null,
        "last_fuel_type_other": null, "motorway": null
    })
}

/// Free every time: a station without a price.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_station_with_free_fuel_only_has_no_price(pool: PgPool) {
    let s = setup(pool).await;
    s.stop(1, "Garage", None).await;
    sqlx::query(
        "UPDATE fuel_stops SET pump_total = 0, pump_price_per_l = 0, paid_total = 0, paid_total_vehicle = 0",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    let mut expected = entry("Garage", 1, "2026-03-01", None);
    expected["last_price_per_l"] = Value::Null;
    expected["last_currency"] = Value::Null;
    expected["last_price_date"] = Value::Null;
    assert_eq!(s.stations("").await, json!([expected]));
}

fn field_error(reply: &Reply) -> (&str, &str) {
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    (
        reply.json["errors"][0]["field"].as_str().unwrap(),
        reply.json["errors"][0]["code"].as_str().unwrap(),
    )
}

const A: (&str, &str) = ("47.000000", "8.000000");
const NEAR_A: (&str, &str) = ("47.002000", "8.000500");
const FAR_A: (&str, &str) = ("47.020000", "8.000000");

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_vehicle_without_named_stations(pool: PgPool) {
    let s = setup(pool).await;
    assert_eq!(s.stations("").await, json!([]));
    // A stop without a station adds nothing.
    let reply = call(
        Method::POST,
        &format!("/api/v1/vehicles/{}/fuel-stops", s.vehicle),
    )
    .token(&s.token)
    .json(&json!({
        "occurred_at": "2026-03-02T08:00:00+01:00", "odometer_km": null, "volume_l": "40",
        "price_entry": "total", "pump_total": "80.00"
    }))
    .send(&s.app)
    .await;
    reply.assert(StatusCode::CREATED);
    assert_eq!(s.stations("").await, json!([]));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn spellings_are_one_station_with_the_newest_spelling_and_place(pool: PgPool) {
    let s = setup(pool).await;
    s.stop(1, "alpha  fuel", Some(A)).await;
    s.stop(2, "Alpha Fuel", None).await;
    s.stop(3, "ALPHA FUEL", Some(NEAR_A)).await;
    s.stop(4, "Beta", None).await;
    assert_eq!(
        s.stations("").await,
        json!([
            entry("ALPHA FUEL", 3, "2026-03-03", Some(("47.002", "8.0005"))),
            entry("Beta", 1, "2026-03-04", None),
        ])
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_same_name_in_two_places_is_two_stations(pool: PgPool) {
    let s = setup(pool).await;
    s.stop(1, "Alpha", Some(A)).await;
    s.stop(2, "Alpha", Some(FAR_A)).await;
    s.stop(3, "Alpha", Some(NEAR_A)).await;
    s.stop(4, "Alpha", None).await;
    s.stop(5, "Alpha", Some(FAR_A)).await;
    // Days 1 and 3 are about 230 m apart, day 2 and 5 are the other place, 2.2 km away.
    // Day 4 is a day from the newest of each: with equal gaps and equal size the older
    // place takes it. Coordinates come back as stored, without trailing zeros.
    assert_eq!(
        s.stations("").await,
        json!([
            entry("Alpha", 3, "2026-03-04", Some(("47.002", "8.0005"))),
            entry("Alpha", 2, "2026-03-05", Some(("47.02", "8"))),
        ])
    );
    assert_eq!(
        s.stations("?q=alpha&limit=1")
            .await
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_stop_without_coordinates_joins_the_nearest_in_time(pool: PgPool) {
    let s = setup(pool).await;
    s.stop(1, "Alpha", Some(A)).await;
    s.stop(2, "Alpha", None).await;
    s.stop(9, "Alpha", None).await;
    s.stop(10, "Alpha", Some(FAR_A)).await;
    assert_eq!(
        s.stations("").await,
        json!([
            entry("Alpha", 2, "2026-03-10", Some(("47.02", "8"))),
            entry("Alpha", 2, "2026-03-02", Some(("47", "8"))),
        ])
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn deleted_stops_do_not_count(pool: PgPool) {
    let s = setup(pool).await;
    s.stop(1, "Alpha", None).await;
    let second = s.stop(2, "Alpha", None).await;
    let only = s.stop(3, "Gone Fuel", None).await;
    for stop in [&second, &only] {
        call(
            Method::DELETE,
            &format!(
                "/api/v1/vehicles/{}/fuel-stops/{}",
                s.vehicle,
                stop["id"].as_str().unwrap()
            ),
        )
        .token(&s.token)
        .send(&s.app)
        .await
        .assert(StatusCode::NO_CONTENT);
    }
    assert_eq!(
        s.stations("").await,
        json!([entry("Alpha", 1, "2026-03-01", None)])
    );
}

/// The history of one station: by the rule of the list, not by the name alone.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_stops_of_a_station(pool: PgPool) {
    let s = setup(pool).await;
    let here = Some(("47", "8"));
    let first = s.stop(1, "Alpha", here).await;
    let far = s.stop(2, "Alpha", Some(("47.02", "8"))).await;
    let last = s.stop(3, "ALPHA", here).await;
    s.stop(4, "Beta", None).await;
    let unnamed = s.stop(5, "", None).await;
    let elsewhere = seed_vehicle(&s.pool, s.owner, "Other").await;
    let foreign = s.stop_on(elsewhere, 6, "Alpha", here).await;
    let cost = json!({
        "occurred_at": "2026-03-03T09:00:00+01:00", "category": "other", "title": "Alpha", "amount": "5.00"
    });
    call(
        Method::POST,
        &format!("/api/v1/vehicles/{}/costs", s.vehicle),
    )
    .token(&s.token)
    .json(&cost)
    .send(&s.app)
    .await
    .assert(StatusCode::CREATED);
    let id = |stop: &Value| stop["id"].as_str().unwrap().to_owned();
    let ids = |page: &Value| -> Vec<String> {
        let entries = page["entries"].as_array().unwrap();
        entries
            .iter()
            .map(|entry| id(&entry["fuel_stop"]))
            .collect()
    };

    let listed = s.stations_of(s.vehicle, "").await.json;
    assert_eq!(listed[0]["last_stop_id"], last["id"]);
    // Whichever of its stops stands for the station.
    for of in [&first, &last] {
        let page = s.history(&format!("?station={}", id(of))).await;
        assert_eq!(ids(&page), [id(&last), id(&first)]);
        assert_eq!(page["station"], "ALPHA");
        assert_eq!(page["matching"]["stop_count"], 2);
        assert_eq!(page["matching"]["cost_count"], 0);
        assert_eq!(page["has_costs"], true);
    }
    assert_eq!(
        ids(&s.history(&format!("?station={}", id(&far))).await),
        [id(&far)]
    );
    let months = s.history(&format!("/months?station={}", id(&last))).await;
    assert_eq!(months[0]["stop_count"], 2);
    assert_eq!(months[0]["cost_count"], 0);
    // With the other filters, and in pages.
    let none = s
        .history(&format!("?station={}&year=2025", id(&last)))
        .await;
    assert_eq!(ids(&none), Vec::<String>::new());
    assert_eq!(none["station"], "ALPHA");
    let page = s.history(&format!("?station={}&limit=1", id(&last))).await;
    let cursor = page["next_cursor"].as_str().unwrap();
    let rest = s
        .history(&format!("?station={}&before={cursor}", id(&last)))
        .await;
    assert_eq!(ids(&rest), [id(&first)]);

    // Nothing of another vehicle, and nothing for a stop without a station.
    for of in [id(&foreign), id(&unnamed), Uuid::now_v7().to_string()] {
        let page = s.history(&format!("?station={of}")).await;
        assert_eq!(ids(&page), Vec::<String>::new());
        assert_eq!(page["station"], Value::Null);
    }

    // The stop that stands for the station is deleted from the very list: the others stay.
    let path = format!("/api/v1/vehicles/{}/fuel-stops/{}", s.vehicle, id(&last));
    let request = call(Method::DELETE, &path).token(&s.token);
    request.send(&s.app).await.assert(StatusCode::NO_CONTENT);
    let page = s.history(&format!("?station={}", id(&last))).await;
    assert_eq!(ids(&page), [id(&first)]);
    assert_eq!(page["matching"]["stop_count"], 1);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn other_vehicles_stations_stay_apart(pool: PgPool) {
    let s = setup(pool).await;
    let other = seed_vehicle(&s.pool, s.owner, "Other").await;
    s.stop(1, "Alpha", None).await;
    s.stop_on(other, 2, "Alpha", None).await;
    s.stop_on(other, 3, "Secret Fuel", None).await;
    assert_eq!(
        s.stations("").await,
        json!([entry("Alpha", 1, "2026-03-01", None)])
    );
    // Another user's vehicle is not found, as everywhere.
    let stranger = create_user(&s.pool, "stranger", PASSWORD, NewUser::default()).await;
    let theirs = seed_vehicle(&s.pool, stranger, "Theirs").await;
    s.stations_of(theirs, "")
        .await
        .assert(StatusCode::NOT_FOUND);
}

/// Everyone a vehicle is shared with sees the list that all its stops make.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn members_and_readers_see_the_same_list(pool: PgPool) {
    let s = setup(pool).await;
    let member = create_user(&s.pool, "member", PASSWORD, NewUser::default()).await;
    let reader = create_user(&s.pool, "reader", PASSWORD, NewUser::default()).await;
    for (user, role) in [(member, "member"), (reader, "read_only")] {
        sqlx::query("INSERT INTO vehicle_members (vehicle_id, user_id, role) VALUES ($1, $2, $3)")
            .bind(s.vehicle)
            .bind(user)
            .bind(role)
            .execute(&s.pool)
            .await
            .unwrap();
    }
    s.stop(1, "Alpha", None).await;
    // The member's own stop.
    let member_token = login(&s.app, "member", PASSWORD).await;
    let newest = call(
        Method::POST,
        &format!("/api/v1/vehicles/{}/fuel-stops", s.vehicle),
    )
    .token(&member_token)
    .json(&json!({
        "occurred_at": "2026-03-02T08:00:00+01:00", "odometer_km": null, "volume_l": "40",
        "price_entry": "total", "pump_total": "80.00", "station_name": "alpha"
    }))
    .send(&s.app)
    .await;
    newest.assert(StatusCode::CREATED);
    let mut expected = json!([entry("alpha", 2, "2026-03-02", None)]);
    expected[0]["last_stop_id"] = newest.json["id"].clone();
    let reader_token = login(&s.app, "reader", PASSWORD).await;
    for token in [&s.token, &member_token, &reader_token] {
        let reply = get_as(&format!("/api/v1/vehicles/{}/stations", s.vehicle), token)
            .send(&s.app)
            .await;
        reply.assert(StatusCode::OK);
        assert_eq!(reply.json, expected);
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_query_filters_by_part_of_the_name(pool: PgPool) {
    let s = setup(pool).await;
    s.stop(1, "Alpha 100% Fuel", None).await;
    s.stop(2, "Alpha_Fuel", None).await;
    s.stop(3, "AlphaXFuel", None).await;
    s.stop(4, "Beta \\ Stop", None).await;
    s.stop(5, "Dörfler Tank", None).await;
    let names = |found: Value| -> Vec<String> {
        found
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(names(s.stations("?q=alpha").await).len(), 3);
    assert_eq!(names(s.stations("?q=ALPHA%20%20FU").await).len(), 0);
    assert_eq!(
        names(s.stations("?q=100%25%20%20FU").await),
        ["Alpha 100% Fuel"]
    );
    assert_eq!(names(s.stations("?q=100%25").await), ["Alpha 100% Fuel"]);
    assert_eq!(names(s.stations("?q=%25").await), ["Alpha 100% Fuel"]);
    assert_eq!(names(s.stations("?q=_").await), ["Alpha_Fuel"]);
    assert_eq!(names(s.stations("?q=a_f").await), ["Alpha_Fuel"]);
    assert_eq!(names(s.stations("?q=%5C").await), ["Beta \\ Stop"]);
    assert_eq!(names(s.stations("?q=D%C3%96RFLER").await), ["Dörfler Tank"]);
    assert_eq!(names(s.stations("?q=nothing").await).len(), 0);
    assert_eq!(names(s.stations("?q=").await).len(), 5);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_limit_is_one_to_a_hundred_and_five_by_default(pool: PgPool) {
    let s = setup(pool).await;
    for day in 1..=22u8 {
        s.stop(day.min(28), &format!("Station {day:02}"), None)
            .await;
    }
    let count = |found: Value| found.as_array().unwrap().len();
    assert_eq!(count(s.stations("").await), 5);
    assert_eq!(count(s.stations("?limit=1").await), 1);
    assert_eq!(count(s.stations("?limit=21").await), 21);
    assert_eq!(count(s.stations("?limit=100").await), 22);
    // The newest first among equal visits.
    let found = s.stations("?limit=2").await;
    assert_eq!(found[0]["name"], "Station 22");
    assert_eq!(found[1]["name"], "Station 21");
    for (query, code) in [
        ("?limit=0", "out_of_range"),
        ("?limit=101", "out_of_range"),
        ("?limit=-1", "invalid"),
        ("?limit=x", "invalid"),
        ("?limit=", "invalid"),
    ] {
        let reply = s.stations_of(s.vehicle, query).await;
        assert_eq!(field_error(&reply), ("limit", code), "{query}");
    }
    let long = "x".repeat(101);
    let reply = s.stations_of(s.vehicle, &format!("?q={long}")).await;
    assert_eq!(field_error(&reply), ("q", "too_long"));
    let reply = s.stations_of(s.vehicle, "?other=1").await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
}
