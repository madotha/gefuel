//! What the history table needs (architecture, sections 4 and 5): the filters of the list with its
//! totals, and actions on several stops at once. The rights are in the matrix of
//! `tests/server/vehicles.rs`, which marks a deletion needs in the tests of `gefuel-calc`.

use crate::common;

use std::time::Instant;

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

async fn seed_vehicle(pool: &PgPool, owner: Uuid) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO vehicles (owner_id, name, fuel_type, currency)
         VALUES ($1, 'Vehicle', 'petrol', 'CHF') RETURNING id",
    )
    .bind(owner)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn setup(pool: PgPool) -> Setup {
    let owner = create_user(&pool, "owner", PASSWORD, NewUser::default()).await;
    let vehicle = seed_vehicle(&pool, owner).await;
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

/// 40 L for 80.00 on a day of March 2026.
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

/// What a batch names of these stops.
fn named(stops: &[&Value]) -> Value {
    stops
        .iter()
        .map(|stop| json!({ "id": stop["id"], "version": stop["version"] }))
        .collect()
}

fn outcomes(reply: &Reply) -> Vec<(&str, Option<&str>)> {
    reply.assert(StatusCode::OK);
    reply.json["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["outcome"].as_str().unwrap(), r["code"].as_str()))
        .collect()
}

const DONE: (&str, Option<&str>) = ("done", None);
const GONE: (&str, Option<&str>) = ("skipped", Some("gone"));
const CHANGED: (&str, Option<&str>) = ("skipped", Some("changed"));

impl Setup {
    fn stops(&self) -> String {
        format!("/api/v1/vehicles/{}/fuel-stops", self.vehicle)
    }

    async fn created(&self, body: &Value) -> Value {
        let reply = call(Method::POST, &self.stops())
            .token(&self.token)
            .json(body)
            .send(&self.app)
            .await;
        reply.assert(StatusCode::CREATED);
        reply.json
    }

    async fn show(&self, stop: &Value) -> Reply {
        let path = format!("{}/{}", self.stops(), stop["id"].as_str().unwrap());
        get_as(&path, &self.token).send(&self.app).await
    }

    async fn list(&self, query: &str) -> Reply {
        get_as(&format!("{}{query}", self.stops()), &self.token)
            .send(&self.app)
            .await
    }

    async fn batch(&self, body: &Value) -> Reply {
        call(Method::POST, &format!("{}/batch", self.stops()))
            .token(&self.token)
            .json(body)
            .send(&self.app)
            .await
    }

    async fn act(&self, action: &str, stops: &Value) -> Reply {
        self.batch(&json!({ "action": action, "stops": stops }))
            .await
    }

    /// Another person's edit: the note, and with it the version.
    async fn edited_meanwhile(&self, stop: &Value) {
        sqlx::query(
            "UPDATE fuel_stops SET note = 'meanwhile', version = version + 1 WHERE id = $1::uuid",
        )
        .bind(stop["id"].as_str().unwrap())
        .execute(&self.pool)
        .await
        .unwrap();
    }

    /// (action, target) of the audit entries about stops, without the creations.
    async fn audit(&self) -> Vec<(String, String)> {
        sqlx::query_as(
            "SELECT action, target_id::text FROM audit_log
             WHERE action LIKE 'fuel_stop%' AND action <> 'fuel_stop_created' ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    /// Full stops on every second day, 500 km apart.
    async fn full_stops(&self, count: u8) -> Vec<Value> {
        let mut stops = Vec::new();
        for n in 0..count {
            let km = 10_000 + 500 * u32::from(n);
            stops.push(self.created(&stop(1 + 2 * n, json!(km.to_string()))).await);
        }
        stops
    }

    /// The marks of these stops now.
    async fn marks(&self, stops: &[Value]) -> Vec<bool> {
        let mut marks = Vec::new();
        for stop in stops {
            marks.push(self.show(stop).await.json["missed_previous"] == true);
        }
        marks
    }
}

/// The versions the deletion answered, for the undo.
fn done(reply: &Reply) -> Value {
    reply.json["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["outcome"] == "done")
        .map(|r| json!({ "id": r["id"], "version": r["version"] }))
        .collect()
}

// ---------------------------------------------------------------------------
// The list

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_list_is_filtered_and_the_totals_follow(pool: PgPool) {
    let s = setup(pool).await;
    let old = with(
        stop(1, json!("9000")),
        &json!({ "occurred_at": "2024-12-31T23:30:00-05:00", "station_name": "Zoë Tankstelle" }),
    );
    s.created(&old).await;
    s.created(&with(
        stop(1, json!("10000")),
        &json!({ "note": "Ölwechsel\n100% fällig" }),
    ))
    .await;
    s.created(&with(
        stop(5, json!("10500")),
        &json!({ "tags": ["Ferien", "a_b"] }),
    ))
    .await;
    let last = with(
        stop(9, json!("11000")),
        &json!({ "station_name": "ZOE  Süd", "volume_l": "30.5", "pump_total": "70.10" }),
    );
    s.created(&last).await;

    let all = s.list("").await;
    all.assert(StatusCode::OK);
    assert_eq!(
        all.json["matching"],
        json!({ "stop_count": 4, "volume_l": "150.5", "paid_total": "310.10", "currency": "CHF" })
    );
    // The date as entered, not the one in UTC.
    assert_eq!(all.json["years"], json!([2026, 2024]));

    for (query, days) in [
        ("year=2024", &["2024-12-31"][..]),
        ("year=2025", &[]),
        ("q=zoe", &["2026-03-09", "2024-12-31"]),
        ("q=zo%C3%AB%20s", &["2026-03-09"]), // "zoë s": one space for two
        ("q=zoe&year=2026", &["2026-03-09"]),
        ("q=OLWECHSEL", &["2026-03-01"]),
        ("q=olwechsel%20100", &["2026-03-01"]), // across the line break
        ("q=ferien", &["2026-03-05"]),
        ("q=%25", &["2026-03-01"]), // a percent sign is one
        ("q=_", &["2026-03-05"]),
        ("q=a.b", &[]),
        ("q=%5C", &[]),
        ("q=%CC%81", &[]), // nothing but an accent
        (
            "q=%20",
            &["2026-03-09", "2026-03-05", "2026-03-01", "2024-12-31"],
        ),
    ] {
        let page = s.list(&format!("?{query}")).await;
        page.assert(StatusCode::OK);
        let found: Vec<&str> = page.json["stops"]
            .as_array()
            .unwrap()
            .iter()
            .map(|stop| stop["local_date"].as_str().unwrap())
            .collect();
        assert_eq!(found, days, "{query}");
        assert_eq!(page.json["matching"]["stop_count"], days.len(), "{query}");
        assert_eq!(page.json["years"], json!([2026, 2024]), "{query}");
        // The months say the same as the rows.
        let months = get_as(&format!("{}/months?{query}", s.stops()), &s.token)
            .send(&s.app)
            .await;
        months.assert(StatusCode::OK);
        let months = months.json.as_array().unwrap().clone();
        let count: i64 = months
            .iter()
            .map(|m| m["stop_count"].as_i64().unwrap())
            .sum();
        assert_eq!(usize::try_from(count).unwrap(), days.len(), "{query}");
    }

    // The consumption is that of all stops, also when the one before is filtered out.
    let page = s.list("?q=zoe&year=2026").await;
    assert_eq!(page.json["stops"][0], all.json["stops"][0]);
    assert_eq!(page.json["stops"][0]["consumption"]["l_per_100km"], "6.10");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_filtered_list_is_paged(pool: PgPool) {
    let s = setup(pool).await;
    sqlx::query(
        "INSERT INTO fuel_stops (vehicle_id, occurred_at, local_date, utc_offset_minutes,
             volume_l, price_entry, pump_total, pump_price_per_l, paid_total, currency, fx_rate,
             fx_source, paid_total_vehicle, note)
         SELECT $1, t.at, t.at::date, 0, 40, 'total', 80, 2, 80, 'CHF', 1, 'same', 80,
                CASE WHEN n % 2 = 0 THEN 'even' END
         FROM generate_series(1, 210) n,
              LATERAL (SELECT TIMESTAMPTZ '2025-01-01T00:00Z' + n * interval '1 day') t(at)",
    )
    .bind(s.vehicle)
    .execute(&s.pool)
    .await
    .unwrap();
    let page = s.list("?limit=200").await;
    assert_eq!(page.json["stops"].as_array().unwrap().len(), 200);
    let first = s.list("?q=even&limit=60").await;
    assert_eq!(first.json["stops"].as_array().unwrap().len(), 60);
    let cursor = first.json["next_cursor"].as_str().unwrap();
    let second = s.list(&format!("?q=even&limit=60&before={cursor}")).await;
    assert_eq!(second.json["stops"].as_array().unwrap().len(), 45);
    assert_eq!(second.json["next_cursor"], Value::Null);
    // The totals are those of all pages.
    assert_eq!(second.json["matching"], first.json["matching"]);
    assert_eq!(second.json["matching"]["stop_count"], 105);
    assert_eq!(second.json["matching"]["paid_total"], "8400.00");

    for (query, field, code) in [
        ("limit=201", "limit", "out_of_range"),
        ("limit=0", "limit", "out_of_range"),
        ("limit=x", "limit", "invalid"),
        ("year=26", "year", "out_of_range"),
        ("year=-1", "year", "invalid"),
        ("q=%00", "q", "invalid"),
        (&format!("q={}", "x".repeat(101)), "q", "too_long"),
        ("page=2", "before", "invalid"),
    ] {
        let reply = s.list(&format!("?{query}")).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.json["errors"],
            json!([{ "field": field, "code": code }]),
            "{query}"
        );
    }
}

// ---------------------------------------------------------------------------
// Several stops at once

/// Every outcome of a deletion in one request; a repeat after a lost answer changes nothing.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_deletion_answers_for_every_stop(pool: PgPool) {
    let s = setup(pool).await;
    let stops = s.full_stops(4).await;
    s.edited_meanwhile(&stops[1]).await;
    let other = seed_vehicle(&s.pool, s.owner).await;
    let foreign: Uuid = sqlx::query_scalar(
        "INSERT INTO fuel_stops (vehicle_id, occurred_at, local_date, utc_offset_minutes, volume_l,
             price_entry, pump_total, pump_price_per_l, paid_total, currency, fx_rate, fx_source,
             paid_total_vehicle)
         VALUES ($1, '2026-03-01Z', '2026-03-01', 0, 40, 'total', 80, 2, 80, 'CHF', 1, 'same', 80)
         RETURNING id",
    )
    .bind(other)
    .fetch_one(&s.pool)
    .await
    .unwrap();
    let foreign = json!({ "id": foreign, "version": 1 });
    let request = named(&[&stops[3], &stops[1], &foreign, &stops[0]]);

    let reply = s.act("delete", &request).await;
    assert_eq!(outcomes(&reply), [DONE, CHANGED, GONE, DONE]);
    let results = &reply.json["results"];
    for (n, stop) in [
        (0, &stops[3]),
        (1, &stops[1]),
        (2, &foreign),
        (3, &stops[0]),
    ] {
        assert_eq!(results[n]["id"], stop["id"], "in the order of the request");
    }
    assert_eq!(results[0]["version"], 2);
    assert_eq!(results[1]["version"], Value::Null);
    assert_eq!(results[1]["current"], s.show(&stops[1]).await.json);
    assert_eq!(results[1]["current"]["note"], "meanwhile");
    let left = s.list("").await;
    assert_eq!(left.json["matching"]["stop_count"], 2);
    let kept: bool =
        sqlx::query_scalar("SELECT deleted_at IS NULL FROM fuel_stops WHERE vehicle_id = $1")
            .bind(other)
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert!(kept, "the stop of the other vehicle");
    let id = |stop: &Value| stop["id"].as_str().unwrap().to_owned();
    let entries = [
        ("fuel_stop_deleted".to_owned(), id(&stops[3])),
        ("fuel_stop_deleted".to_owned(), id(&stops[0])),
    ];
    assert_eq!(s.audit().await, entries);

    let again = s.act("delete", &request).await;
    assert_eq!(outcomes(&again), [GONE, CHANGED, GONE, GONE]);
    assert_eq!(s.audit().await, entries, "the repeat did nothing");
}

/// Undo: one that no longer fits is refused and stays deleted, the others come back.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_refused_restore_leaves_the_others(pool: PgPool) {
    let s = setup(pool).await;
    let stops = s.full_stops(4).await;
    let reply = s
        .act("delete", &named(&[&stops[3], &stops[2], &stops[1]]))
        .await;
    assert_eq!(outcomes(&reply), [DONE; 3]);
    let undo = done(&reply);
    // Somebody logs 10 900 km on the day before the stop with 10 500 km.
    let blocker = s.created(&stop(2, json!("10900"))).await;
    let reply = s.act("restore", &undo).await;
    assert_eq!(
        outcomes(&reply),
        [DONE, DONE, ("refused", Some("odometer_out_of_order"))]
    );
    let result = &reply.json["results"][2];
    assert_eq!(result["version"], Value::Null);
    assert_eq!(result["neighbours"]["previous"]["id"], blocker["id"]);
    s.show(&stops[1]).await.assert(StatusCode::NOT_FOUND);
    s.show(&stops[2]).await.assert(StatusCode::OK);
    let restored = s.audit().await.into_iter().skip(3);
    assert!(
        restored.eq([&stops[2], &stops[3]].map(|stop| (
            "fuel_stop_restored".to_owned(),
            stop["id"].as_str().unwrap().to_owned()
        ))),
        "from the oldest to the newest, and none for the refused one"
    );

    // Repeated: what is back stays as it is and is `done`, the refused one is tried again.
    let versions = reply.json["results"].clone();
    s.act("delete", &named(&[&blocker])).await;
    let again = s.act("restore", &undo).await;
    assert_eq!(outcomes(&again), [DONE, DONE, DONE]);
    assert_eq!(again.json["results"][0]["version"], versions[0]["version"]);
}

/// A stop that somebody restored and deleted again: that deletion is not undone.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_undo_leaves_a_later_deletion_alone(pool: PgPool) {
    let s = setup(pool).await;
    let stops = s.full_stops(2).await;
    let undo = done(&s.act("delete", &named(&[&stops[0], &stops[1]])).await);
    let back = s.act("restore", &json!([undo[0]])).await;
    s.act("delete", &done(&back)).await;
    let reply = s.act("restore", &undo).await;
    assert_eq!(outcomes(&reply), [GONE, DONE]);
    s.show(&stops[0]).await.assert(StatusCode::NOT_FOUND);
}

/// The question is about all of them together: two places, each with its own stop to mark, and
/// a stop that is skipped counts as staying.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_deletion_with_gaps_asks_once_and_marks_together(pool: PgPool) {
    let s = setup(pool).await;
    let stops = s.full_stops(7).await;
    let before = s.list("").await.json;
    // 1 and 2 are one place, 4 another; the newest needs no mark.
    let chosen = named(&[&stops[6], &stops[4], &stops[2], &stops[1]]);
    let ask = json!({ "action": "delete", "stops": chosen, "on_gap": "ask" });
    let reply = s.batch(&ask).await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "consumption_gap");
    let next = reply.json["next_stops"].clone();
    assert_eq!(
        next,
        json!([
            { "id": stops[3]["id"], "version": 1, "local_date": "2026-03-07" },
            { "id": stops[5]["id"], "version": 1, "local_date": "2026-03-11" },
        ])
    );
    assert_eq!(s.list("").await.json, before, "asking changes nothing");
    assert_eq!(s.audit().await, []);

    // One of the two changed since: neither deleted nor marked, the answer has the new version.
    s.edited_meanwhile(&stops[5]).await;
    let agreed = |next: &Value| {
        let next: Vec<&Value> = next.as_array().unwrap().iter().collect();
        json!({ "action": "delete", "stops": chosen, "on_gap": "mark", "next_stops": named(&next) })
    };
    let reply = s.batch(&agreed(&next)).await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.json["next_stops"][1]["version"], 2);
    assert_eq!(s.list("").await.json["matching"]["stop_count"], 7);

    let reply = s.batch(&agreed(&reply.json["next_stops"])).await;
    assert_eq!(outcomes(&reply), [DONE; 4]);
    let left = [stops[0].clone(), stops[3].clone(), stops[5].clone()];
    assert_eq!(s.marks(&left).await, [false, true, true]);
    assert_eq!(s.audit().await.len(), 6, "four deletions, two marks");

    let undone = s.act("restore", &done(&reply)).await;
    assert_eq!(outcomes(&undone), [DONE; 4]);
    assert_eq!(s.marks(&stops).await, [false; 7]);
    let consumption = |list: &Value| -> Vec<Value> {
        let stops = list["stops"].as_array().unwrap().iter();
        stops.map(|stop| stop["consumption"].clone()).collect()
    };
    assert_eq!(consumption(&s.list("").await.json), consumption(&before));
}

/// More stops than one batch takes: the question comes once and before anything is deleted, the
/// parts follow from the newest to the oldest and mark as they go, and undoing them the other way
/// round takes every mark back.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_deletion_in_parts_asks_before_the_first(pool: PgPool) {
    let s = setup(pool).await;
    let stops = s.full_stops(8).await;
    let before = s.list("").await.json;
    let ask = async |stops: &Value| {
        call(Method::POST, &format!("{}/gaps", s.stops()))
            .token(&s.token)
            .json(&json!({ "stops": stops }))
            .send(&s.app)
            .await
    };
    // One place of three (2 to 4) that the parts cut in two, and one of its own (6).
    let chosen = named(&[&stops[6], &stops[4], &stops[3], &stops[2]]);
    let reply = ask(&chosen).await;
    reply.assert(StatusCode::OK);
    let ids = |reply: &Reply| -> Vec<Value> {
        let next = reply.json["next_stops"].as_array().unwrap().iter();
        next.map(|stop| stop["id"].clone()).collect()
    };
    assert_eq!(
        ids(&reply),
        [stops[5]["id"].clone(), stops[7]["id"].clone()]
    );
    assert_eq!(s.list("").await.json, before, "asking changes nothing");
    assert_eq!(s.audit().await, []);

    let mut undo = Vec::new();
    for part in [[6, 4], [3, 2]] {
        let part = named(&part.map(|i: usize| &stops[i]));
        let mut body = json!({ "action": "delete", "stops": part, "on_gap": "ask" });
        let mut reply = s.batch(&body).await;
        if reply.status == StatusCode::CONFLICT {
            let next: Vec<&Value> = reply.json["next_stops"]
                .as_array()
                .unwrap()
                .iter()
                .collect();
            body["on_gap"] = json!("mark");
            body["next_stops"] = named(&next);
            reply = s.batch(&body).await;
        }
        assert_eq!(outcomes(&reply), [DONE; 2]);
        undo.push(done(&reply));
    }
    let left = [0, 1, 5, 7].map(|i: usize| stops[i].clone());
    assert_eq!(s.marks(&left).await, [false, false, true, true]);
    for part in undo.iter().rev() {
        assert_eq!(outcomes(&s.act("restore", part).await), [DONE; 2]);
    }
    assert_eq!(s.marks(&stops).await, [false; 8]);

    // Without the oldest stops nothing runs across the gap; a changed stop counts as staying.
    let oldest = named(&[&s.show(&stops[0]).await.json]);
    assert_eq!(ids(&ask(&oldest).await), [Value::Null; 0]);
    s.edited_meanwhile(&stops[1]).await;
    assert_eq!(ids(&ask(&named(&[&stops[1]])).await), [Value::Null; 0]);
    let reply = ask(&json!([])).await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    let many: Value = (0..5001)
        .map(|_| json!({ "id": Uuid::now_v7(), "version": 1 }))
        .collect();
    let reply = ask(&many).await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.json["errors"][0]["code"], "too_many");
}

/// A stop that changed is not deleted, so it is no gap: here it is even the one to mark.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_skipped_stop_stays_in_the_timeline(pool: PgPool) {
    let s = setup(pool).await;
    let stops = s.full_stops(4).await;
    s.edited_meanwhile(&stops[2]).await;
    let chosen = named(&[&stops[1], &stops[2]]);
    let ask = json!({ "action": "delete", "stops": chosen, "on_gap": "ask" });
    let reply = s.batch(&ask).await;
    reply.assert(StatusCode::CONFLICT);
    let next = &reply.json["next_stops"];
    assert_eq!(next.as_array().unwrap().len(), 1);
    assert_eq!(next[0]["id"], stops[2]["id"]);
    let reply = s
        .batch(&json!({
            "action": "delete", "stops": chosen, "on_gap": "mark", "next_stops": named(&[&next[0]])
        }))
        .await;
    assert_eq!(outcomes(&reply), [DONE, CHANGED]);
    let current = &reply.json["results"][1]["current"];
    assert_eq!(current["missed_previous"], true, "as it is after the mark");
    assert_eq!(current["version"], 3);

    // Nothing left to delete: nothing to ask either.
    let gone = json!({ "action": "delete", "stops": named(&[&stops[1]]), "on_gap": "ask" });
    assert_eq!(outcomes(&s.batch(&gone).await), [GONE]);
}

/// Only a part comes back: a mark goes when its place is whole again, stays while a stop is
/// missing in its segment, and moves when a restored full tank separates the two. A mark
/// changed since is the user's.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn marks_follow_a_partial_undo(pool: PgPool) {
    let s = setup(pool).await;
    let stops = s.full_stops(7).await;
    let delete = async |chosen: Vec<Value>| -> Value {
        let mut now = Vec::new();
        for stop in &chosen {
            now.push(s.show(stop).await.json);
        }
        let mut body = json!({
            "action": "delete", "stops": named(&now.iter().collect::<Vec<_>>()), "on_gap": "ask"
        });
        let next = s.batch(&body).await.json["next_stops"].clone();
        body["on_gap"] = json!("mark");
        body["next_stops"] = named(&next.as_array().unwrap().iter().collect::<Vec<_>>());
        done(&s.batch(&body).await)
    };
    // Two places: the one that is whole again loses its mark.
    let undo = delete(vec![stops[1].clone(), stops[4].clone()]).await;
    let left = [stops[2].clone(), stops[5].clone()];
    assert_eq!(s.marks(&left).await, [true, true]);
    s.act("restore", &json!([undo[0]])).await;
    assert_eq!(s.marks(&left).await, [false, true]);
    // The endpoint for one stop follows the same rule.
    let path = format!("{}/{}/restore", s.stops(), stops[4]["id"].as_str().unwrap());
    let reply = call(Method::POST, &path).token(&s.token).send(&s.app).await;
    reply.assert(StatusCode::OK);
    assert_eq!(s.marks(&stops).await, [false; 7]);

    // Neighbours: the mark moves to the later one while the earlier one is missing.
    let undo = delete(vec![stops[1].clone(), stops[2].clone()]).await;
    let reply = s.act("restore", &json!([undo[1]])).await;
    assert_eq!(s.marks(&stops[2..4]).await, [true, false]);
    assert_eq!(
        reply.json["results"][0]["version"],
        s.show(&stops[2]).await.json["version"],
        "the version after the mark"
    );
    s.act("restore", &json!([undo[0]])).await;

    // Edited since: the mark stays, also when everything is back.
    let undo = delete(vec![stops[4].clone()]).await;
    s.edited_meanwhile(&stops[5]).await;
    s.act("restore", &undo).await;
    assert_eq!(s.marks(&stops[5..6]).await, [true]);
}

/// Two deletions one after the other in one segment: the first one's mark stands for the second
/// too, about which nobody was asked. It stays when only the first comes back.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_mark_of_a_deletion_stands_for_a_later_one(pool: PgPool) {
    let s = setup(pool).await;
    let mut stops = vec![s.created(&stop(1, json!("10000"))).await];
    for (day, km) in [(3, "10500"), (5, "11000")] {
        let partial = with(stop(day, json!(km)), &json!({ "is_full": false }));
        stops.push(s.created(&partial).await);
    }
    stops.push(s.created(&stop(7, json!("11500"))).await);
    let marks = |at: usize| s.marks(&stops[at..=at]);

    let mut delete = json!({ "action": "delete", "stops": named(&[&stops[2]]), "on_gap": "mark" });
    delete["next_stops"] = named(&[&stops[3]]);
    let first = done(&s.batch(&delete).await);
    assert_eq!(marks(3).await, [true]);
    let delete = json!({ "action": "delete", "stops": named(&[&stops[1]]), "on_gap": "ask" });
    let second = done(&s.batch(&delete).await);

    let reply = s.act("restore", &first).await;
    assert_eq!(outcomes(&reply), [DONE]);
    assert_eq!(marks(3).await, [true], "one is still missing");
    let reply = s.act("restore", &second).await;
    assert_eq!(outcomes(&reply), [DONE]);
    assert_eq!(marks(3).await, [false], "everything is back");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_station_is_set_and_nothing_else(pool: PgPool) {
    let s = setup(pool).await;
    let foreign = json!({
        "station_name": "Old", "station_lat": "47.1", "station_lon": "8.1", "currency": "EUR",
        "fx_rate": "0.95", "coupon_per_l": "0.05", "fuel_type": "other", "fuel_type_other": "E85",
        "tags": ["a"], "note": "n", "is_full": false, "price_entry": "unit",
        "pump_price_per_l": "1.859"
    });
    let mut typed = with(stop(1, json!("10000")), &foreign);
    typed.as_object_mut().unwrap().remove("pump_total");
    let one = s.created(&typed).await;
    let two = s.created(&stop(5, json!(null))).await;
    let three = s.created(&stop(9, json!("11000"))).await;
    s.edited_meanwhile(&three).await;
    let chosen = named(&[&one, &two, &three]);
    let set = json!({ "action": "set_station", "stops": chosen, "station_name": " Shell Süd " });
    let reply = s.batch(&set).await;
    assert_eq!(outcomes(&reply), [DONE, DONE, CHANGED]);
    assert_eq!(reply.json["results"][0]["version"], 2);

    let mut now = s.show(&one).await.json;
    let new = json!({
        "station_name": "Shell Süd", "station_lat": null, "station_lon": null, "version": 2,
        "updated_at": now["updated_at"]
    });
    assert_eq!(now, with(one.clone(), &new), "everything else as it was");
    let detail: Value = sqlx::query_scalar(
        "SELECT detail FROM audit_log WHERE action = 'fuel_stop_updated' ORDER BY id LIMIT 1",
    )
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(
        detail["fields"],
        json!(["station_name", "station_position"]),
        "names, no contents"
    );

    // Sent again after a lost answer: the station is there, nothing is written.
    let again = s.batch(&set).await;
    assert_eq!(outcomes(&again), [DONE, DONE, CHANGED]);
    assert_eq!(again.json["results"][0]["version"], 2);
    // With a pin.
    let set = with(
        set,
        &json!({ "station_lat": "47.5", "station_lon": "8.5", "station_osm_id": "node/1",
        "stops": [{ "id": one["id"], "version": 2 }] }),
    );
    assert_eq!(outcomes(&s.batch(&set).await), [DONE]);
    now = s.show(&one).await.json;
    assert_eq!(
        (&now["station_lat"], &now["station_lon"]),
        (&json!("47.5"), &json!("8.5"))
    );
    assert_eq!(now["station_osm_id"], "node/1");
}

/// A request that is wrong as a whole does nothing.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_batch_is_checked_as_a_whole(pool: PgPool) {
    let s = setup(pool).await;
    let one = s.created(&stop(1, json!("10000"))).await;
    let chosen = named(&[&one]);
    let many = |n: usize| -> Value {
        let ids = (0..n).map(|_| json!({ "id": Uuid::now_v7(), "version": 1 }));
        ids.collect()
    };
    let all_gone = s.act("delete", &many(200)).await;
    assert_eq!(outcomes(&all_gone), [GONE; 200]);
    for (body, field, code) in [
        (
            json!({ "action": "delete", "stops": [] }),
            "stops",
            "required",
        ),
        (
            json!({ "action": "delete", "stops": many(201) }),
            "stops",
            "too_many",
        ),
        (
            json!({ "action": "delete", "stops": named(&[&one, &one]) }),
            "stops",
            "duplicate",
        ),
        (
            json!({ "action": "burn", "stops": chosen }),
            "body",
            "invalid",
        ),
        (
            json!({ "action": "set_station", "stops": chosen }),
            "station_name",
            "required",
        ),
        (
            json!({ "action": "set_station", "stops": chosen, "station_name": "  " }),
            "station_name",
            "required",
        ),
        (
            json!({ "action": "set_station", "stops": chosen, "station_name": "S", "station_lat": "1" }),
            "station_lon",
            "required",
        ),
        (
            json!({ "action": "delete", "stops": chosen, "station_name": "S" }),
            "station_name",
            "not_allowed",
        ),
        (
            json!({ "action": "restore", "stops": chosen, "on_gap": "ask" }),
            "on_gap",
            "not_allowed",
        ),
        (
            json!({ "action": "delete", "stops": chosen, "on_gap": "mark" }),
            "next_stops",
            "required",
        ),
        (
            json!({ "action": "delete", "stops": chosen, "next_stops": [] }),
            "next_stops",
            "not_allowed",
        ),
    ] {
        let reply = s.batch(&body).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.json["errors"],
            json!([{ "field": field, "code": code }]),
            "{body}"
        );
    }
    assert_eq!(s.show(&one).await.json, one);
}

/// Not part of a run: prints how long a batch holds the vehicle's lock.
/// `./dev cargo test --release -p gefuel --test history -- --ignored --nocapture`
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
#[ignore = "a measurement"]
async fn how_long_200_of_2000_stops_take(pool: PgPool) {
    let s = setup(pool).await;
    sqlx::query(
        "INSERT INTO fuel_stops (vehicle_id, occurred_at, local_date, utc_offset_minutes, odometer_km,
             volume_l, price_entry, pump_total, pump_price_per_l, paid_total, currency, fx_rate,
             fx_source, paid_total_vehicle, note, station_name)
         SELECT $1, t.at, t.at::date, 0, n * 500, 40, 'total', 80, 2, 80, 'CHF', 1, 'same', 80,
                repeat('Notiz für später ', 10), 'Tankstelle ' || n % 20
         FROM generate_series(1, 2000) n,
              LATERAL (SELECT TIMESTAMPTZ '2016-01-01T00:00Z' + n * interval '1 day') t(at)",
    )
    .bind(s.vehicle)
    .execute(&s.pool)
    .await
    .unwrap();
    // Every second stop of the newest 400: 200 gaps, the worst case.
    let mut chosen = Vec::new();
    for page in ["?limit=200".to_owned(), String::new()] {
        let query = if page.is_empty() {
            let last: &Value = chosen.last().unwrap();
            format!("?limit=200&before={}", last["id"].as_str().unwrap())
        } else {
            page
        };
        chosen.extend(
            s.list(&query).await.json["stops"]
                .as_array()
                .unwrap()
                .clone(),
        );
    }
    let chosen: Vec<Value> = chosen.into_iter().skip(1).step_by(2).collect();
    let stops = named(&chosen.iter().collect::<Vec<_>>());
    let timed = async |what: &str, body: Value| -> Reply {
        let started = Instant::now();
        let reply = s.batch(&body).await;
        println!("{what}: {:?} ({})", started.elapsed(), reply.status);
        reply
    };
    let station = json!({ "action": "set_station", "stops": stops, "station_name": "Neu" });
    let stops = done(&timed("set the station of 200", station).await);
    let asked = timed(
        "ask",
        json!({ "action": "delete", "stops": stops, "on_gap": "ask" }),
    )
    .await;
    let next = asked.json["next_stops"].as_array().unwrap().clone();
    println!("stops to mark: {}", next.len());
    let deleted = timed(
        "delete 200 with their marks",
        json!({ "action": "delete", "stops": stops, "on_gap": "mark",
                "next_stops": named(&next.iter().collect::<Vec<_>>()) }),
    )
    .await;
    timed(
        "restore 200 with their marks",
        json!({ "action": "restore", "stops": done(&deleted) }),
    )
    .await;
    for query in ["?limit=50", "?limit=200", "?limit=200&q=spater"] {
        let started = Instant::now();
        s.list(query).await.assert(StatusCode::OK);
        println!("list {query}: {:?}", started.elapsed());
    }
}
