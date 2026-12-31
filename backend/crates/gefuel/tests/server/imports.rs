//! Imports through the API: who may, everything or nothing, repeats, limits and the undo
//! (architecture, section 4, "Imports"). A single stop's fields are checked by the code of a typed
//! stop and tested there; exchange rates that have to be fetched in `tests/server/exchange_rates.rs`.
//! All data is made up.

use crate::common;

use std::time::Duration;

use axum::{
    Router,
    http::{Method, StatusCode},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use common::{Call, NewUser, Reply, app, burst, call, create_user, get_as, login};

const PASSWORD: &str = "correct horse battery";

/// `owner` with a vehicle, and `other`, who has one too; both signed in.
struct World {
    pool: PgPool,
    app: Router,
    owner: Person,
    other: Person,
}

struct Person {
    id: Uuid,
    token: String,
    vehicle: Uuid,
}

async fn world(pool: PgPool) -> World {
    let app = app(pool.clone());
    let mut people = Vec::new();
    for name in ["owner", "other"] {
        let id = create_user(&pool, name, PASSWORD, NewUser::default()).await;
        let vehicle = sqlx::query_scalar(
            "INSERT INTO vehicles (owner_id, name, fuel_type, currency)
             VALUES ($1, 'Vehicle of ' || $2, 'petrol', 'CHF') RETURNING id",
        )
        .bind(id)
        .bind(name)
        .fetch_one(&pool)
        .await
        .unwrap();
        let token = login(&app, name, PASSWORD).await;
        people.push(Person { id, token, vehicle });
    }
    let other = people.pop().unwrap();
    let owner = people.pop().unwrap();
    World {
        pool,
        app,
        owner,
        other,
    }
}

/// 40 L for 80.00 on a day of March 2026, with other fields on top.
#[allow(clippy::needless_pass_by_value)] // reads better with `json!` at the calls
fn row(day: u32, odometer: Value, changes: Value) -> Value {
    let mut stop = json!({
        "id": Uuid::now_v7(), "occurred_at": format!("2026-03-{day:02}T12:00:00+01:00"),
        "odometer_km": odometer, "volume_l": "40", "price_entry": "total", "pump_total": "80.00"
    });
    for (key, value) in changes.as_object().unwrap() {
        stop[key] = value.clone();
    }
    json!({ "row": day, "stop": stop })
}

/// Full tanks on the 1st, 2nd ... with these readings.
fn rows(readings: &[u32]) -> Vec<Value> {
    (1..)
        .zip(readings)
        .map(|(day, km)| row(day, json!(km.to_string()), json!({})))
        .collect()
}

fn into(vehicle: Uuid, rows: &[Value]) -> Value {
    json!({ "vehicle_id": vehicle, "fuel_stops": rows })
}

fn into_new(name: &str, rows: &[Value]) -> Value {
    json!({
        "vehicle_id": Uuid::now_v7(), "new": { "name": name, "fuel_type": "diesel" },
        "fuel_stops": rows
    })
}

fn import(vehicles: &[Value]) -> Value {
    json!({ "id": Uuid::now_v7(), "mode": "store", "file_kind": "xlsx", "vehicles": vehicles })
}

fn checked(import: &Value) -> Value {
    let mut check = import.clone();
    check["mode"] = json!("check");
    check
}

/// The row numbers the answer names.
fn found(vehicle: &Value) -> Vec<u64> {
    let rows = vehicle["rows"].as_array().unwrap();
    rows.iter()
        .map(|row| row["row"].as_u64().unwrap())
        .collect()
}

fn path_of(import: &Value) -> String {
    format!("/api/v1/imports/{}", import["id"].as_str().unwrap())
}

impl World {
    fn post(who: &Person, body: &Value) -> Call {
        call(Method::POST, "/api/v1/imports")
            .token(&who.token)
            .json(body)
    }

    async fn send(&self, who: &Person, body: &Value) -> Reply {
        Self::post(who, body).send(&self.app).await
    }

    /// Stores an import and returns it.
    async fn stored(&self, who: &Person, body: &Value) -> Value {
        let reply = self.send(who, body).await;
        reply.assert(StatusCode::CREATED);
        reply.json["import"].clone()
    }

    async fn show(&self, who: &Person, import: &Value) -> Reply {
        get_as(&path_of(import), &who.token).send(&self.app).await
    }

    async fn undo(&self, who: &Person, import: &Value) -> Reply {
        call(Method::POST, &format!("{}/undo", path_of(import)))
            .token(&who.token)
            .send(&self.app)
            .await
    }

    /// The vehicle's stops, oldest first.
    async fn stops(&self, who: &Person, vehicle: Uuid) -> Vec<Value> {
        let path = format!("/api/v1/vehicles/{vehicle}/fuel-stops?limit=200");
        let reply = get_as(&path, &who.token).send(&self.app).await;
        reply.assert(StatusCode::OK);
        let mut stops = reply.json["stops"].as_array().unwrap().clone();
        stops.reverse();
        stops
    }

    /// Logs a stop like the form.
    async fn typed(&self, who: &Person, vehicle: Uuid, row: &Value) -> Value {
        let path = format!("/api/v1/vehicles/{vehicle}/fuel-stops");
        let call = call(Method::POST, &path).token(&who.token);
        let reply = call.json(&row["stop"]).send(&self.app).await;
        reply.assert(StatusCode::CREATED);
        reply.json
    }

    async fn share(&self, vehicle: Uuid, with: &Person, role: &str) {
        sqlx::query(
            "INSERT INTO vehicle_members (vehicle_id, user_id, role) VALUES ($1, $2, $3)
             ON CONFLICT (vehicle_id, user_id) DO UPDATE SET role = $3",
        )
        .bind(vehicle)
        .bind(with.id)
        .bind(role)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn unshare(&self, vehicle: Uuid) {
        sqlx::query("DELETE FROM vehicle_members WHERE vehicle_id = $1")
            .bind(vehicle)
            .execute(&self.pool)
            .await
            .unwrap();
    }

    /// Rows of everything an import writes; what was there before counts too.
    async fn counts(&self) -> [i64; 5] {
        let mut counts = [0; 5];
        for (count, table) in counts.iter_mut().zip([
            "imports",
            "import_vehicles",
            "fuel_stops",
            "vehicles",
            "audit_log",
        ]) {
            let sql = format!("SELECT count(*) FROM {table}");
            *count = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
                .fetch_one(&self.pool)
                .await
                .unwrap();
        }
        counts
    }

    async fn audit(&self, action: &str) -> Vec<Value> {
        sqlx::query_scalar("SELECT detail FROM audit_log WHERE action = $1 ORDER BY id")
            .bind(action)
            .fetch_all(&self.pool)
            .await
            .unwrap()
    }

    /// Until somebody waits for a lock in the database.
    async fn wait_for_a_lock(&self) {
        self.wait_for_locks(1).await;
    }

    async fn wait_for_locks(&self, count: i64) {
        for _ in 0..600 {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .fetch_one(&self.pool)
            .await
            .unwrap();
            if waiting >= count {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("nobody waited");
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_check_stores_nothing_and_a_store_everything(pool: PgPool) {
    let w = world(pool).await;
    let text = "Seen only on the stop";
    let mut new = into_new("From a sheet", &rows(&[1500, 2000]));
    new["new"]["purchase_odometer_km"] = json!("1000");
    new["new"]["purchase_full_tank"] = json!(true);
    let noted = row(
        5,
        json!("7000"),
        json!({ "note": text, "trip_a_km": "12.5" }),
    );
    let body = import(&[new.clone(), into(w.owner.vehicle, &[noted])]);

    let before = w.counts().await;
    let check = w.send(&w.owner, &checked(&body)).await;
    check.assert(StatusCode::OK);
    assert_eq!(check.json, json!({ "vehicles": [], "import": null }));
    assert_eq!(w.counts().await, before);

    let import = w.stored(&w.owner, &body).await;
    let part = |vehicle: &Value, name: &str, count: u32, is_new: bool| {
        json!({
            "vehicle_id": vehicle, "vehicle_name": name, "is_new": is_new, "fuel_stops": count,
            "remaining": count, "changed": 0, "undone_at": null, "can_undo": true,
            "removes_vehicle": is_new
        })
    };
    let new_id = &new["vehicle_id"];
    let own_id = json!(w.owner.vehicle);
    let expected = [
        part(new_id, "From a sheet", 2, true),
        part(&own_id, "Vehicle of owner", 1, false),
    ];
    assert_eq!(import["vehicles"], json!(expected));
    assert_eq!(
        (&import["own"], &import["file_kind"]),
        (&json!(true), &json!("xlsx"))
    );
    assert_eq!(w.show(&w.owner, &body).await.json, import);
    let list = get_as("/api/v1/imports", &w.owner.token).send(&w.app).await;
    assert_eq!(list.json, json!([import]));

    // The stops are like typed ones, and the full tank at purchase counts.
    let stops = w
        .stops(&w.owner, new_id.as_str().unwrap().parse().unwrap())
        .await;
    let consumption: Vec<&Value> = stops
        .iter()
        .map(|s| &s["consumption"]["l_per_100km"])
        .collect();
    assert_eq!(consumption, [&json!("8.00"), &json!("8.00")]);
    let stops = w.stops(&w.owner, w.owner.vehicle).await;
    assert_eq!(
        (&stops[0]["note"], &stops[0]["trip_a_km"]),
        (&json!(text), &json!("12.5"))
    );

    // One audit entry for the import, with counts, and one for the new vehicle.
    let entry = json!({ "vehicles": [
        { "vehicle_id": new_id, "new": true, "fuel_stops": 2 },
        { "vehicle_id": own_id, "new": false, "fuel_stops": 1 }
    ] });
    assert_eq!(w.audit("import_stored").await, [entry]);
    assert_eq!(w.audit("vehicle_created").await, [json!({})]);
    assert_eq!(w.audit("fuel_stop_created").await, Vec::<Value>::new());
}

/// A row with the price 0 is free fuel, not a mistake.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn free_fuel_is_imported(pool: PgPool) {
    let w = world(pool).await;
    let free = |day, km: Value| row(day, km, json!({ "pump_total": "0" }));
    let wrong = row(2, json!("10500"), json!({ "pump_total": "-1" }));
    let body = import(&[into_new("Van", &[free(1, json!("10000")), wrong])]);
    let reply = w.send(&w.owner, &checked(&body)).await;
    reply.assert(StatusCode::OK);
    assert_eq!(found(&reply.json["vehicles"][0]), [2]);
    // One that says "paid 0", too, as a table may have it.
    let paid = json!({ "pump_total": "0", "paid_entry": "typed", "paid_total": "0" });
    let vehicle = w.owner.vehicle;
    let rows = [free(1, json!("10000")), row(2, json!("10500"), paid)];
    w.stored(&w.owner, &import(&[into(vehicle, &rows)])).await;
    let stops = w.stops(&w.owner, vehicle).await;
    assert_eq!(stops.len(), 2);
    for stop in &stops {
        assert_eq!(
            (
                &stop["pump_total"],
                &stop["paid_total"],
                &stop["paid_entry"]
            ),
            (&json!("0.00"), &json!("0.00"), &json!("calculated"))
        );
        assert_eq!(stop["volume_l"], "40");
    }

    // The same day and litres, and free again: another reading is another stop; without one it may be the same.
    let again = [
        free(1, json!("10100")),
        free(2, Value::Null),
        free(2, json!("10500")),
    ];
    let mut again = again;
    for (at, row) in again.iter_mut().enumerate() {
        row["row"] = json!(at + 1);
    }
    let reply = w
        .send(&w.owner, &checked(&import(&[into(vehicle, &again)])))
        .await;
    let rows = reply.json["vehicles"][0]["rows"].as_array().unwrap();
    let same: Vec<_> = rows
        .iter()
        .filter(|row| !row["duplicate_of"].is_null())
        .map(|row| row["row"].as_u64().unwrap())
        .collect();
    assert_eq!(same, [2, 3]);
}

/// Both modes ask for the right to log stops on every vehicle, and one that is refused stops all.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_import_needs_the_right_to_write_on_every_vehicle(pool: PgPool) {
    let w = world(pool).await;
    let body = || {
        import(&[
            into(w.owner.vehicle, &rows(&[1000])),
            into(w.other.vehicle, &rows(&[1000])),
        ])
    };
    let before = w.counts().await;
    for (role, status) in [
        (None, StatusCode::NOT_FOUND),
        (Some("read_only"), StatusCode::FORBIDDEN),
    ] {
        if let Some(role) = role {
            w.share(w.other.vehicle, &w.owner, role).await;
        }
        w.send(&w.owner, &body()).await.assert(status);
        w.send(&w.owner, &checked(&body())).await.assert(status);
    }
    assert_eq!(w.counts().await, before);

    w.share(w.other.vehicle, &w.owner, "member").await;
    let body = body();
    w.send(&w.owner, &checked(&body))
        .await
        .assert(StatusCode::OK);
    // Lost between the check and the store.
    w.unshare(w.other.vehicle).await;
    w.send(&w.owner, &body).await.assert(StatusCode::NOT_FOUND);
    assert_eq!(w.counts().await, before);
    w.share(w.other.vehicle, &w.owner, "member").await;
    w.stored(&w.owner, &body).await;
    assert_eq!(w.stops(&w.other, w.other.vehicle).await.len(), 1);
}

/// The role is asked again once the vehicle is locked: a change that held the lock counts.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_right_lost_while_waiting_for_the_vehicle_counts(pool: PgPool) {
    let w = world(pool).await;
    w.share(w.other.vehicle, &w.owner, "member").await;
    let before = w.counts().await;
    let body = import(&[into(w.other.vehicle, &rows(&[1000]))]);
    let mut elsewhere = w.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM vehicles WHERE id = $1 FOR UPDATE")
        .bind(w.other.vehicle)
        .execute(&mut *elsewhere)
        .await
        .unwrap();
    let storing = tokio::spawn({
        let (app, call) = (w.app.clone(), World::post(&w.owner, &body));
        async move { call.send(&app).await }
    });
    w.wait_for_a_lock().await;
    sqlx::query("UPDATE vehicle_members SET role = 'read_only' WHERE vehicle_id = $1")
        .bind(w.other.vehicle)
        .execute(&mut *elsewhere)
        .await
        .unwrap();
    elsewhere.commit().await.unwrap();
    storing.await.unwrap().assert(StatusCode::FORBIDDEN);
    assert_eq!(w.counts().await, before);
}

/// IDs come from the client; none reaches something of somebody else.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn ids_of_others_cannot_be_used(pool: PgPool) {
    let w = world(pool).await;
    let theirs = import(&[into(w.other.vehicle, &rows(&[1000]))]);
    w.stored(&w.other, &theirs).await;
    let stop_id = theirs["vehicles"][0]["fuel_stops"][0]["stop"]["id"].clone();
    let before = w.counts().await;

    // Their stop's ID, their vehicle's ID for a new vehicle, and IDs that are none.
    let mut new = into_new("Mine now", &rows(&[1000]));
    new["vehicle_id"] = json!(w.other.vehicle);
    let mut no_v7 = into_new("No v7", &rows(&[1000]));
    no_v7["vehicle_id"] = json!(Uuid::nil());
    let twice = row(2, json!("1100"), json!({}));
    let stolen = [
        row(1, json!("1000"), json!({ "id": stop_id })),
        twice.clone(),
        twice,
        row(4, json!("1300"), json!({ "id": null })),
        row(5, json!("1400"), json!({ "id": Uuid::nil() })),
    ];
    let body = import(&[new, no_v7, into(w.owner.vehicle, &stolen)]);
    for body in [checked(&body), body] {
        let reply = w.send(&w.owner, &body).await;
        let vehicles = &reply.json["vehicles"];
        let id = |code: &str| json!([{ "field": "vehicle_id", "code": code }]);
        assert_eq!(vehicles[0]["errors"], id("id_taken"));
        assert_eq!(vehicles[1]["errors"], id("invalid"));
        let codes: Vec<&Value> = (0..4)
            .map(|at| &vehicles[2]["rows"][at]["errors"][0]["code"])
            .collect();
        assert_eq!(codes, ["id_taken", "duplicate", "required", "invalid"]);
    }

    // Their import: not to be seen, not to be undone, and its ID says nothing.
    w.show(&w.owner, &theirs)
        .await
        .assert(StatusCode::NOT_FOUND);
    w.undo(&w.owner, &theirs)
        .await
        .assert(StatusCode::NOT_FOUND);
    let list = get_as("/api/v1/imports", &w.owner.token).send(&w.app).await;
    assert_eq!(list.json, json!([]));
    let mut same_id = import(&[into(w.owner.vehicle, &rows(&[1000]))]);
    same_id["id"] = theirs["id"].clone();
    let reply = w.send(&w.owner, &same_id).await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.json["code"], "id_taken");
    assert_eq!(w.counts().await, before);
}

/// What is wrong with rows is told for all of them at once, the same by both modes, and the last
/// row that is wrong keeps everything out: the first vehicle and the new one too.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn one_wrong_row_keeps_everything_out(pool: PgPool) {
    let w = world(pool).await;
    let own = w.owner.vehicle;
    let stored = w
        .typed(&w.owner, own, &row(10, json!("5000"), json!({})))
        .await;
    let before = w.counts().await;
    let sheet = [
        row(1, json!("4000"), json!({})),
        // The same day and litres, another reading, the same amount.
        row(10, json!("5001"), json!({})),
        row(11, json!("4900"), json!({})),
        row(
            12,
            json!("5300"),
            json!({ "volume_l": "0", "station_name": "x".repeat(101) }),
        ),
        row(13, json!("5400"), json!({ "currency": "EUR" })),
        row(14, json!("9000"), json!({})),
        row(15, json!("5500"), json!({})),
    ];
    let body = import(&[into_new("Fine", &rows(&[1000, 2000])), into(own, &sheet)]);
    for (body, status) in [
        (checked(&body), StatusCode::OK),
        (body.clone(), StatusCode::UNPROCESSABLE_ENTITY),
    ] {
        let reply = w.send(&w.owner, &body).await;
        reply.assert(status);
        let vehicles = reply.json["vehicles"].as_array().unwrap();
        assert_eq!(vehicles.len(), 1, "the new one is fine");
        let vehicle = &vehicles[0];
        assert_eq!(vehicle["vehicle_id"], json!(own));
        assert_eq!(found(vehicle), [10, 11, 12, 13, 14, 15]);
        let rows = &vehicle["rows"];
        assert_eq!(rows[0]["duplicate_of"], stored["id"]);
        let order = json!([{ "field": "odometer_km", "code": "odometer_out_of_order" }]);
        assert_eq!(rows[1]["errors"], order);
        let previous = &rows[1]["neighbours"]["previous"];
        let there = json!({
            "row": null, "stop_id": stored["id"], "occurred_at": "2026-03-10T12:00:00+01:00",
            "odometer_km": "5000"
        });
        assert_eq!(*previous, there);
        assert_eq!(rows[2]["errors"].as_array().unwrap().len(), 2);
        let rate = json!([{ "field": "fx_rate", "code": "fx_rate_required" }]);
        assert_eq!(rows[3]["errors"], rate);
        assert_eq!(rows[4]["neighbours"]["next"]["row"], 15);
        assert_eq!(rows[5]["neighbours"]["previous"]["row"], 14);
    }
    assert_eq!(w.send(&w.owner, &body).await.json["code"], "import_refused");
    assert_eq!(w.counts().await, before);

    // Settled: the same stop is wanted twice, the others are left out or have a rate.
    let mut wanted = sheet[1].clone();
    wanted["allow_duplicate"] = json!(true);
    let rated = row(
        13,
        json!("5400"),
        json!({ "currency": "EUR", "fx_rate": "0.94" }),
    );
    let settled = import(&[into(own, &[sheet[0].clone(), wanted, rated])]);
    w.stored(&w.owner, &settled).await;
    let stops = w.stops(&w.owner, own).await;
    assert_eq!(stops.len(), 4);
    assert_eq!(stops[3]["paid_total_vehicle"], "75.20");
}

/// The answer got lost: the same ID gives the stored import and stores nothing again, whatever has
/// changed; two at the same time store once.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_same_import_is_stored_once(pool: PgPool) {
    let w = world(pool).await;
    let body = import(&[
        into(w.owner.vehicle, &rows(&[1000, 2000])),
        into_new("New", &rows(&[1000])),
    ]);
    let calls = (0..2).map(|_| World::post(&w.owner, &body)).collect();
    let mut replies = burst(&w.app, calls).await;
    replies.sort_by_key(|reply| reply.status);
    let statuses: Vec<StatusCode> = replies.iter().map(|reply| reply.status).collect();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CREATED]);
    assert_eq!(replies[0].json, replies[1].json);
    let after = w.counts().await;
    assert_eq!(after[..4], [1, 2, 3, 3]);

    // Also when it would be refused today: the vehicle is gone.
    sqlx::query("UPDATE vehicles SET deleted_at = now() WHERE id = $1")
        .bind(w.owner.vehicle)
        .execute(&w.pool)
        .await
        .unwrap();
    let reply = w.send(&w.owner, &body).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["import"]["id"], body["id"]);
    assert_eq!(
        reply.json["import"]["vehicles"][0]["vehicle_name"],
        Value::Null
    );
    assert_eq!(w.counts().await, after);
}

/// The ID alone decides: with other contents it is still a repeat.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_repeat_with_other_contents_stores_nothing(pool: PgPool) {
    let w = world(pool).await;
    let first = import(&[into(w.owner.vehicle, &rows(&[1000, 2000]))]);
    let stored = w.stored(&w.owner, &first).await;
    let after = w.counts().await;
    let stops = w.stops(&w.owner, w.owner.vehicle).await;
    let mut other = import(&[
        into_new("Other", &rows(&[500])),
        into(w.owner.vehicle, &rows(&[3000, 4000, 5000])),
    ]);
    other["id"] = first["id"].clone();
    let reply = w.send(&w.owner, &other).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["import"], stored);
    assert_eq!(w.counts().await, after);
    assert_eq!(w.stops(&w.owner, w.owner.vehicle).await, stops);
}

/// Two requests that name the same two vehicles in opposite order both come through: an import
/// beside an import, and an undo beside an import.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn opposite_orders_do_not_block_each_other(pool: PgPool) {
    let w = world(pool).await;
    w.share(w.owner.vehicle, &w.other, "member").await;
    w.share(w.other.vehicle, &w.owner, "member").await;
    let mut ids = [w.owner.vehicle, w.other.vehicle];
    ids.sort_unstable();
    let [low, high] = ids;
    let on = |day| [row(day, Value::Null, json!({}))];
    let first = import(&[into(high, &on(1)), into(low, &on(1))]);
    let undo = call(Method::POST, &format!("{}/undo", path_of(&first))).token(&w.owner.token);
    let there = |day| {
        World::post(
            &w.other,
            &import(&[into(low, &on(day)), into(high, &on(day))]),
        )
    };
    for (what, one, two, status) in [
        (
            "two imports",
            there(2),
            World::post(&w.owner, &first),
            StatusCode::CREATED,
        ),
        ("an import and an undo", there(3), undo, StatusCode::OK),
    ] {
        // Both wait for the same vehicle. Whoever had locked the other one before would now be in
        // the way of the first.
        let mut elsewhere = w.pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM vehicles WHERE id = $1 FOR UPDATE")
            .bind(low)
            .execute(&mut *elsewhere)
            .await
            .unwrap();
        let send = |call: Call| {
            let app = w.app.clone();
            tokio::spawn(async move { call.send(&app).await })
        };
        let one = send(one);
        w.wait_for_locks(1).await;
        let two = send(two);
        w.wait_for_locks(2).await;
        elsewhere.commit().await.unwrap();
        let (one, two) = (one.await.unwrap(), two.await.unwrap());
        assert_eq!(one.status, StatusCode::CREATED, "{what}: {}", one.json);
        assert_eq!(two.status, status, "{what}: {}", two.json);
    }
    // Two imports by the other one are left on each vehicle.
    for vehicle in ids {
        assert_eq!(w.stops(&w.owner, vehicle).await.len(), 2);
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_import_has_limits(pool: PgPool) {
    let w = world(pool).await;
    let before = w.counts().await;
    let own = w.owner.vehicle;
    let many =
        |count: u32| -> Vec<Value> { (0..count).map(|_| row(1, Value::Null, json!({}))).collect() };
    let one = many(1);
    let vehicles =
        |count: usize| -> Vec<Value> { (0..count).map(|_| into_new("New", &many(1))).collect() };
    for (what, vehicles, field, code) in [
        (
            "5001 stops",
            vec![into(own, &many(5001))],
            "fuel_stops",
            "too_many",
        ),
        ("21 vehicles", vehicles(21), "vehicles", "too_many"),
        ("no vehicle", vec![], "vehicles", "required"),
        ("no stops", vec![into(own, &[])], "fuel_stops", "required"),
        (
            "twice the same",
            vec![into(own, &one); 2],
            "vehicles",
            "duplicate",
        ),
    ] {
        let reply = w.send(&w.owner, &import(&vehicles)).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        let errors = json!([{ "field": field, "code": code }]);
        assert_eq!(reply.json["errors"], errors, "{what}");
    }
    let mut big = import(&[into(own, &one)]);
    big["vehicles"][0]["fuel_stops"][0]["stop"]["note"] = json!("x".repeat(4 * 1024 * 1024));
    let reply = w.send(&w.owner, &big).await;
    reply.assert(StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(w.counts().await, before);

    // 20 vehicles are fine.
    let most = w.send(&w.owner, &checked(&import(&vehicles(20)))).await;
    assert_eq!(most.json["vehicles"], json!([]));
}

/// One import at a time per user: another one is told to wait, somebody else's is not.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn one_import_at_a_time(pool: PgPool) {
    let w = world(pool).await;
    let mut elsewhere = w.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM vehicles WHERE id = $1 FOR UPDATE")
        .bind(w.owner.vehicle)
        .execute(&mut *elsewhere)
        .await
        .unwrap();
    let first = import(&[into(w.owner.vehicle, &rows(&[1000]))]);
    let storing = tokio::spawn({
        let (app, call) = (w.app.clone(), World::post(&w.owner, &first));
        async move { call.send(&app).await }
    });
    w.wait_for_a_lock().await;
    let second = import(&[into_new("Second", &rows(&[1000]))]);
    let reply = w.send(&w.owner, &second).await;
    reply.assert(StatusCode::TOO_MANY_REQUESTS);
    assert!(reply.headers.contains_key("retry-after"));
    let theirs = import(&[into(w.other.vehicle, &rows(&[1000]))]);
    w.stored(&w.other, &theirs).await;
    elsewhere.commit().await.unwrap();
    storing.await.unwrap().assert(StatusCode::CREATED);
    w.stored(&w.owner, &second).await;
}

/// Bodies that never arrive: two of one person take no more memory and nobody else's place, and no photo of
/// that person comes in beside them. What is given up gives its place back.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn who_sends_slowly_has_two_places(pool: PgPool) {
    let w = world(pool).await;
    let slow = || {
        let request = call(Method::POST, "/api/v1/imports").token(&w.owner.token);
        let (app, request) = (w.app.clone(), request.endless("application/json"));
        tokio::spawn(async move { request.send(&app).await })
    };
    let waiting = [slow(), slow()];
    let photo = || {
        let path = format!("/api/v1/vehicles/{}/photo", w.owner.vehicle);
        call(Method::PUT, &path).token(&w.owner.token)
    };
    let small = import(&[into(w.owner.vehicle, &rows(&[1000]))]);
    let mut refused = None;
    for _ in 0..20 {
        let reply = w.send(&w.owner, &checked(&small)).await;
        if reply.status != StatusCode::OK {
            refused = Some(reply);
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let refused = refused.expect("a third body is refused");
    refused.assert(StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(refused.headers["retry-after"], "10");
    let reply = photo().endless("image/png").send(&w.app).await;
    reply.assert(StatusCode::TOO_MANY_REQUESTS);
    let theirs = import(&[into(w.other.vehicle, &rows(&[1000]))]);
    w.stored(&w.other, &theirs).await;
    for request in waiting {
        request.abort();
        assert!(request.await.is_err_and(|error| error.is_cancelled()));
    }
    w.stored(&w.owner, &small).await;
}

/// The rate counts before the body is looked at, and for each person alone.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn thirty_imports_a_minute(pool: PgPool) {
    let w = world(pool).await;
    for _ in 0..30 {
        let reply = w.send(&w.owner, &json!({})).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let reply = w.send(&w.owner, &json!({})).await;
    reply.assert(StatusCode::TOO_MANY_REQUESTS);
    let reply = w.send(&w.other, &json!({})).await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
}

/// The connection breaks while an import is at work: nothing of it is stored, and it is not in the
/// way of the next one.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn after_a_dropped_request_the_user_can_import(pool: PgPool) {
    let w = world(pool).await;
    let before = w.counts().await;
    let mut elsewhere = w.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM vehicles WHERE id = $1 FOR UPDATE")
        .bind(w.owner.vehicle)
        .execute(&mut *elsewhere)
        .await
        .unwrap();
    let first = import(&[into(w.owner.vehicle, &rows(&[1000]))]);
    let storing = tokio::spawn({
        let (app, call) = (w.app.clone(), World::post(&w.owner, &first));
        async move { call.send(&app).await }
    });
    w.wait_for_a_lock().await;
    storing.abort();
    assert!(storing.await.is_err_and(|error| error.is_cancelled()));
    let second = import(&[into_new("Second", &rows(&[1000]))]);
    w.stored(&w.owner, &second).await;
    elsewhere.commit().await.unwrap();
    // The dropped one can be sent again.
    w.stored(&w.owner, &first).await;
    let after = w.counts().await;
    assert_eq!(after[0] - before[0], 2);
    assert_eq!(after[2] - before[2], 2);
}

/// Changed and deleted stops, and stops of others around them.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_undo_takes_what_is_left_and_marks_the_gap(pool: PgPool) {
    let w = world(pool).await;
    let own = w.owner.vehicle;
    let first = w
        .typed(&w.owner, own, &row(1, json!("1000"), json!({})))
        .await;
    let sheet: Vec<Value> = (2..=4)
        .map(|day| row(day, json!((day * 1000).to_string()), json!({})))
        .collect();
    let body = import(&[into(own, &sheet)]);
    w.stored(&w.owner, &body).await;
    let later = w
        .typed(&w.owner, own, &row(9, json!("9000"), json!({})))
        .await;
    let stop_path = |row: &Value| {
        let id = row["stop"]["id"].as_str().unwrap();
        format!("/api/v1/vehicles/{own}/fuel-stops/{id}")
    };
    let mut edit = sheet[0]["stop"].clone();
    edit.as_object_mut().unwrap().remove("id");
    for (key, value) in [
        ("version", json!(1)),
        ("is_full", json!(true)),
        ("missed_previous", json!(false)),
        ("paid_entry", json!("calculated")),
        ("currency", json!("CHF")),
        ("note", json!("changed since")),
    ] {
        edit[key] = value;
    }
    let edited = call(Method::PUT, &stop_path(&sheet[0]))
        .token(&w.owner.token)
        .json(&edit);
    edited.send(&w.app).await.assert(StatusCode::OK);
    let deleted = call(Method::DELETE, &stop_path(&sheet[1])).token(&w.owner.token);
    deleted.send(&w.app).await.assert(StatusCode::NO_CONTENT);
    let deleted_at = "SELECT deleted_at::text FROM fuel_stops WHERE id = $1::uuid";
    let deleted_at = || {
        sqlx::query_scalar::<_, String>(deleted_at)
            .bind(sheet[1]["stop"]["id"].as_str().unwrap())
            .fetch_one(&w.pool)
    };
    let before = deleted_at().await.unwrap();

    // The numbers to show before the question.
    let part = &w.show(&w.owner, &body).await.json["vehicles"][0];
    let counts = ["fuel_stops", "remaining", "changed"].map(|key| part[key].as_i64().unwrap());
    assert_eq!(counts, [3, 2, 1]);

    let reply = w.undo(&w.owner, &body).await;
    reply.assert(StatusCode::OK);
    let part = &reply.json["vehicles"][0];
    assert!(part["undone_at"].is_string());
    assert_eq!(
        (&part["remaining"], &part["can_undo"]),
        (&json!(0), &json!(false))
    );
    let stops = w.stops(&w.owner, own).await;
    let left: Vec<&Value> = stops.iter().map(|stop| &stop["id"]).collect();
    assert_eq!(left, [&first["id"], &later["id"]]);
    // 40 L over 8000 km would be wrong: the stop after the gap has the mark.
    assert_eq!(stops[0]["missed_previous"], false);
    assert_eq!(stops[1]["missed_previous"], true);
    assert_eq!(stops[1]["consumption"]["state"], "void");
    // What was deleted before keeps its own 30 days.
    assert_eq!(deleted_at().await.unwrap(), before);
    let entry = json!({ "vehicles": [
        { "vehicle_id": own, "fuel_stops": 2, "marked": 1, "vehicle_deleted": false }
    ] });
    assert_eq!(w.audit("import_undone").await, std::slice::from_ref(&entry));

    // Again: nothing happens. The file can come back under new IDs.
    let again = w.undo(&w.owner, &body).await;
    again.assert(StatusCode::OK);
    assert_eq!(again.json, reply.json);
    assert_eq!(w.audit("import_undone").await, [entry]);
    let sheet: Vec<Value> = (2..=4)
        .map(|day| row(day, json!((day * 1000).to_string()), json!({})))
        .collect();
    w.stored(&w.owner, &import(&[into(own, &sheet)])).await;
}

/// A vehicle the import created goes with it, unless something else is on it by now.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_undo_deletes_only_a_vehicle_with_nothing_else(pool: PgPool) {
    let w = world(pool).await;
    let names = [
        "alone",
        "stop",
        "deleted stop",
        "plate",
        "shared",
        "cost",
        "date",
    ];
    let vehicles: Vec<Value> = names
        .iter()
        .map(|name| into_new(name, &rows(&[1000, 2000])))
        .collect();
    let body = import(&vehicles);
    w.stored(&w.owner, &body).await;
    let id = |at: usize| -> Uuid {
        vehicles[at]["vehicle_id"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap()
    };
    let later = row(9, json!("9000"), json!({}));
    let kept = w.typed(&w.owner, id(1), &later).await;
    let gone = row(9, json!("9000"), json!({}));
    let gone = w.typed(&w.owner, id(2), &gone).await;
    let path = format!(
        "/api/v1/vehicles/{}/fuel-stops/{}",
        id(2),
        gone["id"].as_str().unwrap()
    );
    let delete = call(Method::DELETE, &path).token(&w.owner.token);
    delete.send(&w.app).await.assert(StatusCode::NO_CONTENT);
    let plate = call(Method::POST, &format!("/api/v1/vehicles/{}/plates", id(3)))
        .token(&w.owner.token)
        .json(&json!({ "plate": "TEST 1" }));
    plate.send(&w.app).await.assert(StatusCode::CREATED);
    w.share(id(4), &w.other, "read_only").await;
    let cost = call(Method::POST, &format!("/api/v1/vehicles/{}/costs", id(5)))
        .token(&w.owner.token)
        .json(&json!({
            "occurred_at": "2026-03-09T08:00:00+01:00", "category": "service", "amount": "80"
        }));
    cost.send(&w.app).await.assert(StatusCode::CREATED);
    let plan = call(Method::POST, &format!("/api/v1/vehicles/{}/plans", id(6)))
        .token(&w.owner.token)
        .json(&json!({ "kind": "task", "category": "inspection", "due_date": "2027-03-31" }));
    plan.send(&w.app).await.assert(StatusCode::CREATED);

    let removes = |reply: &Reply| -> Vec<bool> {
        let parts = reply.json["vehicles"].as_array().unwrap();
        parts
            .iter()
            .map(|part| part["removes_vehicle"].as_bool().unwrap())
            .collect()
    };
    let shown = w.show(&w.owner, &body).await;
    assert_eq!(
        removes(&shown),
        [true, false, false, false, false, false, false]
    );
    w.undo(&w.owner, &body).await.assert(StatusCode::OK);
    let list = get_as("/api/v1/vehicles", &w.owner.token)
        .send(&w.app)
        .await;
    let left: Vec<&str> = list
        .json
        .as_array()
        .unwrap()
        .iter()
        .map(|vehicle| vehicle["name"].as_str().unwrap())
        .collect();
    let expected = [
        "cost",
        "date",
        "deleted stop",
        "plate",
        "shared",
        "stop",
        "Vehicle of owner",
    ];
    assert_eq!(left, expected);
    let stops = w.stops(&w.owner, id(1)).await;
    assert_eq!(stops.len(), 1);
    assert_eq!(stops[0]["id"], kept["id"]);
    assert_eq!(w.audit("vehicle_deleted").await.len(), 1);
}

/// A member imports into a shared vehicle and one of their own: the vehicle's owner sees and undoes
/// that part alone, and the member needs their right for as long as they want to undo.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn everyone_undoes_only_what_is_theirs(pool: PgPool) {
    let w = world(pool).await;
    let (member, owner) = (&w.other, &w.owner);
    let shared = owner.vehicle;
    w.share(shared, member, "member").await;
    let store = async || {
        let vehicles = [
            into(member.vehicle, &rows(&[1000, 2000])),
            into(shared, &rows(&[1000, 2000])),
        ];
        let body = import(&vehicles);
        w.stored(member, &body).await;
        body
    };
    let left = async || {
        (
            w.stops(member, member.vehicle).await.len(),
            w.stops(owner, shared).await.len(),
        )
    };

    let body = store().await;
    let seen = w.show(owner, &body).await;
    seen.assert(StatusCode::OK);
    assert_eq!(seen.json["own"], false);
    let parts = seen.json["vehicles"].as_array().unwrap();
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0]["vehicle_id"], json!(shared));
    let list = get_as("/api/v1/imports", &owner.token).send(&w.app).await;
    assert_eq!(list.json, json!([seen.json]));
    w.undo(owner, &body).await.assert(StatusCode::OK);
    assert_eq!(left().await, (2, 0));
    // The rest is still the member's to undo.
    w.undo(member, &body).await.assert(StatusCode::OK);
    assert_eq!(left().await, (0, 0));

    // Read-only by now: their own part goes, the shared vehicle keeps its stops.
    let body = store().await;
    w.share(shared, member, "read_only").await;
    w.undo(member, &body).await.assert(StatusCode::OK);
    assert_eq!(left().await, (0, 2));
    w.undo(member, &body).await.assert(StatusCode::FORBIDDEN);
    // Not a member any more: nothing about the vehicle is told, only what they imported.
    w.unshare(shared).await;
    let part = &w.show(member, &body).await.json["vehicles"][1];
    assert_eq!(part["fuel_stops"], 2);
    for key in ["vehicle_name", "remaining", "changed"] {
        assert_eq!(part[key], Value::Null, "{key}");
    }
    w.undo(member, &body).await.assert(StatusCode::FORBIDDEN);
    assert_eq!(left().await, (0, 2));
}

/// How long the largest import takes. Not a check: `./dev cargo test --test imports -- --ignored`.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
#[ignore = "a measurement"]
async fn the_largest_import(pool: PgPool) {
    let w = world(pool).await;
    let start = time::Date::from_calendar_date(2010, time::Month::January, 1).unwrap();
    let sheet: Vec<Value> = (0..5000_i32)
        .map(|at| {
            let day = start + time::Duration::days(at.into());
            let at_noon = format!("{day}T12:00:00+01:00");
            let changes = json!({ "occurred_at": at_noon, "is_full": true });
            row(1, json!((1000 + at * 100).to_string()), changes)
        })
        .collect();
    let body = import(&[into(w.owner.vehicle, &sheet)]);
    println!("{} bytes", serde_json::to_vec(&body).unwrap().len());
    for (what, body) in [("check", checked(&body)), ("store", body.clone())] {
        let started = std::time::Instant::now();
        let reply = w.send(&w.owner, &body).await;
        assert!(reply.status.is_success(), "{}", reply.json);
        println!("{what}: {:?}", started.elapsed());
    }
    let started = std::time::Instant::now();
    w.undo(&w.owner, &body).await.assert(StatusCode::OK);
    println!("undo: {:?}", started.elapsed());
}
