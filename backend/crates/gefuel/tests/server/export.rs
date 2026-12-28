//! The CSV of one vehicle and the JSON backup (architecture, section 5 "Export").
//!
//! The access matrix of the CSV route is in `vehicles.rs`. The golden files in
//! `tests/golden/` are the formats' contract: change them only on purpose
//! (a failing test writes `<name>.new` beside the file; read the difference, then rename it).

use crate::common;

use std::path::PathBuf;

use axum::{
    Router,
    body::{Body, HttpBody},
    http::{StatusCode, header},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use common::{NewUser, app, call, create_user, get_as, login};

const PASSWORD: &str = "correct horse battery";
const SCHEMA: &str = include_str!("../../../../schema/gefuel-backup.v1.schema.json");

/// The sizes of the chunks a body arrives in.
async fn chunks(body: Body) -> Vec<usize> {
    let mut body = std::pin::pin!(body);
    let mut sizes = Vec::new();
    while let Some(frame) = std::future::poll_fn(|cx| body.as_mut().poll_frame(cx)).await {
        if let Ok(data) = frame.unwrap().into_data() {
            sizes.push(data.len());
        }
    }
    sizes
}

// ---------------------------------------------------------------------------
// Seeding

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name)
}

/// Compares with a golden file. A difference (or a missing file) writes the new text next to it as
/// `<name>.new` and fails: read the difference, and rename the file if the change is meant.
#[track_caller]
fn golden(name: &str, actual: &[u8]) {
    let path = golden_path(name);
    let expected = std::fs::read(&path).unwrap_or_default();
    if actual != expected.as_slice() {
        std::fs::write(golden_path(&format!("{name}.new")), actual).unwrap();
        panic!(
            "{name} differs from what the export writes (the new text is in {name}.new):\n{}",
            String::from_utf8_lossy(actual)
        );
    }
}

/// A stop with every column; the defaults are a plain stop in the vehicle's currency.
struct Stop {
    id: &'static str,
    occurred_at: &'static str,
    local_date: &'static str,
    offset: i16,
    odometer: Option<&'static str>,
    full: bool,
    missed: bool,
    volume: &'static str,
    entry: &'static str,
    pump_total: &'static str,
    price: &'static str,
    coupon: Option<&'static str>,
    paid_entry: &'static str,
    paid: &'static str,
    currency: &'static str,
    fx_rate: &'static str,
    fx_source: &'static str,
    fx_date: Option<&'static str>,
    paid_vehicle: &'static str,
    fuel: Option<&'static str>,
    fuel_other: Option<&'static str>,
    station: Option<&'static str>,
    pin: Option<(&'static str, &'static str)>,
    tags: Vec<&'static str>,
    note: Option<&'static str>,
    trip_a: Option<&'static str>,
    trip_b: Option<&'static str>,
    deleted: bool,
}

impl Stop {
    fn new(id: &'static str, occurred_at: &'static str, local_date: &'static str) -> Self {
        Self {
            id,
            occurred_at,
            local_date,
            offset: 0,
            odometer: Some("10000.0"),
            full: true,
            missed: false,
            volume: "40.000",
            entry: "total",
            pump_total: "80.000",
            price: "2.000",
            coupon: None,
            paid_entry: "calculated",
            paid: "80.000",
            currency: "CHF",
            fx_rate: "1",
            fx_source: "same",
            fx_date: None,
            paid_vehicle: "80.000",
            fuel: None,
            fuel_other: None,
            station: None,
            pin: None,
            tags: vec![],
            note: None,
            trip_a: None,
            trip_b: None,
            deleted: false,
        }
    }

    async fn insert(&self, pool: &PgPool, vehicle: Uuid) {
        sqlx::query(
            "INSERT INTO fuel_stops (
                 id, vehicle_id, occurred_at, local_date, utc_offset_minutes, odometer_km, is_full,
                 missed_previous, volume_l, price_entry, pump_total, pump_price_per_l, coupon_per_l,
                 paid_entry, paid_total, currency, fx_rate, fx_source, fx_rate_date,
                 paid_total_vehicle, fuel_type, fuel_type_other, station_name, station_lat,
                 station_lon, tags, note, deleted_at, created_at, updated_at, trip_a_km, trip_b_km)
             VALUES ($1::uuid, $2, $3::timestamptz, $4::date, $5, $6::numeric, $7, $8, $9::numeric,
                 $10, $11::numeric, $12::numeric, $13::numeric, $14, $15::numeric, $16,
                 $17::numeric, $18, $19::date, $20::numeric, $21, $22, $23, $24::numeric,
                 $25::numeric, $26, $27, CASE WHEN $28 THEN timestamptz '2026-04-01Z' END,
                 timestamptz '2026-03-09T10:00:00Z', timestamptz '2026-03-09T10:00:00Z',
                 $29::numeric, $30::numeric)",
        )
        .bind(self.id)
        .bind(vehicle)
        .bind(self.occurred_at)
        .bind(self.local_date)
        .bind(self.offset)
        .bind(self.odometer)
        .bind(self.full)
        .bind(self.missed)
        .bind(self.volume)
        .bind(self.entry)
        .bind(self.pump_total)
        .bind(self.price)
        .bind(self.coupon)
        .bind(self.paid_entry)
        .bind(self.paid)
        .bind(self.currency)
        .bind(self.fx_rate)
        .bind(self.fx_source)
        .bind(self.fx_date)
        .bind(self.paid_vehicle)
        .bind(self.fuel)
        .bind(self.fuel_other)
        .bind(self.station)
        .bind(self.pin.map(|p| p.0))
        .bind(self.pin.map(|p| p.1))
        .bind(&self.tags)
        .bind(self.note)
        .bind(self.deleted)
        .bind(self.trip_a)
        .bind(self.trip_b)
        .execute(pool)
        .await
        .unwrap();
    }
}

/// A vehicle with a fixed ID and fixed times.
async fn seed_vehicle(
    pool: &PgPool,
    id: &str,
    owner: Uuid,
    name: &str,
    vehicle_type: &str,
    currency: &str,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO vehicles (id, owner_id, name, vehicle_type, fuel_type, currency, created_at, updated_at)
         VALUES ($1::uuid, $2, $3, $4, 'petrol', $5, timestamptz '2026-01-01T09:00:00Z',
                 timestamptz '2026-01-02T09:00:00Z')
         RETURNING id",
    )
    .bind(id)
    .bind(owner)
    .bind(name)
    .bind(vehicle_type)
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

const V1: &str = "018f0000-0000-7000-8000-0000000000a1";
const V2: &str = "018f0000-0000-7000-8000-0000000000a2";
const V3: &str = "018f0000-0000-7000-8000-0000000000a3";
const V4: &str = "018f0000-0000-7000-8000-0000000000a4";

/// The stops of the golden vehicle: foreign currencies, a coupon, a partial fill, an unknown odometer,
/// a missed stop, text that needs quoting and text that looks like a formula, a deleted stop.
fn golden_stops() -> Vec<Stop> {
    let mut stops = vec![];
    // Newest first in the code on purpose: the export sorts them.
    let mut s = Stop::new(
        "018f0000-0000-7000-8000-000000000004",
        "2026-03-08T07:00:00Z",
        "2026-03-08",
    );
    s.odometer = None;
    s.missed = true;
    s.volume = "30.000";
    s.currency = "EUR";
    s.pump_total = "55.200";
    s.price = "1.840";
    s.paid = "55.200";
    s.fx_rate = "0.93410000";
    s.fx_source = "ecb";
    s.fx_date = Some("2026-03-06");
    s.paid_vehicle = "51.560";
    s.fuel = Some("other");
    s.fuel_other = Some("+E85");
    s.station = Some("=HYPERLINK(\"http://example.invalid\",\"x\")");
    s.tags = vec!["-1"];
    s.note = Some("@home");
    stops.push(s);

    // The garage filled it up for nothing.
    let mut s = Stop::new(
        "018f0000-0000-7000-8000-000000000006",
        "2026-03-09T07:00:00Z",
        "2026-03-09",
    );
    s.odometer = Some("11500");
    s.pump_total = "0";
    s.price = "0";
    s.paid = "0";
    s.paid_vehicle = "0";
    stops.push(s);

    let mut s = Stop::new(
        "018f0000-0000-7000-8000-000000000003",
        "2026-02-20T09:45:00Z",
        "2026-02-20",
    );
    s.odometer = Some("10900.5");
    s.volume = "30.303";
    s.entry = "unit";
    s.currency = "JPY";
    s.pump_total = "5000.000";
    s.price = "165.000";
    s.paid = "5000.000";
    s.fx_rate = "0.00600000";
    s.fx_source = "manual";
    s.paid_vehicle = "30.000";
    s.note = Some("-5 degrees");
    stops.push(s);

    let mut s = Stop::new(
        "018f0000-0000-7000-8000-000000000002",
        "2026-02-01T17:30:00Z",
        "2026-02-01",
    );
    s.offset = 60;
    s.odometer = Some("10500.5");
    s.trip_a = Some("500.5");
    s.trip_b = Some("12034.0");
    s.full = false;
    s.volume = "20.500";
    s.entry = "unit";
    s.pump_total = "38.930";
    s.price = "1.899";
    s.coupon = Some("0.0500");
    s.paid = "37.910";
    s.paid_vehicle = "37.910";
    s.tags = vec!["a;b", "back\\slash", "plain"];
    s.note = Some("Tank \"voll\", Kühlwasser\nauch nachgefüllt 😀");
    stops.push(s);

    let mut s = Stop::new(
        "018f0000-0000-7000-8000-000000000001",
        "2026-01-05T07:15:00Z",
        "2026-01-05",
    );
    s.offset = 60;
    s.station = Some("Müller, \"Tankstelle\" ⛽");
    s.pin = Some(("47.376900", "8.541700"));
    s.tags = vec!["winter", "work"];
    stops.push(s);

    let mut s = Stop::new(
        "018f0000-0000-7000-8000-000000000005",
        "2026-02-10T09:00:00Z",
        "2026-02-10",
    );
    s.note = Some("deleted, so not in any export");
    s.deleted = true;
    stops.push(s);
    stops
}

/// The costs of the golden vehicle, newest first: a foreign currency with every field, texts that
/// look like formulas, one without an amount, a deleted one.
async fn insert_golden_costs(pool: &PgPool) {
    sqlx::query(
        "INSERT INTO costs (id, vehicle_id, occurred_at, local_date, utc_offset_minutes, category,
             title, vendor, amount, currency, fx_rate, fx_source, fx_rate_date, amount_vehicle,
             odometer_km, period_from, period_until, warranty_until, warranty_km, tags, note,
             deleted_at, created_at, updated_at)
         SELECT c.*, timestamptz '2026-03-09T10:00:00Z', timestamptz '2026-03-09T10:00:00Z'
         FROM (VALUES
             ('018f0000-0000-7000-8000-0000000000c4'::uuid, $1::uuid, timestamptz '2026-03-07T10:00Z',
              date '2026-03-07', 0::smallint, 'fine', NULL, 'deleted, so not in any export', 40, 'CHF', 1,
              'same', NULL::date, 40, NULL::numeric, NULL::date, NULL::date, NULL::date,
              NULL::numeric, '{}'::text[], NULL, timestamptz '2026-04-01Z'),
             ('018f0000-0000-7000-8000-0000000000c3', $1::uuid, '2026-03-06T10:00Z', '2026-03-06', 0::smallint,
              'other', '=1+1', '+41 vendor', 12.5, 'CHF', 1, 'same', NULL, 12.5, NULL, NULL, NULL,
              NULL, NULL, '{-1}', '@home', NULL),
             ('018f0000-0000-7000-8000-0000000000c2', $1::uuid, '2026-02-28T23:30Z', '2026-03-01', 60::smallint,
              'service', NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL,
              '{}', NULL, NULL),
             ('018f0000-0000-7000-8000-0000000000c1', $1::uuid, '2026-01-10T17:00Z', '2026-01-10', 60::smallint,
              'tyres', 'Winterräder, \"neu\"', 'Garage Müller', 520, 'EUR', 0.9341, 'ecb', '2026-01-09',
              485.73, 10100.5, '2026-01-10', '2027-01-09', '2028-01-10', 50100, '{winter,a;b}',
              E'two\nlines', NULL)
         ) c",
    )
    .bind(V1)
    .execute(pool)
    .await
    .unwrap();
}

/// The plans of the golden vehicle: a contract for the owner only that the first cost completed, and one that
/// is deleted.
async fn insert_golden_plans(pool: &PgPool) {
    for sql in [
        "INSERT INTO plans (id, vehicle_id, kind, category, title, due_date, due_day, repeat_months,
             repeat_from, lead_days, amount, currency, provider, contract_number, term_start, term_end,
             term_day, notice_months, renew_months, owner_only, last_done_date, deleted_at, created_at,
             updated_at)
         SELECT p.id::uuid, v.id, 'contract', 'insurance', p.title, '2027-02-28', 31, 6, 'schedule', 45,
                390.5, 'EUR', 'Example \"AG\"', 'V-1', '2025-01-01', '2027-12-31', 31, 3, 12, true,
                '2026-01-10', p.deleted_at::timestamptz, '2026-01-01T09:00:00Z', '2026-01-10T09:00:00Z'
         FROM vehicles v, (VALUES
             ('018f0000-0000-7000-8000-0000000000d1', 'Liability', NULL),
             ('018f0000-0000-7000-8000-0000000000d2', 'deleted, so not in any export',
              '2026-04-01Z')) p(id, title, deleted_at)
         WHERE v.id = '018f0000-0000-7000-8000-0000000000a1'",
        "INSERT INTO plan_completions (cost_id, plan_id, automatic, ended)
         VALUES ('018f0000-0000-7000-8000-0000000000c1', '018f0000-0000-7000-8000-0000000000d1', true, false)",
    ] {
        sqlx::query(sql).execute(pool).await.unwrap();
    }
}

struct World {
    pool: PgPool,
    app: Router,
    owner: Uuid,
    friend: Uuid,
}

async fn world(pool: PgPool) -> World {
    let owner = create_user(&pool, "owner", PASSWORD, NewUser::default()).await;
    let friend = create_user(&pool, "friend", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    World {
        pool,
        app,
        owner,
        friend,
    }
}

impl World {
    /// The owner's golden vehicle (`V1`) with its stops and plates.
    async fn golden_vehicle(&self) {
        sqlx::query(
            "INSERT INTO vehicles (id, owner_id, name, fuel_type, tank_capacity_l, currency,
                 purchase_date, purchase_odometer_km, purchase_full_tank, created_at, updated_at)
             VALUES ($1::uuid, $2, 'Golf, \"Daily\"', 'diesel', 55, 'CHF', '2020-05-17', 12000.5, true,
                 timestamptz '2026-01-01T09:00:00Z', timestamptz '2026-01-02T09:00:00Z')",
        )
        .bind(V1)
        .bind(self.owner)
        .execute(&self.pool)
        .await
        .unwrap();
        for (position, plate, note) in [(0, "ZH 123 456", Some("summer")), (1, "ZH 654 321", None)]
        {
            sqlx::query("INSERT INTO vehicle_plates (vehicle_id, plate, note, position) VALUES ($1::uuid, $2, $3, $4)")
                .bind(V1)
                .bind(plate)
                .bind(note)
                .bind(position)
                .execute(&self.pool)
                .await
                .unwrap();
        }
        for stop in golden_stops() {
            stop.insert(&self.pool, V1.parse().unwrap()).await;
        }
        insert_golden_costs(&self.pool).await;
        insert_golden_plans(&self.pool).await;
    }

    async fn token(&self, name: &str) -> String {
        login(&self.app, name, PASSWORD).await
    }

    async fn csv(&self, vehicle: &str, token: &str) -> common::Reply {
        get_as(&format!("/api/v1/vehicles/{vehicle}/export.csv"), token)
            .send(&self.app)
            .await
    }

    async fn costs_csv(&self, vehicle: &str, token: &str) -> common::Reply {
        let path = format!("/api/v1/vehicles/{vehicle}/export-costs.csv");
        get_as(&path, token).send(&self.app).await
    }

    async fn backup(&self, token: &str) -> common::Reply {
        get_as("/api/v1/me/export.json", token)
            .send(&self.app)
            .await
    }
}

fn validate(backup: &Value) {
    let schema: Value = serde_json::from_str(SCHEMA).unwrap();
    let validator = jsonschema::validator_for(&schema).expect("the schema is valid");
    let errors: Vec<String> = validator
        .iter_errors(backup)
        .map(|error| format!("{}: {error}", error.instance_path()))
        .collect();
    assert!(errors.is_empty(), "does not match the schema: {errors:#?}");
}

/// The text of a backup with the two values that change with every export replaced.
fn stable(raw: &[u8]) -> String {
    let mut text = String::from_utf8(raw.to_vec()).unwrap();
    for (key, fixed) in [
        ("exported_at", "2026-12-22T12:00:00Z"),
        ("app_version", "VERSION"),
    ] {
        let start = text.find(&format!("\"{key}\":\"")).unwrap() + key.len() + 4;
        let end = start + text[start..].find('"').unwrap();
        text.replace_range(start..end, fixed);
    }
    text
}

// ---------------------------------------------------------------------------
// CSV

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_csv_is_the_golden_file(pool: PgPool) {
    let w = world(pool).await;
    w.golden_vehicle().await;
    let token = w.token("owner").await;
    let reply = w.csv(V1, &token).await;
    reply.assert(StatusCode::OK);
    golden("vehicle.csv", &reply.body);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_csv_download_headers(pool: PgPool) {
    let w = world(pool).await;
    w.golden_vehicle().await;
    let token = w.token("owner").await;
    let reply = w.csv(V1, &token).await;
    reply.assert(StatusCode::OK);
    let header = |name| reply.headers[name].to_str().unwrap().to_owned();
    assert_eq!(header("content-type"), "text/csv; charset=utf-8");
    assert_eq!(header("cache-control"), "no-store");
    assert_eq!(header("x-content-type-options"), "nosniff");
    let disposition = header("content-disposition");
    assert!(
        disposition.starts_with("attachment; filename=\"gefuel-golf-daily-")
            && disposition.ends_with(".csv\""),
        "{disposition}"
    );
    assert!(disposition.is_ascii());
    // Not a byte of the vehicle's name that needs escaping.
    assert!(!disposition[22..disposition.len() - 1].contains(['"', ',', ' ', '\r', '\n']));
    // UTF-8 with the byte order mark, lines end with CRLF.
    assert!(reply.body.starts_with("\u{feff}".as_bytes()));
    let text = String::from_utf8(reply.body.clone()).unwrap();
    assert!(text.ends_with("\r\n"));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_name_with_odd_characters_gives_a_plain_file_name(pool: PgPool) {
    let w = world(pool).await;
    for (id, name) in [
        (V1, "../../etc/passwd\r\nX-Evil: 1"),
        (V2, "\u{1F600}\u{1F600}"),
    ] {
        seed_vehicle(&w.pool, id, w.owner, name, "car", "CHF").await;
    }
    let token = w.token("owner").await;
    let mut names = vec![];
    for id in [V1, V2] {
        let reply = w.csv(id, &token).await;
        reply.assert(StatusCode::OK);
        assert!(reply.headers.get("x-evil").is_none());
        names.push(
            reply.headers["content-disposition"]
                .to_str()
                .unwrap()
                .to_owned(),
        );
    }
    assert!(names[0].starts_with("attachment; filename=\"gefuel-etc-passwd-x-evil-1-"));
    assert!(names[1].starts_with("attachment; filename=\"gefuel-vehicle-"));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_empty_vehicle_gives_only_the_header(pool: PgPool) {
    let w = world(pool).await;
    seed_vehicle(&w.pool, V1, w.owner, "Empty", "car", "CHF").await;
    let token = w.token("owner").await;
    let reply = w.csv(V1, &token).await;
    reply.assert(StatusCode::OK);
    golden("empty.csv", &reply.body);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn text_that_looks_like_a_formula_is_neutralised_in_text_columns_only(pool: PgPool) {
    let w = world(pool).await;
    w.golden_vehicle().await;
    let token = w.token("owner").await;
    let text = String::from_utf8(w.csv(V1, &token).await.body).unwrap();
    // The cells of the stop with the formulas (fuel name, station, tag, note).
    assert!(text.contains(",'+E85,"), "{text}");
    assert!(
        text.contains(",\"'=HYPERLINK(\"\"http://example.invalid\"\",\"\"x\"\")\","),
        "{text}"
    );
    assert!(text.contains(",'-1,'@home,,\r\n"), "{text}");
    assert!(text.contains(",'-5 degrees,,\r\n"), "{text}");
    // No cell of any column starts with a formula character: numbers are never touched, and
    // there are none to touch (every stored number is positive).
    let records = parse_csv(&text);
    for record in &records[1..] {
        for (column, cell) in record.iter().enumerate() {
            assert!(
                !cell.starts_with(['=', '+', '-', '@', '\t', '\r']),
                "column {column}: {cell:?}"
            );
        }
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_csv_of_the_costs_is_the_golden_file(pool: PgPool) {
    let w = world(pool).await;
    w.golden_vehicle().await;
    let token = w.token("owner").await;
    let reply = w.costs_csv(V1, &token).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.headers["content-type"], "text/csv; charset=utf-8");
    assert_eq!(reply.headers["cache-control"], "no-store");
    let disposition = reply.headers["content-disposition"].to_str().unwrap();
    assert!(
        disposition.starts_with("attachment; filename=\"gefuel-golf-daily-costs-20"),
        "{disposition}"
    );
    golden("costs.csv", &reply.body);
    // Only texts of people get the apostrophe; no cell of any column starts a formula.
    let records = parse_csv(std::str::from_utf8(&reply.body).unwrap());
    assert_eq!(records.len(), 4);
    let formulas = &records[3];
    for text in ["'=1+1", "'+41 vendor", "'-1", "'@home"] {
        assert!(formulas.iter().any(|cell| cell == text), "{text}");
    }
    for cell in records[1..].iter().flatten() {
        let formula = cell.starts_with(['=', '+', '-', '@', '\t', '\r']);
        assert!(!formula, "{cell:?}");
    }
}

/// The same rows as in the whole file; what vanished, or is another vehicle's, is counted out.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_selection_of_costs_holds_only_these(pool: PgPool) {
    let w = world(pool).await;
    w.golden_vehicle().await;
    seed_vehicle(&w.pool, V2, w.owner, "Second", "car", "CHF").await;
    let token = w.token("owner").await;
    let id = |n: u8| format!("018f0000-0000-7000-8000-0000000000c{n}");
    let select = |vehicle: &str| {
        let path = format!("/api/v1/vehicles/{vehicle}/export-costs.csv");
        call(axum::http::Method::POST, &path)
            .token(&token)
            .json(&json!({ "ids": [id(3), id(1), id(4), Uuid::now_v7(), id(1)] }))
    };
    let reply = select(V1).send(&w.app).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.headers["x-exported-costs"], "2");
    let records = parse_csv(std::str::from_utf8(&reply.body).unwrap());
    let ids: Vec<&str> = records.iter().map(|row| row[0].as_str()).collect();
    assert_eq!(ids, ["cost_id", &id(1), &id(3)]);
    let elsewhere = select(V2).send(&w.app).await;
    assert_eq!(elsewhere.headers["x-exported-costs"], "0");
    let details: Vec<Value> = sqlx::query_scalar(
        "SELECT detail FROM audit_log WHERE action = 'vehicle_exported' ORDER BY id",
    )
    .fetch_all(&w.pool)
    .await
    .unwrap();
    let entry = |n: u8| json!({ "format": "csv", "content": "costs", "selected_costs": n });
    assert_eq!(details, [entry(2), entry(0)]);
}

/// A small RFC 4180 reader for the tests: quotes, doubled quotes, line breaks in cells.
fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut records = vec![];
    let mut record = vec![];
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match (quoted, ch) {
            (true, '"') if chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            (true, '"') => quoted = false,
            (false, '"') => quoted = true,
            (false, ',') => record.push(std::mem::take(&mut cell)),
            (false, '\r') if chars.peek() == Some(&'\n') => {
                chars.next();
                record.push(std::mem::take(&mut cell));
                records.push(std::mem::take(&mut record));
            }
            (_, ch) => cell.push(ch),
        }
    }
    assert!(
        !quoted && cell.is_empty() && record.is_empty(),
        "the CSV ends in a record"
    );
    records
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_csv_reads_back_as_the_stored_values(pool: PgPool) {
    let w = world(pool).await;
    w.golden_vehicle().await;
    let token = w.token("owner").await;
    let records = parse_csv(&String::from_utf8(w.csv(V1, &token).await.body).unwrap());
    let header = &records[0];
    assert_eq!(header.len(), 27);
    assert!(records.iter().all(|r| r.len() == 27));
    // Five stops (the deleted one is left out), oldest first.
    assert_eq!(records.len(), 6);
    let column = |name: &str| header.iter().position(|h| h == name).unwrap();
    let ids: Vec<&str> = records[1..]
        .iter()
        .map(|r| r[column("stop_id")].as_str())
        .collect();
    assert_eq!(
        ids,
        [
            "018f0000-0000-7000-8000-000000000001",
            "018f0000-0000-7000-8000-000000000002",
            "018f0000-0000-7000-8000-000000000003",
            "018f0000-0000-7000-8000-000000000004",
            "018f0000-0000-7000-8000-000000000006",
        ]
    );
    // Text with quotes, a comma, a line break and an emoji comes back as it was, plus no mark
    // (it does not start like a formula).
    let second = &records[2];
    assert_eq!(
        second[column("note")],
        "Tank \"voll\", Kühlwasser\nauch nachgefüllt 😀"
    );
    assert_eq!(second[column("trip_a_km")], "500.5");
    assert_eq!(second[column("trip_b_km")], "12034");
    assert_eq!(second[column("tags")], "a\\;b;back\\\\slash;plain");
    assert_eq!(
        records[1][column("station_name")],
        "Müller, \"Tankstelle\" ⛽"
    );
    // Foreign currency: the stop's own currency and amounts, the rate with its source and day.
    let last = &records[4];
    assert_eq!(last[column("currency")], "EUR");
    assert_eq!(last[column("pump_total")], "55.20");
    assert_eq!(last[column("fx_rate_to_vehicle_currency")], "0.9341");
    assert_eq!(last[column("fx_source")], "ecb");
    assert_eq!(last[column("fx_rate_date")], "2026-03-06");
    assert_eq!(last[column("vehicle_currency")], "CHF");
    assert_eq!(last[column("paid_total_in_vehicle_currency")], "51.56");
    assert_eq!(last[column("odometer_km")], "");
    assert_eq!(last[column("missed_previous_stop")], "true");
    // A currency without decimals.
    assert_eq!(records[3][column("pump_total")], "5000");
    // Times with the offset they were entered in.
    assert_eq!(
        records[1][column("occurred_at")],
        "2026-01-05T08:15:00+01:00"
    );
    assert_eq!(records[4][column("occurred_at")], "2026-03-08T07:00:00Z");
}

// ---------------------------------------------------------------------------
// Access

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn every_role_that_reads_may_export_and_gets_the_same_file(pool: PgPool) {
    let w = world(pool).await;
    w.golden_vehicle().await;
    let reader = create_user(&w.pool, "reader", PASSWORD, NewUser::default()).await;
    seed_member(&w.pool, V1.parse().unwrap(), w.friend, "member").await;
    seed_member(&w.pool, V1.parse().unwrap(), reader, "read_only").await;
    let mut files = vec![];
    for name in ["owner", "friend", "reader"] {
        let token = w.token(name).await;
        let reply = w.csv(V1, &token).await;
        reply.assert(StatusCode::OK);
        files.push(reply.body);
    }
    assert_eq!(files[0], files[1]);
    assert_eq!(files[0], files[2]);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_vehicle_one_cannot_see_gives_the_answer_of_a_vehicle_that_does_not_exist(pool: PgPool) {
    let w = world(pool).await;
    w.golden_vehicle().await;
    // A deleted vehicle of the owner, and a vehicle of the friend that is not shared.
    seed_vehicle(&w.pool, V2, w.owner, "Gone", "car", "CHF").await;
    sqlx::query("UPDATE vehicles SET deleted_at = now() WHERE id = $1::uuid")
        .bind(V2)
        .execute(&w.pool)
        .await
        .unwrap();
    seed_vehicle(&w.pool, V3, w.friend, "Not shared", "car", "CHF").await;
    let owner = w.token("owner").await;
    let nothing = w.csv(&Uuid::now_v7().to_string(), &owner).await;
    nothing.assert(StatusCode::NOT_FOUND);
    for id in [V2, V3] {
        let reply = w.csv(id, &owner).await;
        reply.assert(StatusCode::NOT_FOUND);
        assert_eq!(reply.body, nothing.body, "{id}");
        assert!(reply.headers.get("content-disposition").is_none());
    }
    // Signed out.
    call(
        axum::http::Method::GET,
        &format!("/api/v1/vehicles/{V1}/export.csv"),
    )
    .send(&w.app)
    .await
    .assert(StatusCode::UNAUTHORIZED);
    call(axum::http::Method::GET, "/api/v1/me/export.json")
        .send(&w.app)
        .await
        .assert(StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn text_written_by_another_member_is_neutralised(pool: PgPool) {
    let w = world(pool).await;
    seed_vehicle(&w.pool, V1, w.owner, "Shared", "car", "CHF").await;
    seed_member(&w.pool, V1.parse().unwrap(), w.friend, "member").await;
    let friend = w.token("friend").await;
    let reply = call(
        axum::http::Method::POST,
        &format!("/api/v1/vehicles/{V1}/fuel-stops"),
    )
    .token(&friend)
    .json(&json!({
        "occurred_at": "2026-03-09T08:00:00+01:00", "odometer_km": "10500", "volume_l": "40",
        "price_entry": "total", "pump_total": "80", "station_name": "=1+1",
        "note": "+49 123", "tags": ["@a"]
    }))
    .send(&w.app)
    .await;
    reply.assert(StatusCode::CREATED);
    let owner = w.token("owner").await;
    let text = String::from_utf8(w.csv(V1, &owner).await.body).unwrap();
    let records = parse_csv(&text);
    let header = &records[0];
    let column = |name: &str| header.iter().position(|h| h == name).unwrap();
    assert_eq!(records[1][column("station_name")], "'=1+1");
    assert_eq!(records[1][column("note")], "'+49 123");
    assert_eq!(records[1][column("tags")], "'@a");
    // The backup keeps every text as it is.
    let backup = w.backup(&owner).await;
    backup.assert(StatusCode::OK);
    let stop = &backup.json["vehicles"][0]["stops"][0];
    assert_eq!(stop["station_name"], "=1+1");
    assert_eq!(stop["note"], "+49 123");
    assert_eq!(stop["tags"], json!(["@a"]));
}

// ---------------------------------------------------------------------------
// Backup

/// The owner with a vehicle of their own (golden), an empty one, one shared with them by the
/// friend; and what must stay out: a deleted vehicle, a vehicle of the friend that is not shared.
async fn backup_world(pool: PgPool) -> World {
    let w = world(pool).await;
    w.golden_vehicle().await;
    seed_vehicle(&w.pool, V2, w.owner, "Empty moped", "moped", "EUR").await;
    // Sold. The trigger would set `updated_at`, which is in the golden file.
    for sql in [
        "ALTER TABLE vehicles DISABLE TRIGGER vehicles_updated_at",
        "UPDATE vehicles SET archived_on = '2026-03-05', archived_at = '2026-03-06T09:00Z',
             archive_reason = 'sold', archive_odometer_km = 8000.5, sale_price = 650
         WHERE name = 'Empty moped'",
        "ALTER TABLE vehicles ENABLE TRIGGER vehicles_updated_at",
    ] {
        sqlx::query(sql).execute(&w.pool).await.unwrap();
    }
    seed_vehicle(&w.pool, V3, w.friend, "Friend's van", "van", "CHF").await;
    seed_member(&w.pool, V3.parse().unwrap(), w.owner, "read_only").await;
    Stop::new(
        "018f0000-0000-7000-8000-000000000011",
        "2026-03-01T10:00:00Z",
        "2026-03-01",
    )
    .insert(&w.pool, V3.parse().unwrap())
    .await;
    seed_vehicle(&w.pool, V4, w.friend, "Not shared", "car", "CHF").await;
    Stop::new(
        "018f0000-0000-7000-8000-000000000012",
        "2026-03-01T10:00:00Z",
        "2026-03-01",
    )
    .insert(&w.pool, V4.parse().unwrap())
    .await;
    seed_vehicle(
        &w.pool,
        "018f0000-0000-7000-8000-0000000000a5",
        w.owner,
        "Deleted",
        "car",
        "CHF",
    )
    .await;
    sqlx::query("UPDATE vehicles SET deleted_at = now() WHERE id = $1::uuid")
        .bind("018f0000-0000-7000-8000-0000000000a5")
        .execute(&w.pool)
        .await
        .unwrap();
    w
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_backup_is_the_golden_file_and_matches_its_schema(pool: PgPool) {
    let w = backup_world(pool).await;
    let token = w.token("owner").await;
    let reply = w.backup(&token).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.headers["content-type"], "application/json");
    assert_eq!(reply.headers["cache-control"], "no-store");
    let disposition = reply.headers["content-disposition"].to_str().unwrap();
    assert!(
        disposition.starts_with("attachment; filename=\"gefuel-backup-")
            && disposition.ends_with(".json\""),
        "{disposition}"
    );
    validate(&reply.json);
    assert_eq!(reply.json["format"], "gefuel-backup");
    assert_eq!(reply.json["format_version"], 1);
    assert_eq!(reply.json["app_version"], env!("CARGO_PKG_VERSION"));
    let names: Vec<&str> = reply.json["vehicles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Empty moped", "Friend's van", "Golf, \"Daily\""]);
    golden("backup.json", stable(&reply.body).as_bytes());
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_backup_holds_roles_and_leaves_out_what_is_not_the_users(pool: PgPool) {
    let w = backup_world(pool).await;
    let token = w.token("owner").await;
    let reply = w.backup(&token).await;
    let text = String::from_utf8(reply.body.clone()).unwrap();
    let vehicles = reply.json["vehicles"].as_array().unwrap();
    let by_name = |name: &str| vehicles.iter().find(|v| v["name"] == name).unwrap();
    assert_eq!(by_name("Golf, \"Daily\"")["role"], "owner");
    assert!(by_name("Golf, \"Daily\"").get("owner").is_none());
    assert_eq!(by_name("Friend's van")["role"], "read_only");
    assert_eq!(
        by_name("Friend's van")["owner"],
        json!({ "display_name": "friend" })
    );
    assert_eq!(
        by_name("Friend's van")["stops"].as_array().unwrap().len(),
        1
    );
    // Five stops of the golden vehicle, the deleted one is not there.
    assert_eq!(
        by_name("Golf, \"Daily\"")["stops"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
    assert_eq!(
        by_name("Golf, \"Daily\"")["plates"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(!text.contains("Not shared"));
    assert!(!text.contains("deleted, so not in any export"));
    assert!(!text.contains("Deleted"));
    // Nothing that signs in, of anyone: no hash, secret, session, token, provider, invitation, email.
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(w.owner)
        .fetch_one(&w.pool)
        .await
        .unwrap();
    assert!(!text.contains(&hash));
    assert!(!text.contains("argon2"));
    assert!(!text.contains(&token));
    for word in [
        "password",
        "totp",
        "secret",
        "session",
        "invitation",
        "issuer",
        "email",
        "recovery",
    ] {
        assert!(!text.to_lowercase().contains(word), "{word}");
    }
    // Of the other user nothing but the name the app shows for the owner of the shared vehicle.
    assert!(!text.contains(&w.friend.to_string()));
    assert!(
        !text.contains(&w.owner.to_string()),
        "the user's own ID is not needed either"
    );
    assert_eq!(
        reply.json["user"],
        json!({ "username": "owner", "display_name": "owner" })
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_backup_of_a_user_without_vehicles_is_valid(pool: PgPool) {
    let w = world(pool).await;
    let token = w.token("friend").await;
    let reply = w.backup(&token).await;
    reply.assert(StatusCode::OK);
    validate(&reply.json);
    assert_eq!(reply.json["vehicles"], json!([]));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_backup_holds_every_stored_field_of_a_stop(pool: PgPool) {
    // The stop the API writes and the stop the backup reads agree, so an import has all it needs.
    let w = world(pool).await;
    seed_vehicle(&w.pool, V1, w.owner, "Api", "car", "CHF").await;
    let token = w.token("owner").await;
    let created = call(
        axum::http::Method::POST,
        &format!("/api/v1/vehicles/{V1}/fuel-stops"),
    )
    .token(&token)
    .json(&json!({
        "occurred_at": "2026-03-09T08:00:00+01:00", "odometer_km": "10500.5", "volume_l": "40.25",
        "price_entry": "unit", "pump_price_per_l": "1.899", "coupon_per_l": "0.05",
        "currency": "EUR", "fx_rate": "0.9341", "station_name": "Test", "station_lat": "47.1",
        "station_lon": "8.2", "tags": ["x"], "note": "n", "is_full": false,
        "trip_a_km": "500.4", "trip_b_km": "0"
    }))
    .send(&w.app)
    .await;
    created.assert(StatusCode::CREATED);
    let stop = &created.json;
    let backup = w.backup(&token).await;
    validate(&backup.json);
    let exported = &backup.json["vehicles"][0]["stops"][0];
    for (key, api_key) in [
        ("id", "id"),
        ("occurred_at", "occurred_at"),
        ("local_date", "local_date"),
        ("odometer_km", "odometer_km"),
        ("is_full", "is_full"),
        ("missed_previous", "missed_previous"),
        ("volume_l", "volume_l"),
        ("price_entry", "price_entry"),
        ("currency", "currency"),
        ("pump_total", "pump_total"),
        ("pump_price_per_l", "pump_price_per_l"),
        ("coupon_per_l", "coupon_per_l"),
        ("paid_entry", "paid_entry"),
        ("paid_total", "paid_total"),
        ("fx_rate", "fx_rate"),
        ("fx_source", "fx_source"),
        ("fx_rate_date", "fx_rate_date"),
        ("paid_total_vehicle", "paid_total_vehicle"),
        ("fuel_type", "fuel_type"),
        ("station_name", "station_name"),
        ("station_lat", "station_lat"),
        ("station_lon", "station_lon"),
        ("tags", "tags"),
        ("note", "note"),
        ("trip_a_km", "trip_a_km"),
        ("trip_b_km", "trip_b_km"),
    ] {
        assert_eq!(exported[key], stop[api_key], "{key}");
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn exports_are_recorded_without_contents(pool: PgPool) {
    let w = backup_world(pool).await;
    let token = w.token("owner").await;
    w.csv(V1, &token).await.assert(StatusCode::OK);
    w.backup(&token).await.assert(StatusCode::OK);
    let entries: Vec<(String, Option<Uuid>, Value)> = sqlx::query_as(
        "SELECT action, target_id, detail FROM audit_log WHERE action LIKE '%exported' ORDER BY id",
    )
    .fetch_all(&w.pool)
    .await
    .unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(
        entries[0],
        (
            "vehicle_exported".into(),
            Some(V1.parse().unwrap()),
            json!({ "format": "csv" })
        )
    );
    assert_eq!(
        entries[1],
        ("backup_exported".into(), None, json!({ "vehicles": 3 }))
    );
}

// ---------------------------------------------------------------------------
// A selection

impl World {
    async fn selection(&self, vehicle: &str, token: &str, ids: &Value) -> common::Reply {
        call(
            axum::http::Method::POST,
            &format!("/api/v1/vehicles/{vehicle}/export.csv"),
        )
        .token(token)
        .json(&json!({ "ids": ids }))
        .send(&self.app)
        .await
    }
}

/// The same rows as in the whole file; what vanished, or is another vehicle's, is counted out.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_selection_holds_only_these_stops_and_tells_how_many(pool: PgPool) {
    let w = world(pool).await;
    w.golden_vehicle().await;
    let other = seed_vehicle(&w.pool, V2, w.friend, "Other", "car", "CHF").await;
    let foreign = "018f0000-0000-7000-8000-0000000000f1";
    Stop::new(foreign, "2026-01-05T07:15:00Z", "2026-01-05")
        .insert(&w.pool, other)
        .await;
    let token = w.token("owner").await;
    let stop = |n: u8| format!("018f0000-0000-7000-8000-00000000000{n}");
    let ids = json!([
        stop(6),
        stop(4),
        stop(1),
        stop(5),
        foreign,
        Uuid::now_v7(),
        stop(1)
    ]);
    let reply = w.selection(V1, &token, &ids).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.headers["x-exported-stops"], "3");
    assert_eq!(reply.headers["content-type"], "text/csv; charset=utf-8");
    assert!(reply.headers.contains_key("content-disposition"));

    let selected = String::from_utf8(reply.body).unwrap();
    let whole = w.csv(V1, &token).await;
    assert!(!whole.headers.contains_key("x-exported-stops"));
    let whole = String::from_utf8(whole.body).unwrap();
    // The oldest stop is on the second line; the two newest are the end of the file.
    let lines: Vec<&str> = whole.split_inclusive("\r\n").collect();
    let head = format!("{}{}", lines[0], lines[1]);
    let last = selected
        .strip_prefix(&head)
        .expect("header and oldest stop");
    assert!(!last.is_empty() && whole.ends_with(last));
    assert!(last.contains("@home") && !last.contains("voll"));

    let details: Vec<Value> = sqlx::query_scalar(
        "SELECT detail FROM audit_log WHERE action = 'vehicle_exported' ORDER BY id",
    )
    .fetch_all(&w.pool)
    .await
    .unwrap();
    assert_eq!(
        details,
        [
            json!({ "format": "csv", "selected_stops": 3 }),
            json!({ "format": "csv" })
        ]
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_selection_has_a_limit(pool: PgPool) {
    let w = world(pool).await;
    seed_vehicle(&w.pool, V1, w.owner, "Empty", "car", "CHF").await;
    let token = w.token("owner").await;
    let many = |n: usize| -> Value { (0..n).map(|_| json!(Uuid::now_v7())).collect() };
    // Every one of them vanished: the header line alone.
    let reply = w.selection(V1, &token, &many(5000)).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.headers["x-exported-stops"], "0");
    golden("empty.csv", &reply.body);
    for (ids, code) in [(many(5001), "too_many"), (json!([]), "required")] {
        let reply = w.selection(V1, &token, &ids).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.json["errors"],
            json!([{ "field": "ids", "code": code }])
        );
    }
    let reply = w.selection(V1, &token, &json!(["nope"])).await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
}

/// Only two routes take more than 64 KiB, each up to a limit of its own, whether the length is
/// announced or not.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_body_has_the_limit_of_its_route(pool: PgPool) {
    let w = world(pool).await;
    seed_vehicle(&w.pool, V1, w.owner, "Empty", "car", "CHF").await;
    let token = w.token("owner").await;
    let selection = format!("/api/v1/vehicles/{V1}/export.csv");
    let costs = format!("/api/v1/vehicles/{V1}/export-costs.csv");
    let stops = format!("/api/v1/vehicles/{V1}/fuel-stops");
    let gaps = format!("{stops}/gaps");
    for (path, kib, refused) in [
        (&selection, 200, false),
        (&selection, 257, true),
        (&costs, 255, false),
        (&costs, 257, true),
        (&gaps, 383, false),
        (&gaps, 385, true),
        (&stops, 63, false),
        (&stops, 65, true),
    ] {
        let body = " ".repeat(kib * 1024 - 2) + "{}";
        for announced in [true, false] {
            let mut request = call(axum::http::Method::POST, path)
                .token(&token)
                .raw_body(Some("application/json"), &body);
            if announced {
                request = request.header("content-length", &body.len().to_string());
            }
            let reply = request.send(&w.app).await;
            let expected = if refused {
                StatusCode::PAYLOAD_TOO_LARGE
            } else {
                StatusCode::UNPROCESSABLE_ENTITY
            };
            assert_eq!(reply.status, expected, "{path}, {kib} KiB, {announced}");
            if refused {
                assert_eq!(reply.code(), "payload_too_large");
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Size

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn ten_thousand_stops_arrive_in_small_pieces(pool: PgPool) {
    let w = world(pool).await;
    seed_vehicle(&w.pool, V1, w.owner, "Big", "car", "CHF").await;
    sqlx::query(
        "INSERT INTO fuel_stops (vehicle_id, occurred_at, local_date, utc_offset_minutes, odometer_km,
             volume_l, price_entry, pump_total, pump_price_per_l, paid_total, currency, fx_rate,
             fx_source, paid_total_vehicle, note)
         SELECT $1::uuid, t, (t AT TIME ZONE 'UTC')::date, 0, g * 10, 40, 'total', 80, 2, 80, 'CHF', 1,
                'same', 80, repeat('note, ', 30)
         FROM generate_series(1, 10000) g, LATERAL (SELECT timestamptz '2000-01-01Z' + g * interval '1 hour') x(t)",
    )
    .bind(V1)
    .execute(&w.pool)
    .await
    .unwrap();
    let token = w.token("owner").await;
    for path in [
        format!("/api/v1/vehicles/{V1}/export.csv"),
        "/api/v1/me/export.json".to_owned(),
    ] {
        let response = get_as(&path, &token).send_raw(&w.app).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert!(
            response.headers().get(header::CONTENT_LENGTH).is_none(),
            "streamed, not collected"
        );
        let sizes = chunks(response.into_body()).await;
        let sum: usize = sizes.iter().sum();
        assert!(sum > 3_000_000, "{path}: {sum}");
        assert!(sizes.len() > 50, "{path}: {} pieces", sizes.len());
        assert!(
            *sizes.iter().max().unwrap() < 256 * 1024,
            "{path}: the biggest piece is {}",
            sizes.iter().max().unwrap()
        );
    }
}
