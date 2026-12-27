//! The fuel stations of OpenStreetMap: loading the file, and finding them on the map
//! (`GET /vehicles/{id}/map-stations`). The role matrix is in `tests/server/vehicles.rs`; when a station
//! is one of the vehicle's own has unit tests in `src/stations.rs`.

use crate::common;

use std::{io::Write, path::PathBuf};

use axum::{
    Router,
    http::{Method, StatusCode},
};
use flate2::{Compression, write::GzEncoder};
use gefuel::station_file::{self, LoadError};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use common::{NewUser, Reply, app, call, create_user, get_as, login};

const PASSWORD: &str = "correct horse battery";

const ALPHA: &str =
    "S\tnode/1\tAlpha Fuel\tAlpha\tMain Street 1\t8000\tZürich\t\tCH\t47370000\t8540000";
const BETA: &str = "S\tway/2\tBeta\t\t\t\t\tWil\tCH\t47460000\t9040000";
const NAMELESS: &str = "S\tnode/3\t\t\t\t\t\tWil\tCH\t47461000\t9041000";
const ZURICH: &str = "P\tnode/10\t1\tZürich\tZurich|Zurigo\tCH\t47374000\t8541000\t400000";
const WIL: &str = "P\tnode/11\t2\tWil\t\tCH\t47462000\t9048000\t24000";
const WILEN: &str = "P\tnode/12\t3\tWilen\t\tCH\t47450000\t9030000\t";

/// A file of its own that goes at the end of the test.
struct TestFile(PathBuf);

impl Drop for TestFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn file(bytes: &[u8]) -> TestFile {
    let path = std::env::temp_dir().join(format!("gefuel-stations-{}.gz", Uuid::now_v7()));
    std::fs::write(&path, bytes).unwrap();
    TestFile(path)
}

fn gzip(text: &str) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(text.as_bytes()).unwrap();
    encoder.finish().unwrap()
}

fn text(version: &str, stations: &[&str], places: &[&str]) -> String {
    let head = format!(
        "gefuel-stations\t1\t{version}\t{}\t{}\tODbL",
        stations.len(),
        places.len()
    );
    let lines: Vec<&str> = [head.as_str()]
        .into_iter()
        .chain(stations.iter().copied())
        .chain(places.iter().copied())
        .collect();
    lines.join("\n") + "\n"
}

async fn load(pool: &PgPool, version: &str, stations: &[&str], places: &[&str]) -> bool {
    let file = file(&gzip(&text(version, stations, places)));
    station_file::load(pool, &file.0).await.unwrap()
}

async fn ids(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar("SELECT osm_id FROM stations UNION ALL SELECT osm_id FROM places ORDER BY 1")
        .fetch_all(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_newer_file_replaces_what_is_loaded(pool: PgPool) {
    assert!(load(&pool, "2026-12-01", &[ALPHA, BETA], &[ZURICH]).await);
    assert_eq!(ids(&pool).await, ["node/1", "node/10", "way/2"]);
    // The same date, and an older one.
    assert!(!load(&pool, "2026-12-01", &[ALPHA], &[]).await);
    assert!(!load(&pool, "2026-11-30", &[ALPHA], &[]).await);

    let renamed = ALPHA.replace("Alpha Fuel", "Gamma \\ Fuel");
    assert!(load(&pool, "2026-12-02", &[&renamed, NAMELESS], &[ZURICH, WIL]).await);
    assert_eq!(ids(&pool).await, ["node/1", "node/10", "node/11", "node/3"]);
    let name: String = sqlx::query_scalar("SELECT name FROM stations WHERE osm_id = 'node/1'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, "Gamma \\ Fuel");
    let known: (String, i32, i32) =
        sqlx::query_as("SELECT version::text, stations, places FROM station_data")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(known, ("2026-12-02".to_owned(), 2, 2));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_broken_file_changes_nothing(pool: PgPool) {
    load(&pool, "2026-12-01", &[ALPHA], &[ZURICH]).await;
    let good = text("2026-12-02", &[ALPHA, BETA], &[ZURICH]);
    let whole = gzip(&good);
    for (what, bytes) in [
        ("empty", Vec::new()),
        ("no gzip", good.clone().into_bytes()),
        ("half", whole[..whole.len() / 2].to_vec()),
        ("without its end", whole[..whole.len() - 4].to_vec()),
        ("a line less", gzip(&good.replace(&format!("{BETA}\n"), ""))),
        ("an unknown line", gzip(&(good.clone() + "X\t1\n"))),
        ("twice the same", gzip(&good.replace("way/2", "node/1"))),
        (
            "another format",
            gzip(&good.replace("stations\t1", "stations\t2")),
        ),
    ] {
        let file = file(&bytes);
        assert!(station_file::load(&pool, &file.0).await.is_err(), "{what}");
        assert_eq!(ids(&pool).await, ["node/1", "node/10"], "{what}");
    }
    let missing = station_file::load(&pool, std::path::Path::new("/nowhere/stations.gz")).await;
    assert!(matches!(missing, Err(LoadError::Read(_))));
}

struct Setup {
    app: Router,
    token: String,
    vehicle: Uuid,
}

impl Setup {
    async fn get(&self, query: &str) -> Reply {
        let path = format!("/api/v1/vehicles/{}/map-stations{query}", self.vehicle);
        get_as(&path, &self.token).send(&self.app).await
    }

    async fn found(&self, query: &str) -> Value {
        let reply = self.get(query).await;
        reply.assert(StatusCode::OK);
        reply.json
    }

    async fn stop(&self, day: u8, station: &Value) {
        let mut body = json!({
            "occurred_at": format!("2026-03-{day:02}T08:00:00+01:00"), "odometer_km": null,
            "volume_l": "40", "price_entry": "total", "pump_total": "80.00"
        });
        for (key, value) in station.as_object().unwrap() {
            body[key] = value.clone();
        }
        call(
            Method::POST,
            &format!("/api/v1/vehicles/{}/fuel-stops", self.vehicle),
        )
        .token(&self.token)
        .json(&body)
        .send(&self.app)
        .await
        .assert(StatusCode::CREATED);
    }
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
    let app = app(pool);
    let token = login(&app, "owner", PASSWORD).await;
    Setup {
        app,
        token,
        vehicle,
    }
}

fn each<'a>(list: &'a Value, key: &str) -> Vec<&'a str> {
    let list = list.as_array().unwrap();
    list.iter().map(|one| one[key].as_str().unwrap()).collect()
}

const AREA: &str = "?south=47&west=8&north=48&east=9.5";

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_area_shows_its_stations_with_the_vehicles_own_names(pool: PgPool) {
    load(&pool, "2026-12-01", &[ALPHA, BETA, NAMELESS], &[]).await;
    let s = setup(pool).await;
    let found = s.found(AREA).await;
    // The middle is at 47.5, 8.75.
    assert_eq!(
        each(&found["stations"], "osm_id"),
        ["node/1", "way/2", "node/3"]
    );
    assert_eq!(found["more"], false);
    assert_eq!(
        found["stations"][0],
        json!({
            "osm_id": "node/1", "name": "Alpha Fuel", "brand": "Alpha", "street": "Main Street 1",
            "postcode": "8000", "town": "Zürich", "nearby": null, "country": "CH",
            "lat": "47.37", "lon": "8.54", "own": null
        })
    );
    assert_eq!(found["stations"][2]["name"], Value::Null);

    s.stop(
        1,
        &json!({ "station_name": "My pump", "station_osm_id": "node/1",
                       "station_lat": "47.37", "station_lon": "8.54" }),
    )
    .await;
    // About 90 m from Beta, logged before there was a map.
    s.stop(
        2,
        &json!({ "station_name": "Old", "station_lat": "47.4608", "station_lon": "9.04" }),
    )
    .await;
    let found = s.found(AREA).await;
    let own = &found["stations"][0]["own"];
    assert_eq!(
        (&own["same"], &own["station"]["name"]),
        (&json!(true), &json!("My pump"))
    );
    let own = &found["stations"][1]["own"];
    assert_eq!(
        (&own["same"], &own["station"]["name"]),
        (&json!(false), &json!("Old"))
    );

    let found = s.found("?south=47.4&west=9&north=47.5&east=9.1").await;
    assert_eq!(found["stations"].as_array().unwrap().len(), 2);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_area_is_limited_and_checked(pool: PgPool) {
    sqlx::query(
        "INSERT INTO stations (osm_id, country, lat, lon, search)
         SELECT 'node/' || n, 'CH', 47000000 + n, 8000000, '' FROM generate_series(1, 301) n",
    )
    .execute(&pool)
    .await
    .unwrap();
    let s = setup(pool).await;
    let found = s.found("?south=47&west=8&north=47.001&east=8").await;
    assert_eq!(found["stations"].as_array().unwrap().len(), 300);
    assert_eq!(found["more"], true);
    for (query, field, code) in [
        ("", "south", "required"),
        ("?south=x&west=8&north=48&east=9", "south", "invalid"),
        ("?south=47&west=181&north=48&east=9", "west", "out_of_range"),
        ("?south=47&west=8&north=46&east=9", "north", "out_of_range"),
        ("?south=47&west=8&north=48&east=14.1", "east", "too_large"),
        ("?south=47&west=8&north=48&east=9&x=1", "query", "invalid"),
    ] {
        let reply = s.get(query).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.json["errors"][0],
            json!({ "field": field, "code": code }),
            "{query}"
        );
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_search_finds_places_and_stations(pool: PgPool) {
    load(
        &pool,
        "2026-12-01",
        &[ALPHA, BETA, NAMELESS],
        &[WILEN, WIL, ZURICH],
    )
    .await;
    let s = setup(pool).await;
    for (query, places, stations) in [
        ("q=wil", vec!["Wil", "Wilen"], vec!["way/2", "node/3"]),
        ("q=zur", vec!["Zürich"], vec!["node/1"]),
        ("q=Zurigo", vec!["Zürich"], vec![]),
        ("q=main%20alpha", vec![], vec!["node/1"]),
        (
            "q=wil&lat=47.462&lon=9.042",
            vec!["Wil", "Wilen"],
            vec!["node/3", "way/2"],
        ),
        // Only words are searched, whatever else is typed.
        ("q=%27wil%27%20%7C%20%21zur:*", vec![], vec![]),
        ("q=w", vec![], vec![]),
        ("q=%27%5C", vec![], vec![]),
        ("q=nowhere", vec![], vec![]),
    ] {
        let found = s.found(&format!("/search?{query}")).await;
        assert_eq!(each(&found["places"], "name"), places, "{query}");
        assert_eq!(each(&found["stations"], "osm_id"), stations, "{query}");
    }
    let found = s.found("/search?q=zur").await;
    assert_eq!(
        found["places"][0],
        json!({ "name": "Zürich", "kind": "city", "country": "CH", "lat": "47.374", "lon": "8.541" })
    );
    let long = format!("/search?q={}", "x".repeat(101));
    for (query, field, code) in [
        ("/search", "q", "required"),
        (long.as_str(), "q", "too_long"),
        ("/search?q=wil&lat=47", "lon", "required"),
    ] {
        let reply = s.get(query).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.json["errors"][0],
            json!({ "field": field, "code": code }),
            "{query}"
        );
    }
}
