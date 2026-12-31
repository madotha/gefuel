//! Costs through the API, the history that merges them with the fuel stops, and the years. The role
//! matrix of the routes is in `tests/server/vehicles.rs`, the CSV and the backup in `tests/server/export.rs`,
//! automatic exchange rates in `tests/server/exchange_rates.rs`. All data is made up.

use crate::common;

use std::collections::BTreeSet;

use axum::{
    Router,
    http::{Method, StatusCode},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use common::{NewUser, Reply, app, burst, call, count, create_user, get_as, login};

const PASSWORD: &str = "correct horse battery";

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

/// An owner who is signed in, with one vehicle in CHF.
struct Setup {
    pool: PgPool,
    app: Router,
    token: String,
    owner: Uuid,
    vehicle: Uuid,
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

/// A service for 100.00 on a day of March 2026.
fn cost(day: u8) -> Value {
    json!({
        "occurred_at": format!("2026-03-{day:02}T18:00:00+01:00"), "category": "service",
        "amount": "100"
    })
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

/// The body of an edit that changes nothing, from an answer.
fn edit_of(cost: &Value) -> Value {
    let mut body = json!({});
    for key in [
        "version",
        "occurred_at",
        "category",
        "title",
        "vendor",
        "amount",
        "currency",
        "odometer_km",
        "period_from",
        "period_until",
        "warranty_until",
        "warranty_km",
        "tags",
        "note",
    ] {
        body[key] = cost[key].clone();
    }
    body
}

/// (id, version) of these costs, as a batch names them.
fn named(costs: &[&Value]) -> Value {
    costs
        .iter()
        .map(|cost| json!({ "id": cost["id"], "version": cost["version"] }))
        .collect()
}

impl Setup {
    /// A path below the vehicle.
    fn path(&self, rest: &str) -> String {
        format!("/api/v1/vehicles/{}/{rest}", self.vehicle)
    }

    async fn send(&self, method: Method, rest: &str, body: Option<&Value>) -> Reply {
        let mut request = call(method, &self.path(rest)).token(&self.token);
        if let Some(body) = body {
            request = request.json(body);
        }
        request.send(&self.app).await
    }

    async fn post(&self, rest: &str, body: &Value) -> Reply {
        self.send(Method::POST, rest, Some(body)).await
    }

    async fn created(&self, rest: &str, body: &Value) -> Value {
        let reply = self.post(rest, body).await;
        reply.assert(StatusCode::CREATED);
        reply.json
    }

    async fn get(&self, rest: &str) -> Value {
        let reply = self.send(Method::GET, rest, None).await;
        reply.assert(StatusCode::OK);
        reply.json
    }

    async fn put(&self, id: &Value, body: &Value) -> Reply {
        let path = format!("costs/{}", id.as_str().unwrap());
        self.send(Method::PUT, &path, Some(body)).await
    }

    async fn delete(&self, id: &Value) -> Reply {
        let path = format!("costs/{}", id.as_str().unwrap());
        self.send(Method::DELETE, &path, None).await
    }

    async fn audit(&self) -> Vec<(String, Option<Uuid>, Value)> {
        sqlx::query_as(
            "SELECT action, target_id, detail FROM audit_log WHERE action LIKE 'cost%' ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }
}

fn field_codes(reply: &Reply) -> BTreeSet<(String, String)> {
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let errors = reply.json["errors"].as_array().unwrap();
    errors
        .iter()
        .map(|e| (text(&e["field"]), text(&e["code"])))
        .collect()
}

fn one(field: &str, code: &str) -> BTreeSet<(String, String)> {
    BTreeSet::from([(field.to_owned(), code.to_owned())])
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_cost_is_stored_and_answered_as_entered(pool: PgPool) {
    let s = setup(pool).await;
    let id = Uuid::now_v7();
    let reply = s
        .post(
            "costs",
            &json!({
                "id": id, "occurred_at": "2026-03-08T00:30:00+02:00", "category": "tyres",
                "title": " Winter tyres ", "vendor": "Garage Example", "amount": "520.5",
                "currency": "EUR", "fx_rate": "0.95", "odometer_km": "12345.60",
                "period_from": "2026-03-08", "period_until": "2027-03-07",
                "warranty_until": "2028-03-08", "warranty_km": "52345",
                "tags": ["winter", " Winter "], "note": "line 1\nline 2"
            }),
        )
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
            "category": "tyres", "title": "Winter tyres", "vendor": "Garage Example",
            "amount": "520.50", "currency": "EUR", "fx_rate": "0.95", "fx_source": "manual",
            "fx_rate_date": null, "amount_vehicle": "494.48", "odometer_km": "12345.6",
            "odometer_fits": true, "period_from": "2026-03-08", "period_until": "2027-03-07",
            "warranty_until": "2028-03-08", "warranty_km": "52345", "tags": ["winter"],
            "note": "line 1\nline 2", "automatic": false, "plan": null, "version": 1
        })
    );
    assert_eq!(s.get(&format!("costs/{id}")).await, reply.json);

    // Done, no amount recorded: a currency or a rate without an amount means nothing.
    let bare = s
        .created(
            "costs",
            &with(
                cost(9),
                &json!({ "amount": null, "currency": "EUR", "fx_rate": "0.9" }),
            ),
        )
        .await;
    for key in ["amount", "currency", "fx_rate", "fx_source", "fx_rate_date"] {
        assert_eq!(bare[key], Value::Null, "{key}");
    }
    assert_eq!(bare["amount_vehicle"], Value::Null);
    // Nothing paid is an amount.
    let free = with(cost(9), &json!({ "amount": "0" }));
    let free = s.created("costs", &free).await;
    assert_eq!(
        (&free["amount"], &free["currency"]),
        (&json!("0.00"), &json!("CHF"))
    );

    // Unchanged values sent back are no change, also for a typed rate.
    let same = s.put(&reply.json["id"], &edit_of(&reply.json)).await;
    same.assert(StatusCode::OK);
    assert_eq!(same.json, reply.json);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn fields_are_checked_and_reported_together(pool: PgPool) {
    let s = setup(pool).await;
    let reply = s
        .post(
            "costs",
            &json!({
                "occurred_at": "yesterday", "category": "part", "title": "x".repeat(101),
                "vendor": "a\nb", "currency": "XXX", "fx_rate": "1e3", "odometer_km": "-1",
                "warranty_km": "1.25", "period_from": "08.03.2026", "warranty_until": "1885-12-31",
                "tags": ["x".repeat(31)], "note": "a\u{202e}b"
            }),
        )
        .await;
    let expected: BTreeSet<(String, String)> = [
        ("occurred_at", "invalid"),
        ("title", "too_long"),
        ("vendor", "invalid"),
        ("amount", "required"),
        ("currency", "unknown_currency"),
        ("fx_rate", "invalid"),
        ("odometer_km", "out_of_range"),
        ("warranty_km", "too_many_decimals"),
        ("period_from", "invalid"),
        ("warranty_until", "out_of_range"),
        ("tags", "too_long"),
        ("note", "invalid"),
    ]
    .into_iter()
    .map(|(field, code)| (field.to_owned(), code.to_owned()))
    .collect();
    assert_eq!(field_codes(&reply), expected);

    for (changes, field, code) in [
        (json!({ "id": Uuid::nil() }), "id", "invalid"),
        (json!({ "amount": "-1" }), "amount", "out_of_range"),
        (json!({ "amount": "1.005" }), "amount", "too_many_decimals"),
        (json!({ "amount": "1000000000" }), "amount", "too_large"),
        (json!({ "currency": "EUR" }), "fx_rate", "fx_rate_required"),
        // The rate is allowed, but nothing would be left of the amount.
        (
            json!({ "amount": "0.01", "currency": "EUR", "fx_rate": "0.0001" }),
            "fx_rate",
            "not_positive",
        ),
        (
            json!({ "period_from": "2026-03-02", "period_until": "2026-03-01" }),
            "period_until",
            "out_of_range",
        ),
        // A distance in place of the reading at which the warranty ends.
        (
            json!({ "odometer_km": "62000", "warranty_km": "62000" }),
            "warranty_km",
            "not_above_odometer",
        ),
        (
            json!({ "warranty_until": "2026-03-07" }),
            "warranty_until",
            "before_date",
        ),
        // A float, an unknown category, an unknown field (a derived value, too): the whole body.
        (json!({ "amount": 1.5 }), "body", "invalid"),
        (json!({ "category": "fuel" }), "body", "invalid"),
        (json!({ "amount_vehicle": "80" }), "body", "invalid"),
    ] {
        let reply = s.post("costs", &with(cost(8), &changes)).await;
        assert_eq!(field_codes(&reply), one(field, code), "{changes}");
    }
    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM costs")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(stored, 0);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_create_can_be_repeated(pool: PgPool) {
    let s = setup(pool).await;
    let id = Uuid::now_v7();
    let body = with(cost(8), &json!({ "id": id, "amount": "100.50" }));
    // At the same time: one cost, whoever is first.
    let calls = (0..5)
        .map(|_| {
            call(Method::POST, &s.path("costs"))
                .token(&s.token)
                .json(&body)
        })
        .collect();
    let replies = burst(&s.app, calls).await;
    assert_eq!(count(&replies, StatusCode::CREATED), 1);
    assert_eq!(count(&replies, StatusCode::OK), 4);

    // The same in other words, after an edit: the cost as it is now.
    let id = json!(id);
    let edit = with(edit_of(&replies[0].json), &json!({ "title": "Oil" }));
    s.put(&id, &edit).await.assert(StatusCode::OK);
    let again = with(
        body.clone(),
        &json!({ "amount": "100.5", "currency": "CHF" }),
    );
    let reply = s.post("costs", &again).await;
    reply.assert(StatusCode::OK);
    assert_eq!(
        (&reply.json["title"], &reply.json["version"]),
        (&json!("Oil"), &json!(2))
    );

    let other = s
        .post("costs", &with(body.clone(), &json!({ "amount": "1" })))
        .await;
    other.assert(StatusCode::CONFLICT);
    assert_eq!(other.code(), "cost_exists");
    s.delete(&id).await.assert(StatusCode::NO_CONTENT);
    let deleted = s.post("costs", &body).await;
    deleted.assert(StatusCode::CONFLICT);
    assert_eq!(deleted.code(), "cost_deleted");
    assert_eq!(s.audit().await.len(), 3, "created, updated, deleted");
}

/// An ID chosen by the client is worth nothing on another vehicle, neither one's own nor another
/// person's, and tells nothing about the cost behind it.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn cost_ids_of_another_vehicle_are_not_found(pool: PgPool) {
    let s = setup(pool).await;
    let stranger = create_user(&s.pool, "stranger", PASSWORD, NewUser::default()).await;
    let theirs = Setup {
        pool: s.pool.clone(),
        app: s.app.clone(),
        token: login(&s.app, "stranger", PASSWORD).await,
        owner: stranger,
        vehicle: seed_vehicle(&s.pool, stranger).await,
    };
    let second = Setup {
        pool: s.pool.clone(),
        app: s.app.clone(),
        token: s.token.clone(),
        owner: s.owner,
        vehicle: seed_vehicle(&s.pool, s.owner).await,
    };
    let live = s.created("costs", &cost(8)).await;
    let gone = s.created("costs", &cost(9)).await;
    s.delete(&gone["id"]).await.assert(StatusCode::NO_CONTENT);
    let rows = || {
        sqlx::query_scalar::<_, String>("SELECT to_jsonb(c)::text FROM costs c ORDER BY id")
            .fetch_all(&s.pool)
    };
    let before = rows().await.unwrap();
    for other in [&theirs, &second] {
        for known in [&live, &gone] {
            let id = known["id"].as_str().unwrap();
            let edit = edit_of(known);
            for (method, path, body) in [
                (Method::GET, format!("costs/{id}"), None),
                (Method::PUT, format!("costs/{id}"), Some(&edit)),
                (Method::DELETE, format!("costs/{id}"), None),
                (Method::POST, format!("costs/{id}/restore"), None),
            ] {
                let reply = other.send(method.clone(), &path, body).await;
                assert_eq!(reply.status, StatusCode::NOT_FOUND, "{method} {path}");
            }
            let taken = other
                .post("costs", &with(cost(8), &json!({ "id": id })))
                .await;
            taken.assert(StatusCode::CONFLICT);
            assert_eq!(taken.code(), "id_taken");
            let cursor = format!("history?before=cost.{id}");
            let reply = other.send(Method::GET, &cursor, None).await;
            assert_eq!(field_codes(&reply), one("before", "invalid"));
        }
        for action in ["delete", "restore"] {
            let body = json!({ "action": action, "costs": named(&[&live, &gone]) });
            let reply = other.post("costs/batch", &body).await;
            reply.assert(StatusCode::OK);
            for result in reply.json["results"].as_array().unwrap() {
                assert_eq!(result["code"], "gone");
                assert_eq!(result["current"], Value::Null);
            }
        }
    }
    assert_eq!(rows().await.unwrap(), before);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_edit_needs_the_current_version(pool: PgPool) {
    let s = setup(pool).await;
    let first = s.created("costs", &cost(8)).await;
    let id = &first["id"];
    let edit = with(
        edit_of(&first),
        &json!({ "amount": "120", "category": "repair", "note": "secret words" }),
    );
    let second = s.put(id, &edit).await;
    second.assert(StatusCode::OK);
    assert_eq!(second.json["version"], 2);
    assert_eq!(second.json["amount_vehicle"], "120.00");

    // Someone else had read version 1.
    let late = s
        .put(id, &with(edit_of(&first), &json!({ "amount": "1" })))
        .await;
    late.assert(StatusCode::CONFLICT);
    assert_eq!(late.code(), "version_conflict");
    assert_eq!(late.json["current"], second.json);

    // The log names fields, never what was in them.
    let detail = json!({ "vehicle_id": s.vehicle, "fields": ["category", "amount", "note"] });
    let log = s.audit().await;
    let cost_id: Option<Uuid> = Some(id.as_str().unwrap().parse().unwrap());
    assert_eq!(log[1], ("cost_updated".into(), cost_id, detail));
    assert_eq!(log.len(), 2);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_edit_keeps_the_exchange_rate(pool: PgPool) {
    let s = setup(pool).await;
    let body = with(cost(8), &json!({ "currency": "EUR", "fx_rate": "0.95" }));
    let first = s.created("costs", &body).await;
    let id = &first["id"];
    // As if the server had found the rate.
    sqlx::query("UPDATE costs SET fx_source = 'ecb', fx_rate_date = '2026-03-06'")
        .execute(&s.pool)
        .await
        .unwrap();
    let edit = with(
        edit_of(&first),
        &json!({ "amount": "200", "occurred_at": "2026-03-08T08:00:00+01:00" }),
    );
    let kept = s.put(id, &edit).await.json;
    assert_eq!(kept["amount_vehicle"], "190.00");
    assert_eq!(
        (&kept["fx_source"], &kept["fx_rate_date"]),
        (&json!("ecb"), &json!("2026-03-06"))
    );
    // Another currency, or giving the rate up, needs a new one.
    for changes in [
        json!({ "currency": "USD" }),
        json!({ "refresh_fx_rate": true }),
    ] {
        let refused = s.put(id, &with(edit_of(&kept), &changes)).await;
        assert_eq!(field_codes(&refused), one("fx_rate", "fx_rate_required"));
    }
    // Without the amount its rate goes too, and does not come back by itself.
    let bare = s
        .put(id, &with(edit_of(&kept), &json!({ "amount": null })))
        .await;
    bare.assert(StatusCode::OK);
    let again = json!({ "amount": "200", "currency": "EUR" });
    let refused = s.put(id, &with(edit_of(&bare.json), &again)).await;
    assert_eq!(field_codes(&refused), one("fx_rate", "fx_rate_required"));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn costs_are_deleted_and_restored_alone_and_together(pool: PgPool) {
    let s = setup(pool).await;
    let mut costs = Vec::new();
    for day in 1..=4 {
        costs.push(s.created("costs", &cost(day)).await);
    }
    // One alone.
    let id = costs[0]["id"].clone();
    let path = format!("costs/{}", id.as_str().unwrap());
    s.delete(&id).await.assert(StatusCode::NO_CONTENT);
    s.delete(&id).await.assert(StatusCode::NOT_FOUND);
    s.send(Method::GET, &path, None)
        .await
        .assert(StatusCode::NOT_FOUND);
    s.put(&id, &edit_of(&costs[0]))
        .await
        .assert(StatusCode::NOT_FOUND);
    for _ in 0..2 {
        let back = s.send(Method::POST, &format!("{path}/restore"), None).await;
        back.assert(StatusCode::OK);
        assert_eq!(back.json["version"], 3, "a repeat changes nothing");
    }

    // Several: one is not as the client saw it, one is gone already.
    let edited = with(edit_of(&costs[1]), &json!({ "title": "newer" }));
    let edited = s.put(&costs[1]["id"], &edited).await.json;
    s.delete(&costs[2]["id"])
        .await
        .assert(StatusCode::NO_CONTENT);
    let body = json!({ "action": "delete", "costs": named(&[&costs[1], &costs[2], &costs[3]]) });
    let result = |at: usize, outcome: &str, version: Value, code: Value, current: &Value| {
        json!({ "id": costs[at]["id"], "outcome": outcome, "version": version, "code": code,
                "current": current })
    };
    let reply = s.post("costs/batch", &body).await;
    reply.assert(StatusCode::OK);
    let gone = |at| result(at, "skipped", Value::Null, json!("gone"), &Value::Null);
    let changed = result(1, "skipped", Value::Null, json!("changed"), &edited);
    let done = |at, version| result(at, "done", json!(version), Value::Null, &Value::Null);
    assert_eq!(reply.json["results"], json!([changed, gone(2), done(3, 2)]));
    // Again after a lost answer: harmless.
    let reply = s.post("costs/batch", &body).await;
    assert_eq!(reply.json["results"], json!([changed, gone(2), gone(3)]));

    // Undo with the versions of the answer. Deleted by an older decision: stays deleted.
    let undo = json!({ "action": "restore", "costs": [
        { "id": costs[2]["id"], "version": 1 }, { "id": costs[3]["id"], "version": 2 }
    ] });
    let reply = s.post("costs/batch", &undo).await;
    assert_eq!(reply.json["results"], json!([gone(2), done(3, 3)]));
    let reply = s.post("costs/batch", &undo).await;
    assert_eq!(reply.json["results"], json!([gone(2), done(3, 3)]));

    let one_cost = named(&[&costs[0]])[0].clone();
    for (costs, code) in [
        (json!([]), "required"),
        (json!([one_cost, one_cost]), "duplicate"),
        (
            (0..201)
                .map(|_| json!({ "id": Uuid::now_v7(), "version": 1 }))
                .collect(),
            "too_many",
        ),
    ] {
        let body = json!({ "action": "delete", "costs": costs });
        let reply = s.post("costs/batch", &body).await;
        assert_eq!(field_codes(&reply), one("costs", code));
    }
    let actions: Vec<String> = s.audit().await.into_iter().map(|entry| entry.0).collect();
    let moves: Vec<&str> = actions[4..].iter().map(String::as_str).collect();
    assert_eq!(
        moves,
        [
            "cost_deleted",
            "cost_restored",
            "cost_updated",
            "cost_deleted",
            "cost_deleted",
            "cost_restored"
        ]
    );
}

/// The odometer is compared with the fuel stops of other days when it is typed; fuel stops never look
/// at costs.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_odometer_fits_between_the_fuel_stops_of_other_days(pool: PgPool) {
    let s = setup(pool).await;
    let first = s.created("fuel-stops", &stop(5, json!("10000"))).await;
    let last = s.created("fuel-stops", &stop(20, json!("11000"))).await;
    let at = |day: u8, km: &str| with(cost(day), &json!({ "odometer_km": km }));
    for (day, km) in [(10, "9999"), (10, "11000.1"), (25, "10999")] {
        let reply = s.post("costs", &at(day, km)).await;
        reply.assert(StatusCode::CONFLICT);
        assert_eq!(reply.code(), "odometer_out_of_order", "{day}: {km}");
        assert_eq!(
            reply.json["neighbours"]["previous"]["id"],
            if day == 25 { &last } else { &first }["id"]
        );
    }
    // On the day of a stop nobody knows which came first; other costs are no measure.
    s.created("costs", &at(20, "10990")).await;
    s.created("costs", &at(10, "10900")).await;
    let fitting = s.created("costs", &at(10, "10100")).await;
    assert_eq!(fitting["odometer_fits"], true);

    // A fuel stop saved later is right whatever a cost says.
    s.created("fuel-stops", &stop(9, json!("10500"))).await;
    let path = format!("costs/{}", fitting["id"].as_str().unwrap());
    let now = s.get(&path).await;
    assert_eq!(
        (&now["odometer_km"], &now["odometer_fits"]),
        (&json!("10100"), &json!(false))
    );
    // The cost can still be changed, deleted and brought back; only a new reading has to fit.
    let titled = with(edit_of(&now), &json!({ "title": "Oil" }));
    let titled = s.put(&now["id"], &titled).await;
    titled.assert(StatusCode::OK);
    s.delete(&now["id"]).await.assert(StatusCode::NO_CONTENT);
    let back = s.send(Method::POST, &format!("{path}/restore"), None).await;
    back.assert(StatusCode::OK);
    assert_eq!(back.json["odometer_fits"], false);
    let typed = with(edit_of(&back.json), &json!({ "odometer_km": "10200" }));
    let refused = s.put(&now["id"], &typed).await;
    refused.assert(StatusCode::CONFLICT);
    let moved = with(
        edit_of(&back.json),
        &json!({ "occurred_at": "2026-03-08T18:00:00+01:00" }),
    );
    let moved = s.put(&now["id"], &moved).await;
    moved.assert(StatusCode::OK);
    assert_eq!(moved.json["odometer_fits"], true);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_currency_is_locked_while_the_vehicle_has_costs(pool: PgPool) {
    let s = setup(pool).await;
    let change = |version: i64, currency: &str| {
        let body = json!({ "version": version, "name": "Vehicle", "vehicle_type": "car",
                           "fuel_type": "petrol", "currency": currency });
        call(Method::PUT, &format!("/api/v1/vehicles/{}", s.vehicle))
            .token(&s.token)
            .json(&body)
    };
    change(1, "EUR").send(&s.app).await.assert(StatusCode::OK);
    let made = s.created("costs", &cost(8)).await;
    assert_eq!(made["currency"], "EUR");
    // Deleted ones too: they can come back.
    s.delete(&made["id"]).await.assert(StatusCode::NO_CONTENT);
    let refused = change(2, "CHF").send(&s.app).await;
    refused.assert(StatusCode::CONFLICT);
    assert_eq!(refused.code(), "currency_locked");
    change(2, "EUR").send(&s.app).await.assert(StatusCode::OK);
    sqlx::query("DELETE FROM costs")
        .execute(&s.pool)
        .await
        .unwrap();
    change(2, "CHF").send(&s.app).await.assert(StatusCode::OK);
}

/// `n` costs of 1.00, a day each from 2020 on, a third of them deleted.
async fn seed_costs(s: &Setup, n: i32) {
    sqlx::query(
        "INSERT INTO costs (vehicle_id, occurred_at, local_date, utc_offset_minutes, category, amount,
             currency, fx_rate, fx_source, amount_vehicle, odometer_km, title, note, deleted_at)
         SELECT $1, t.at, t.at::date, 0, 'wash', 1, 'CHF', 1, 'same', 1, n, 'Wash ' || n,
                repeat('Notiz für später ', 10), CASE WHEN n % 3 = 0 THEN now() END
         FROM generate_series(1, $2) n,
              LATERAL (SELECT TIMESTAMPTZ '2020-01-01T12:00Z' + n * interval '2 hours') t(at)",
    )
    .bind(s.vehicle)
    .bind(n)
    .execute(&s.pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_vehicle_has_a_limit_of_costs(pool: PgPool) {
    let s = setup(pool).await;
    seed_costs(&s, 19_999).await;
    let last = with(cost(8), &json!({ "id": Uuid::now_v7() }));
    s.post("costs", &last).await.assert(StatusCode::CREATED);
    let refused = s.post("costs", &cost(9)).await;
    refused.assert(StatusCode::CONFLICT);
    assert_eq!(refused.code(), "too_many_costs");
    // A repeat still gets its answer.
    s.post("costs", &last).await.assert(StatusCode::OK);
}

/// The admin's switch stops new costs and takes nothing away; the personal one changes only what the
/// app offers.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_switches_hide_and_delete_nothing(pool: PgPool) {
    let s = setup(pool).await;
    let admin = NewUser {
        admin: true,
        ..NewUser::default()
    };
    create_user(&s.pool, "admin", PASSWORD, admin).await;
    let admin = login(&s.app, "admin", PASSWORD).await;
    let switch = |on: Option<bool>| {
        let mut body = json!({ "instance_name": "Gefuel", "default_language": "de",
                               "default_currency": "CHF" });
        if let Some(on) = on {
            body["costs_enabled"] = json!(on);
        }
        call(Method::PUT, "/api/v1/admin/instance")
            .token(&admin)
            .json(&body)
    };
    let me = || get_as("/api/v1/me", &s.token).send(&s.app);
    let flags = |me: &Value| (me["costs_enabled"].clone(), me["costs_hidden"].clone());
    assert_eq!(flags(&me().await.json), (json!(true), json!(false)));

    let hide = |hidden: bool| {
        call(Method::PATCH, "/api/v1/me")
            .token(&s.token)
            .json(&json!({ "costs_hidden": hidden }))
    };
    let hidden = hide(true).send(&s.app).await;
    assert_eq!(flags(&hidden.json), (json!(true), json!(true)));
    let body = with(cost(8), &json!({ "id": Uuid::now_v7() }));
    let made = s.created("costs", &body).await;
    let shown = hide(false).send(&s.app).await;
    assert_eq!(flags(&shown.json), (json!(true), json!(false)));

    let history = s.get("history").await;
    let years = s.get("costs/years").await;
    let off = switch(Some(false)).send(&s.app).await;
    off.assert(StatusCode::OK);
    assert_eq!(off.json["costs_enabled"], false);
    // Left out (an app that does not know it): stays.
    assert_eq!(switch(None).send(&s.app).await.json["costs_enabled"], false);
    assert_eq!(flags(&me().await.json), (json!(false), json!(false)));
    let refused = s.post("costs", &cost(9)).await;
    refused.assert(StatusCode::FORBIDDEN);
    assert_eq!(refused.code(), "costs_off");
    assert_eq!(s.get("history").await, history);
    assert_eq!(s.get("costs/years").await, years);
    // The answer to the first request may have been lost.
    s.post("costs", &body).await.assert(StatusCode::OK);
    let edit = with(edit_of(&made), &json!({ "title": "Oil" }));
    s.put(&made["id"], &edit).await.assert(StatusCode::OK);
    s.delete(&made["id"]).await.assert(StatusCode::NO_CONTENT);
    let path = format!("costs/{}/restore", made["id"].as_str().unwrap());
    s.send(Method::POST, &path, None)
        .await
        .assert(StatusCode::OK);

    let logged: Vec<Value> = sqlx::query_scalar(
        "SELECT detail->'costs_enabled' FROM audit_log
         WHERE action = 'instance_settings_changed' ORDER BY id",
    )
    .fetch_all(&s.pool)
    .await
    .map(|found: Vec<Option<Value>>| found.into_iter().map(Option::unwrap_or_default).collect())
    .unwrap();
    assert_eq!(logged, [json!(false), Value::Null]);
}

/// The ID of an entry with its kind, checked against the field that holds it.
fn entry_id(entry: &Value) -> String {
    let kind = entry["kind"].as_str().unwrap();
    assert_eq!(entry.as_object().unwrap().len(), 2, "{entry}");
    format!("{kind}.{}", entry[kind]["id"].as_str().unwrap())
}

/// Entry IDs of a whole list, page by page.
async fn walk(s: &Setup, query: &str, limit: usize) -> Vec<String> {
    let mut found = Vec::new();
    let mut path = format!("history?limit={limit}{query}");
    loop {
        let page = s.get(&path).await;
        let entries = page["entries"].as_array().unwrap();
        found.extend(entries.iter().map(entry_id));
        let Some(cursor) = page["next_cursor"].as_str() else {
            return found;
        };
        assert_eq!(entries.len(), limit);
        assert_eq!(cursor, found.last().unwrap());
        path = format!("history?limit={limit}{query}&before={cursor}");
    }
}

/// Stops and costs on the same days, some at the very same instant and one pair with the same ID: every
/// page size gives every entry once, in one order, which is that of the stops alone.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_history_merges_stops_and_costs_across_pages(pool: PgPool) {
    let s = setup(pool).await;
    let shared = Uuid::now_v7();
    // (time, stop or cost), newest first as expected.
    let plan = [
        ("2026-03-09T00:30:00+01:00", "cost"),
        // The same instant, written with another offset: still the day before there.
        ("2026-03-08T23:30:00Z", "fuel_stop"),
        ("2026-03-08T18:00:00+01:00", "cost"),
        ("2026-03-08T12:00:00+01:00", "cost"),
        ("2026-03-08T12:00:00+01:00", "fuel_stop"),
        ("2026-03-08T07:00:00+01:00", "fuel_stop"),
        ("2026-02-28T12:00:00+01:00", "fuel_stop"),
        ("2025-12-31T12:00:00+01:00", "cost"),
    ];
    let mut expected = Vec::new();
    for (at, kind) in plan {
        let (path, body) = if kind == "cost" {
            ("costs", cost(1))
        } else {
            ("fuel-stops", stop(1, json!(null)))
        };
        let mut body = with(body, &json!({ "occurred_at": at }));
        if at == "2026-03-08T12:00:00+01:00" {
            body["id"] = json!(shared);
        }
        let made = s.created(path, &body).await;
        expected.push(format!("{kind}.{}", made["id"].as_str().unwrap()));
    }
    // Two more at one instant: by ID, whatever order they came in.
    let mut twins = [Uuid::now_v7(), Uuid::now_v7()];
    twins.sort();
    for id in twins {
        let at = json!({ "id": id, "occurred_at": "2025-06-01T12:00:00+02:00" });
        s.created("costs", &with(cost(1), &at)).await;
    }
    expected.extend(twins.iter().rev().map(|id| format!("cost.{id}")));

    let only = |kind: &str| -> Vec<String> {
        let of_kind = expected.iter().filter(|id| id.starts_with(kind));
        of_kind.cloned().collect()
    };
    for limit in [1, 2, 3, 4, 9, 10, 200] {
        assert_eq!(walk(&s, "", limit).await, expected, "{limit}");
        assert_eq!(
            walk(&s, "&kind=fuel", limit).await,
            only("fuel_stop"),
            "{limit}"
        );
        assert_eq!(
            walk(&s, "&kind=costs", limit).await,
            only("cost"),
            "{limit}"
        );
    }
    // The stops are what the list of stops gives, in its order.
    let alone = s.get("fuel-stops").await;
    let history = s.get("history?kind=fuel").await;
    let stops: Value = history["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["fuel_stop"].clone())
        .collect();
    assert_eq!(stops, alone["stops"]);
    assert_eq!(history["years"], alone["years"]);
    assert_eq!(history["has_costs"], true);

    // The entry a page ended with is deleted meanwhile: the next page goes on behind it.
    let page = s.get("history?limit=3").await;
    let last = page["entries"][2]["cost"]["id"].clone();
    s.delete(&last).await.assert(StatusCode::NO_CONTENT);
    let cursor = page["next_cursor"].as_str().unwrap();
    let rest = s.get(&format!("history?before={cursor}")).await;
    let rest: Vec<String> = rest["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(entry_id)
        .collect();
    assert_eq!(rest, expected[3..]);
}

/// What the app offers the CSV of the costs by: also in the list, and also with costs switched off.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_vehicle_tells_whether_it_has_costs(pool: PgPool) {
    async fn told(s: &Setup) -> (Value, Value) {
        let one = get_as(&format!("/api/v1/vehicles/{}", s.vehicle), &s.token)
            .send(&s.app)
            .await;
        let list = get_as("/api/v1/vehicles", &s.token).send(&s.app).await;
        one.assert(StatusCode::OK);
        list.assert(StatusCode::OK);
        let listed = list.json.as_array().unwrap()[0]["has_costs"].clone();
        (one.json["has_costs"].clone(), listed)
    }
    let s = setup(pool).await;
    assert_eq!(told(&s).await, (json!(false), json!(false)));
    let made = s.created("costs", &cost(8)).await;
    assert_eq!(told(&s).await, (json!(true), json!(true)));
    sqlx::query("UPDATE instance_settings SET costs_enabled = false")
        .execute(&s.pool)
        .await
        .unwrap();
    assert_eq!(told(&s).await, (json!(true), json!(true)));
    s.delete(&made["id"]).await.assert(StatusCode::NO_CONTENT);
    assert_eq!(told(&s).await, (json!(false), json!(false)));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_history_is_filtered_and_the_sums_follow(pool: PgPool) {
    let s = setup(pool).await;
    let empty = s.get("history").await;
    assert_eq!(
        (&empty["entries"], &empty["has_costs"]),
        (&json!([]), &json!(false))
    );
    let tagged = json!({ "tags": ["Ferien"], "station_name": "Müller Tankstelle" });
    s.created("fuel-stops", &with(stop(8, json!(null)), &tagged))
        .await;
    s.created("fuel-stops", &stop(9, json!(null))).await;
    for (at, changes) in [
        (
            "2026-03-08",
            json!({ "title": "Service", "vendor": "Garage Müller" }),
        ),
        (
            "2026-02-01",
            json!({ "note": "bei  Muller  nachgefragt", "amount": null }),
        ),
        (
            "2025-07-01",
            json!({ "category": "toll", "tags": ["ferien"], "amount": "40" }),
        ),
        (
            "2024-07-01",
            json!({ "title": "100 % Wash", "amount": "9.90" }),
        ),
    ] {
        let at = json!({ "occurred_at": format!("{at}T18:00:00+01:00") });
        s.created("costs", &with(with(cost(1), &at), &changes))
            .await;
    }
    let deleted = s.created("costs", &cost(3)).await;
    s.delete(&deleted["id"])
        .await
        .assert(StatusCode::NO_CONTENT);

    // stops, costs, litres, fuel, costs' total, total, years.
    for (query, sums, years) in [
        (
            "",
            (2, 4, "80", "160.00", "149.90", "309.90"),
            json!([2026, 2025, 2024]),
        ),
        (
            "?kind=fuel",
            (2, 0, "80", "160.00", "0.00", "160.00"),
            json!([2026]),
        ),
        (
            "?kind=costs",
            (0, 4, "0", "0.00", "149.90", "149.90"),
            json!([2026, 2025, 2024]),
        ),
        (
            "?year=2026",
            (2, 2, "80", "160.00", "100.00", "260.00"),
            json!([2026, 2025, 2024]),
        ),
        (
            "?q=muller",
            (1, 2, "40", "80.00", "100.00", "180.00"),
            json!([2026, 2025, 2024]),
        ),
        (
            "?q=FERIEN&kind=all",
            (1, 1, "40", "80.00", "40.00", "120.00"),
            json!([2026, 2025, 2024]),
        ),
        (
            "?q=ferien&year=2025",
            (0, 1, "0", "0.00", "40.00", "40.00"),
            json!([2026, 2025, 2024]),
        ),
        // Not a pattern.
        (
            "?q=%25",
            (0, 1, "0", "0.00", "9.90", "9.90"),
            json!([2026, 2025, 2024]),
        ),
    ] {
        let page = s.get(&format!("history{query}")).await;
        let (stops, costs, litres, fuel, other, total) = sums;
        let matching = json!({
            "stop_count": stops, "cost_count": costs, "volume_l": litres, "fuel_total": fuel,
            "other_total": other, "total": total, "currency": "CHF"
        });
        assert_eq!(page["matching"], matching, "{query}");
        assert_eq!(
            page["entries"].as_array().unwrap().len(),
            stops + costs,
            "{query}"
        );
        assert_eq!(page["years"], years, "{query}");
        assert_eq!(page["has_costs"], true, "{query}");
    }

    let month = |month: &str, stops: u8, costs: u8, fuel: &str, other: &str, total: &str| {
        json!({ "month": month, "stop_count": stops, "cost_count": costs, "fuel_total": fuel,
                "other_total": other, "total": total })
    };
    let summer = month("2025-07", 0, 1, "0.00", "40.00", "40.00");
    assert_eq!(
        s.get("history/months").await,
        json!([
            month("2026-03", 2, 1, "160.00", "100.00", "260.00"),
            month("2026-02", 0, 1, "0.00", "0.00", "0.00"),
            summer,
            month("2024-07", 0, 1, "0.00", "9.90", "9.90"),
        ])
    );
    let fuel = json!([month("2026-03", 2, 0, "160.00", "0.00", "160.00")]);
    assert_eq!(s.get("history/months?kind=fuel").await, fuel);
    let found = s.get("history/months?kind=costs&q=ferien&year=2025").await;
    assert_eq!(found, json!([summer]));

    for (query, field, code) in [
        ("history?kind=stops", "kind", "invalid"),
        ("history?limit=201", "limit", "out_of_range"),
        ("history?year=x", "year", "invalid"),
        ("history?station=x", "station", "invalid"),
        ("history?before=nope", "before", "invalid"),
        ("history?page=2", "before", "invalid"),
        ("history/months?kind=", "kind", "invalid"),
    ] {
        let reply = s.send(Method::GET, query, None).await;
        assert_eq!(field_codes(&reply), one(field, code), "{query}");
    }
    let stop = Uuid::now_v7();
    for cursor in [
        format!("fuel_stop.{stop}"),
        format!("cost.{stop}"),
        stop.to_string(),
    ] {
        let path = format!("history?before={cursor}");
        let reply = s.send(Method::GET, &path, None).await;
        assert_eq!(field_codes(&reply), one("before", "invalid"), "{cursor}");
    }
}

/// Everything the released app reads stays byte by byte what it was when costs join.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn costs_change_no_number_about_fuel(pool: PgPool) {
    let s = setup(pool).await;
    for (day, odometer) in [(1, "10000"), (10, "10600"), (20, "11100")] {
        s.created("fuel-stops", &stop(day, json!(odometer))).await;
    }
    let paths = [
        "fuel-stops",
        "fuel-stops/months",
        "summary?today=2026-03-25",
        "years",
        "stations",
        "export.csv",
    ];
    let bodies = || async {
        let mut found = Vec::new();
        for path in paths {
            let reply = s.send(Method::GET, path, None).await;
            reply.assert(StatusCode::OK);
            found.push(reply.body);
        }
        found
    };
    let before = bodies().await;
    // Without costs the year is what was paid for fuel.
    let year = s.get("costs/years").await["years"][0].clone();
    let fuel = s.get("years").await["years"][0].clone();
    assert_eq!(year["fuel"], fuel);
    assert_eq!(
        (&year["total"], &year["fuel_total"]),
        (&fuel["paid_total"], &fuel["paid_total"])
    );
    assert_eq!(
        (&year["groups"], &year["other_total"]),
        (&json!([]), &json!("0.00"))
    );

    let odometer = json!({ "odometer_km": "10900" });
    s.created("costs", &with(cost(15), &odometer)).await;
    s.created(
        "costs",
        &with(cost(1), &json!({ "occurred_at": "2024-01-01T12:00:00Z" })),
    )
    .await;
    assert_eq!(bodies().await, before);
    assert_eq!(s.get("costs/years").await["years"][0]["fuel"], fuel);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn years_with_costs(pool: PgPool) {
    let s = setup(pool).await;
    assert_eq!(
        s.get("costs/years").await,
        json!({ "currency": "CHF", "years": [] })
    );
    for (day, odometer) in [(1, "10000"), (10, "11000")] {
        s.created("fuel-stops", &stop(day, json!(odometer))).await;
    }
    for changes in [
        json!({ "category": "service", "amount": "300" }),
        json!({ "category": "part", "amount": "50.50" }),
        json!({ "category": "service", "amount": null }),
        json!({ "category": "insurance", "amount": "100", "currency": "EUR", "fx_rate": "0.9",
                "period_from": "2026-04-01", "period_until": "2027-03-31" }),
        json!({ "category": "parking", "amount": "4", "occurred_at": "2025-12-31T23:30:00-05:00" }),
        json!({ "category": "other", "amount": "10", "occurred_at": "2024-01-01T00:30:00+01:00" }),
    ] {
        s.created("costs", &with(cost(5), &changes)).await;
    }
    let years = s.get("costs/years").await;
    let list = years["years"].as_array().unwrap();
    let numbers: Vec<Value> = list
        .iter()
        .map(|y| {
            json!([
                y["year"],
                y["total"],
                y["fuel_total"],
                y["other_total"],
                y["cost_count"],
                y["cost_per_km"]
            ])
        })
        .collect();
    // 160 for fuel and 440.50 for the rest over 1000 km; the insurance counts when it was paid.
    assert_eq!(
        numbers,
        [
            json!([2026, "600.50", "160.00", "440.50", 4, "0.60"]),
            json!([2025, "4.00", "0.00", "4.00", 1, null]),
            json!([2024, "10.00", "0.00", "10.00", 1, null]),
        ]
    );
    let one = |category: &str, count: u8, total: &str| json!({ "category": category, "cost_count": count, "total": total });
    assert_eq!(
        list[0]["groups"],
        json!([
            { "group": "upkeep", "cost_count": 3, "total": "350.50",
              "categories": [one("service", 2, "300.00"), one("part", 1, "50.50")] },
            { "group": "fixed", "cost_count": 1, "total": "90.00",
              "categories": [one("insurance", 1, "90.00")] },
        ])
    );
    assert_eq!(list[1]["groups"][0]["group"], "on_the_road");
    assert_eq!(list[1]["fuel"], Value::Null);
    let months = list[0]["months"].as_array().unwrap();
    assert_eq!(months.len(), 12);
    // March has all of the year: a month says the same things by the same rule.
    for key in [
        "total",
        "fuel_total",
        "other_total",
        "stop_count",
        "volume_l",
        "cost_count",
        "groups",
    ] {
        assert_eq!(months[2][key], list[0][key], "{key}");
    }
    assert_eq!(
        (&months[2]["month"], &months[2]["volume_l"]),
        (&json!("2026-03"), &json!("80"))
    );
    assert_eq!(months[3]["total"], "0.00");
    // The dates as entered, whatever the instant is in UTC.
    assert_eq!(list[1]["months"][11]["other_total"], "4.00");
    assert_eq!(list[2]["months"][0]["other_total"], "10.00");
}

/// Not part of a run: prints how long the history of a vehicle with everything it may have takes.
/// `./dev cargo test --release -p gefuel --test costs -- --ignored --nocapture`
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
#[ignore = "a measurement"]
async fn how_long_the_largest_history_takes(pool: PgPool) {
    let s = setup(pool).await;
    seed_costs(&s, 20_000).await;
    sqlx::query(
        "INSERT INTO fuel_stops (vehicle_id, occurred_at, local_date, utc_offset_minutes, odometer_km,
             volume_l, price_entry, pump_total, pump_price_per_l, paid_total, currency, fx_rate,
             fx_source, paid_total_vehicle)
         SELECT $1, t.at, t.at::date, 0, n * 500, 40, 'total', 80, 2, 80, 'CHF', 1, 'same', 80
         FROM generate_series(1, 2000) n,
              LATERAL (SELECT TIMESTAMPTZ '2020-01-01T00:00Z' + n * interval '20 hours') t(at)",
    )
    .bind(s.vehicle)
    .execute(&s.pool)
    .await
    .unwrap();
    for path in [
        "history?limit=50",
        "history?limit=200",
        "history?limit=200&q=spater",
        "history/months",
        "costs/years",
        "fuel-stops?limit=50",
    ] {
        let started = std::time::Instant::now();
        s.get(path).await;
        println!("{path}: {:?}", started.elapsed());
    }
}
