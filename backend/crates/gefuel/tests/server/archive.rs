//! Archiving a vehicle and taking it back (architecture section 4, "Archive"). Which route works with an
//! archived vehicle is in the access matrix (`vehicles.rs`); here is what archiving does, what the plans do
//! meanwhile and afterwards (with a clock that the test sets), and what happens at the same moment. All data is
//! made up.

use crate::common;

use std::{collections::BTreeSet, sync::Arc};

use axum::http::{Method, StatusCode};
use gefuel::{
    config::FxProvider,
    rates::Rates,
    reminders::{self, Reminded},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

use common::{
    Reply, audit_actions, call,
    plans::{MEMBER, OWNER, READER, Setup, setup},
};

use super::sharing::until_blocked;

fn today() -> String {
    OffsetDateTime::now_utc().date().to_string()
}

fn days_ago(days: i64) -> String {
    (OffsetDateTime::now_utc().date() - Duration::days(days)).to_string()
}

fn sold(version: i32) -> Value {
    json!({
        "version": version, "reason": "sold", "date": today(), "odometer_km": "123456.7",
        "sale_price": "4500.5"
    })
}

/// An ID that a phone made this many seconds ago.
fn id_made(seconds_ago: u64) -> Uuid {
    let now = u64::try_from(OffsetDateTime::now_utc().unix_timestamp()).unwrap();
    Uuid::new_v7(uuid::Timestamp::from_unix(
        uuid::NoContext,
        now - seconds_ago,
        0,
    ))
}

/// A stop of this day at this reading, typed an hour ago.
fn stop(day: &str, km: &str) -> Value {
    json!({
        "id": id_made(3600), "occurred_at": format!("{day}T00:30:00+02:00"), "odometer_km": km,
        "volume_l": "40", "price_entry": "total", "pump_total": "80"
    })
}

impl Setup {
    async fn post(&self, who: usize, path: &str, body: &Value) -> Reply {
        self.send(who, Method::POST, path, Some(body)).await
    }

    /// Archives the vehicle, sold today.
    async fn archived(&self) -> Value {
        let version = self.vehicle(OWNER).await["version"].as_i64().unwrap();
        let body = sold(i32::try_from(version).unwrap());
        let reply = self.post(OWNER, "archive", &body).await;
        reply.assert(StatusCode::OK);
        reply.json
    }

    async fn reactivated(&self) -> Value {
        let version = &self.vehicle(OWNER).await["version"];
        let body = json!({ "version": version });
        let reply = self.post(OWNER, "reactivate", &body).await;
        reply.assert(StatusCode::OK);
        reply.json
    }

    async fn vehicle(&self, who: usize) -> Value {
        self.get(who, &format!("/vehicles/{}", self.vehicle)).await
    }

    async fn default_vehicle(&self, who: usize) -> Value {
        self.get(who, "/me").await["default_vehicle_id"].clone()
    }

    /// (kind, person) of the entries in the inbox, the newest first.
    async fn news(&self, who: usize) -> Vec<(String, String)> {
        let found = self.get(who, "/inbox").await;
        let text = |value: &Value| value.as_str().unwrap_or("-").to_owned();
        let entries = found["entries"].as_array().unwrap();
        entries
            .iter()
            .map(|one| (text(&one["kind"]), text(&one["person"])))
            .collect()
    }
}

fn is_archived(reply: &Reply) {
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "vehicle_archived");
}

fn rejected(reply: &Reply) -> BTreeSet<(String, String)> {
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let errors = reply.json["errors"].as_array().unwrap();
    errors
        .iter()
        .map(|error| (text(&error["field"]), text(&error["code"])))
        .collect()
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_owner_archives_and_reactivates(pool: PgPool) {
    let s = setup(pool).await;
    assert_eq!(s.vehicle(OWNER).await["archived"], Value::Null);
    for who in [MEMBER, READER] {
        let reply = s.post(who, "archive", &sold(1)).await;
        reply.assert(StatusCode::FORBIDDEN);
    }
    let old = s.post(OWNER, "archive", &sold(7)).await;
    old.assert(StatusCode::CONFLICT);
    assert_eq!(old.code(), "version_conflict");
    assert_eq!(old.json["current"]["version"], 1);

    let vehicle = s.archived().await;
    let archived = json!({
        "reason": "sold", "date": today(), "odometer_km": "123456.7", "sale_price": "4500.50"
    });
    assert_eq!(
        (&vehicle["archived"], &vehicle["version"]),
        (&archived, &json!(2))
    );
    // Everyone who sees it still does, in the list, too.
    for who in [OWNER, MEMBER, READER] {
        let list = s.get(who, "/vehicles").await;
        assert_eq!(list[0]["archived"], archived);
        assert_eq!(list[0]["id"], json!(s.vehicle));
    }
    // Sent again after a lost answer, in whatever version; other values are another request.
    for version in [1, 2] {
        let mut again = sold(version);
        again["odometer_km"] = json!("123456.70");
        let again = s.post(OWNER, "archive", &again).await;
        assert_eq!(again.assert(StatusCode::OK).json, vehicle);
    }
    for (field, value) in [
        ("reason", json!("other")),
        ("date", json!(days_ago(1))),
        ("odometer_km", Value::Null),
        ("sale_price", json!("4500")),
    ] {
        let mut other = sold(2);
        other[field] = value;
        is_archived(&s.post(OWNER, "archive", &other).await);
    }
    s.post(MEMBER, "archive", &sold(2))
        .await
        .assert(StatusCode::FORBIDDEN);
    for who in [MEMBER, READER] {
        let news = [("vehicle_archived".to_owned(), "owner".to_owned())];
        assert_eq!(s.news(who).await, news);
    }
    assert_eq!(s.news(OWNER).await, []);

    let body = json!({ "version": 1 });
    let old = s.post(OWNER, "reactivate", &body).await;
    assert_eq!(old.code(), "version_conflict");
    s.post(MEMBER, "reactivate", &body)
        .await
        .assert(StatusCode::FORBIDDEN);
    // The member reads it, the reader does not.
    let entry = s.get(MEMBER, "/inbox").await["entries"][0].clone();
    let seen = json!({ "entries": [{ "id": entry["id"], "version": entry["version"] }] });
    s.post(MEMBER, "/inbox/seen", &seen)
        .await
        .assert(StatusCode::OK);
    let vehicle = s.reactivated().await;
    assert_eq!(
        (&vehicle["archived"], &vehicle["version"]),
        (&Value::Null, &json!(3))
    );
    // Sent again after a lost answer.
    let again = s.post(OWNER, "reactivate", &json!({ "version": 2 })).await;
    assert_eq!(again.assert(StatusCode::OK).json, vehicle);
    let news = [("vehicle_reactivated".to_owned(), "owner".to_owned())];
    assert_eq!(s.news(MEMBER).await, news, "only the last of both");
    assert_eq!(
        s.news(READER).await,
        [],
        "never read, and put right at once"
    );
    let left = "SELECT count(*) FROM vehicles
                WHERE num_nonnulls(archived_on, archived_at, archive_reason, archive_odometer_km, sale_price) > 0";
    assert_eq!(s.number(left).await, 0);

    // The log names fields and never a value.
    let details: Vec<Value> = sqlx::query_scalar(
        "SELECT detail FROM audit_log WHERE action IN ('vehicle_archived', 'vehicle_reactivated')
         ORDER BY id",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap();
    let fields = json!(["reason", "date", "odometer_km", "sale_price"]);
    let expected = json!({ "fields": fields });
    assert_eq!(details, [expected, json!({})]);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn what_is_typed_is_checked(pool: PgPool) {
    let s = setup(pool).await;
    s.create(OWNER, "fuel-stops", &stop(&days_ago(10), "10000"))
        .await;
    // A last bill after the sale is no obstacle.
    let bill = json!({
        "occurred_at": format!("{}T12:00:00Z", days_ago(2)), "category": "insurance", "amount": "80",
        "odometer_km": "10100"
    });
    s.create(OWNER, "costs", &bill).await;
    let with = |changes: Value| {
        let mut body = sold(1);
        for (key, value) in changes.as_object().unwrap() {
            body[key] = value.clone();
        }
        body
    };
    let tomorrow = days_ago(-1);
    for (changes, field, code) in [
        (json!({ "date": tomorrow }), "date", "out_of_range"),
        (json!({ "date": "1885-12-31" }), "date", "out_of_range"),
        (json!({ "date": "8.3.2026" }), "date", "invalid"),
        (json!({ "date": days_ago(11) }), "date", "before_last_stop"),
        (
            json!({ "odometer_km": "9999.9" }),
            "odometer_km",
            "below_last_stop",
        ),
        (
            json!({ "odometer_km": "1.25" }),
            "odometer_km",
            "too_many_decimals",
        ),
        (
            json!({ "odometer_km": "10000000" }),
            "odometer_km",
            "out_of_range",
        ),
        (json!({ "sale_price": "-1" }), "sale_price", "out_of_range"),
        (
            json!({ "sale_price": "1.005" }),
            "sale_price",
            "too_many_decimals",
        ),
        (
            json!({ "sale_price": "1000000000" }),
            "sale_price",
            "too_large",
        ),
        (json!({ "sale_price": "1e3" }), "sale_price", "invalid"),
        (json!({ "reason": "scrapped" }), "sale_price", "not_allowed"),
        (json!({ "reason": "stolen" }), "body", "invalid"),
    ] {
        let reply = s.post(OWNER, "archive", &with(changes.clone())).await;
        let expected = BTreeSet::from([(field.to_owned(), code.to_owned())]);
        assert_eq!(rejected(&reply), expected, "{changes}");
    }
    // All at once.
    let wrong = with(json!({ "date": "x", "odometer_km": "x", "sale_price": "x" }));
    assert_eq!(rejected(&s.post(OWNER, "archive", &wrong).await).len(), 3);
    assert_eq!(s.vehicle(OWNER).await["version"], 1);

    // The day of the newest stop, and only what is needed.
    let least = json!({ "version": 1, "reason": "other", "date": days_ago(10) });
    let reply = s.post(OWNER, "archive", &least).await;
    let archived = json!({
        "reason": "other", "date": days_ago(10), "odometer_km": null, "sale_price": null
    });
    assert_eq!(reply.assert(StatusCode::OK).json["archived"], archived);
}

/// The day counts where the owner is.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn today_is_the_day_of_the_owner(pool: PgPool) {
    let s = setup(pool).await;
    // Both are never on the same day.
    for (zone, other) in [
        ("Pacific/Kiritimati", "Pacific/Pago_Pago"),
        ("Pacific/Pago_Pago", "Pacific/Kiritimati"),
    ] {
        sqlx::query("UPDATE users SET time_zone = CASE username WHEN 'owner' THEN $1 ELSE $2 END")
            .bind(zone)
            .bind(other)
            .execute(&s.pool)
            .await
            .unwrap();
        let day: String =
            sqlx::query_scalar("SELECT local_time_in(now(), 'Pacific/Kiritimati')::date::text")
                .fetch_one(&s.pool)
                .await
                .unwrap();
        let body = json!({ "version": 1, "reason": "other", "date": day });
        let reply = s.post(OWNER, "archive", &body).await;
        if zone == "Pacific/Kiritimati" {
            reply.assert(StatusCode::OK);
            s.run_sql(
                "UPDATE vehicles SET archived_on = NULL, archived_at = NULL, archive_reason = NULL,
                     version = 1",
            )
            .await;
        } else {
            assert_eq!(rejected(&reply).len(), 1);
        }
    }
}

/// A stop that waited on a phone without a connection still arrives, and again after a lost answer. The table of cases
/// is in `access::vehicle`.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_stop_that_waited_still_arrives(pool: PgPool) {
    let s = setup(pool).await;
    let earlier = s
        .create(MEMBER, "fuel-stops", &stop(&days_ago(9), "10000"))
        .await;
    let body = json!({ "version": 1, "reason": "sold", "date": days_ago(3) });
    s.post(OWNER, "archive", &body).await.assert(StatusCode::OK);

    // Its day as entered counts: at half past midnight in UTC+2 it is still the day before in UTC.
    let waited = stop(&days_ago(3), "10400");
    let reply = s.post(MEMBER, "fuel-stops", &waited).await;
    reply.assert(StatusCode::CREATED);
    assert_eq!(reply.json["local_date"], days_ago(3));
    let again = s.post(MEMBER, "fuel-stops", &waited).await;
    assert_eq!(again.assert(StatusCode::OK).json, reply.json);
    let mut other = waited.clone();
    other["volume_l"] = json!("41");
    let other = s.post(MEMBER, "fuel-stops", &other).await;
    assert_eq!(other.code(), "stop_exists");

    // From after that day; typed now, though it says an earlier day; without an ID of the phone.
    is_archived(
        &s.post(MEMBER, "fuel-stops", &stop(&days_ago(2), "10500"))
            .await,
    );
    let mut typed_now = stop(&days_ago(4), "10100");
    typed_now["id"] = json!(Uuid::now_v7());
    is_archived(&s.post(MEMBER, "fuel-stops", &typed_now).await);
    typed_now.as_object_mut().unwrap().remove("id");
    is_archived(&s.post(MEMBER, "fuel-stops", &typed_now).await);
    // In another currency it is refused for the archive, not for the rate.
    typed_now["currency"] = json!("EUR");
    is_archived(&s.post(MEMBER, "fuel-stops", &typed_now).await);
    // One that does not fit, and somebody who may not.
    let odd = s
        .post(MEMBER, "fuel-stops", &stop(&days_ago(4), "9000"))
        .await;
    assert_eq!(odd.code(), "odometer_out_of_order");
    let reader = s
        .post(READER, "fuel-stops", &stop(&days_ago(4), "10100"))
        .await;
    assert_eq!(reader.code(), "forbidden");
    // Stored before, sent again: the answer of ever, whatever the day.
    s.run_sql("UPDATE vehicles SET archived_on = '2020-01-01', archived_at = '2020-01-01T12:00Z'")
        .await;
    s.post(MEMBER, "fuel-stops", &waited)
        .await
        .assert(StatusCode::OK);

    // It is not changed, deleted or restored, and a cost of that time does not arrive.
    let path = format!("fuel-stops/{}", earlier["id"].as_str().unwrap());
    is_archived(&s.send(MEMBER, Method::DELETE, &path, None).await);
    let cost = json!({
        "id": id_made(3600), "occurred_at": format!("{}T12:00:00Z", days_ago(9)), "category": "wash",
        "amount": "8"
    });
    is_archived(&s.post(MEMBER, "costs", &cost).await);
    assert_eq!(s.number("SELECT count(*) FROM fuel_stops").await, 2);
    assert_eq!(s.number("SELECT count(*) FROM costs").await, 0);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_archived_vehicle_is_nobodys_default(pool: PgPool) {
    let s = setup(pool).await;
    let id = json!(s.vehicle);
    for who in [OWNER, MEMBER] {
        assert_eq!(s.default_vehicle(who).await, id);
    }
    let new = json!({ "name": "Second", "fuel_type": "diesel" });
    let second = s.create(OWNER, "/vehicles", &new).await["id"].clone();
    assert_eq!(s.default_vehicle(OWNER).await, id);
    s.archived().await;
    // The only one left in use; none.
    assert_eq!(s.default_vehicle(OWNER).await, second);
    assert_eq!(s.default_vehicle(MEMBER).await, Value::Null);
    // It cannot be chosen.
    let choose = json!({ "default_vehicle_id": s.vehicle });
    let reply = s.send(MEMBER, Method::PATCH, "/me", Some(&choose)).await;
    let unknown = ("default_vehicle_id".to_owned(), "unknown".to_owned());
    assert_eq!(rejected(&reply), BTreeSet::from([unknown]));
    // Nor does it keep a new one from being the default.
    let new = json!({ "name": "Own", "fuel_type": "petrol" });
    let own = s.create(MEMBER, "/vehicles", &new).await["id"].clone();
    assert_eq!(s.default_vehicle(MEMBER).await, own);
    // Back after days, as when a deleted one is restored: whoever has a default keeps it.
    s.run_sql("UPDATE vehicles SET archived_at = now() - interval '25 hours' WHERE archived_at IS NOT NULL")
        .await;
    s.reactivated().await;
    assert_eq!(s.default_vehicle(OWNER).await, second);
    assert_eq!(s.default_vehicle(MEMBER).await, own);
    assert_eq!(s.default_vehicle(READER).await, id);
}

/// The routes that change something and name no vehicle in their path: the vehicle can be in the body or behind
/// an ID. A new one belongs here, with what it does to an archived vehicle.
const OTHER_WRITES: &[(&str, &str)] = &[
    // The next two tests.
    ("POST", "/api/v1/imports"),
    ("POST", "/api/v1/imports/{import_id}/undo"),
    ("POST", "/api/v1/invitations/join"),
    // `an_archived_vehicle_is_nobodys_default`.
    ("PATCH", "/api/v1/me"),
    // None of an existing vehicle.
    ("POST", "/api/v1/vehicles"),
    ("POST", "/api/v1/inbox/seen"),
    ("POST", "/api/v1/invitations"),
    ("DELETE", "/api/v1/invitations/{id}"),
    ("POST", "/api/v1/invitations/check"),
    ("POST", "/api/v1/invitations/accept"),
    ("POST", "/api/v1/invitations/accept/oidc"),
];

#[test]
fn every_other_route_that_writes_is_known() {
    let doc = serde_json::to_value(gefuel::api::openapi()).unwrap();
    let mut found = BTreeSet::new();
    for (path, item) in doc["paths"].as_object().unwrap() {
        // The account itself and the administration have no vehicles.
        let elsewhere = [
            "/vehicles/{vehicle_id}",
            "/admin/",
            "/auth/",
            "/me/",
            "/channels/",
        ];
        if elsewhere
            .iter()
            .any(|part| path.starts_with(&format!("/api/v1{part}")))
        {
            continue;
        }
        for method in item.as_object().unwrap().keys().filter(|one| *one != "get") {
            found.insert((method.to_ascii_uppercase(), path.clone()));
        }
    }
    let known: BTreeSet<_> = OTHER_WRITES
        .iter()
        .map(|(method, path)| ((*method).to_owned(), (*path).to_owned()))
        .collect();
    assert_eq!(found, known);
}

fn import(vehicles: &[(Uuid, Option<&str>)]) -> Value {
    let vehicles: Vec<Value> = vehicles
        .iter()
        .map(|(id, new)| {
            let mut stop = stop("2026-03-01", "9000");
            stop["is_full"] = json!(true);
            let mut one = json!({ "vehicle_id": id, "fuel_stops": [{ "row": 2, "stop": stop }] });
            if let Some(name) = new {
                one["new"] = json!({ "name": name, "fuel_type": "petrol", "currency": "CHF" });
            }
            one
        })
        .collect();
    json!({ "id": Uuid::now_v7(), "mode": "store", "file_kind": "csv", "vehicles": vehicles })
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn nothing_is_imported_or_undone_there(pool: PgPool) {
    let s = setup(pool).await;
    let second = Uuid::now_v7();
    let both = import(&[(s.vehicle, None), (second, Some("Second"))]);
    let stored = s.create(OWNER, "/imports", &both).await;
    let undo = format!("/imports/{}/undo", stored["import"]["id"].as_str().unwrap());
    let alone = import(&[(s.vehicle, None)]);
    s.archived().await;

    // Everything or nothing, also when only one of the vehicles is archived; a check says so, too.
    let mut check = import(&[(Uuid::now_v7(), Some("Third")), (s.vehicle, None)]);
    is_archived(&s.post(OWNER, "/imports", &check).await);
    check["mode"] = json!("check");
    is_archived(&s.post(OWNER, "/imports", &check).await);
    is_archived(&s.post(MEMBER, "/imports", &alone).await);
    assert_eq!(s.number("SELECT count(*) FROM vehicles").await, 2);

    // An undo leaves the part on the archived vehicle; with nothing else left it is refused.
    let can_undo = |import: &Value| {
        let parts = import["vehicles"].as_array().unwrap();
        parts
            .iter()
            .map(|one| one["can_undo"] == true)
            .collect::<Vec<_>>()
    };
    assert_eq!(can_undo(&s.get(OWNER, "/imports").await[0]), [false, true]);
    let reply = s.send(OWNER, Method::POST, &undo, None).await;
    reply.assert(StatusCode::OK);
    let parts = &reply.json["vehicles"];
    assert_eq!(parts[0]["undone_at"], Value::Null);
    assert!(parts[1]["undone_at"].is_string());
    is_archived(&s.send(OWNER, Method::POST, &undo, None).await);
    let there = "SELECT count(*) FROM fuel_stops WHERE deleted_at IS NULL";
    assert_eq!(s.number(there).await, 1);
    s.reactivated().await;
    s.send(OWNER, Method::POST, &undo, None)
        .await
        .assert(StatusCode::OK);
    assert_eq!(s.number(there).await, 0);
}

/// A link leads nowhere while the vehicle is archived, and works again when it is back.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn nobody_joins_or_gets_more_rights(pool: PgPool) {
    let s = setup(pool).await;
    common::create_user(
        &s.pool,
        "sam",
        common::plans::PASSWORD,
        common::NewUser::default(),
    )
    .await;
    let sam = common::login(&s.app, "sam", common::plans::PASSWORD).await;
    let reply = s
        .post(OWNER, "invitations", &json!({ "role": "member" }))
        .await;
    let link = reply.assert(StatusCode::CREATED).json["link"].clone();
    let token = link.as_str().unwrap().split_once('#').unwrap().1.to_owned();
    let ask = async |what: &str| {
        call(Method::POST, &format!("/api/v1/invitations/{what}"))
            .token(&sam)
            .json(&json!({ "token": token }))
            .send(&s.app)
            .await
    };
    s.archived().await;
    for what in ["check", "join"] {
        let reply = ask(what).await;
        reply.assert(StatusCode::NOT_FOUND);
        assert_eq!(reply.code(), "invitation_invalid", "{what}");
    }

    // A lower role, the same one, but no higher one.
    let role = async |user: Uuid, role: &str| {
        let body = json!({ "role": role });
        s.send(OWNER, Method::PUT, &format!("members/{user}"), Some(&body))
            .await
    };
    is_archived(&role(s.reader, "member").await);
    role(s.member, "member").await.assert(StatusCode::OK);
    role(s.member, "read_only").await.assert(StatusCode::OK);
    is_archived(&role(s.member, "member").await);
    s.reactivated().await;
    ask("join").await.assert(StatusCode::OK);
}

/// Deleting the vehicle for good works from the archive; its members are told that, too.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn it_can_be_deleted(pool: PgPool) {
    let s = setup(pool).await;
    s.archived().await;
    let path = format!("/vehicles/{}", s.vehicle);
    s.send(OWNER, Method::DELETE, &path, None)
        .await
        .assert(StatusCode::NO_CONTENT);
    assert_eq!(s.news(MEMBER).await[0].0, "access_removed");
    assert_eq!(s.news(MEMBER).await.len(), 1);
    assert!(
        audit_actions(&s.pool)
            .await
            .contains(&"vehicle_deleted".to_owned())
    );
}

// --- Plans ---------------------------------------------------------------------------------

fn at(text: &str) -> OffsetDateTime {
    OffsetDateTime::parse(text, &Rfc3339).unwrap()
}

/// One run of the hourly job at ten in the morning (UTC) of this day.
async fn run(s: &Setup, day: &str) -> Reminded {
    let rates = Arc::new(Rates::new(FxProvider::None));
    let now = at(&format!("{day}T10:00:00Z"));
    let done = reminders::run(&s.pool, &rates, now).await.unwrap();
    done.expect("no other run is at it")
}

/// Archived on this day, by the clock of the test.
async fn archive_on(s: &Setup, day: &str) {
    s.archived().await;
    sqlx::query("UPDATE vehicles SET archived_on = $1, archived_at = $2")
        .bind(at(&format!("{day}T12:00:00Z")).date())
        .bind(at(&format!("{day}T12:00:00Z")))
        .execute(&s.pool)
        .await
        .unwrap();
}

/// Taken back on this day: what the API does with the plans, by the clock of the test.
async fn reactivate_on(s: &Setup, day: &str) {
    let mut tx = s.pool.begin().await.unwrap();
    let now = at(&format!("{day}T09:00:00Z"));
    let soon = reminders::reactivate(&mut tx, s.vehicle, s.owner, now).await;
    assert!(!soon.unwrap());
    tx.commit().await.unwrap();
    assert_eq!(s.vehicle(OWNER).await["archived"], Value::Null);
}

/// A plan that was typed long before.
async fn plan(s: &Setup, due: &str, changes: &Value) -> Value {
    let mut body = json!({ "kind": "task", "category": "inspection", "due_date": due });
    for (key, value) in changes.as_object().unwrap() {
        body[key] = value.clone();
    }
    s.create(OWNER, "plans", &body).await
}

async fn due(s: &Setup, plan: &Value) -> Value {
    s.plan(&plan["id"]).await["due_date"].clone()
}

async fn payments(s: &Setup) -> Vec<String> {
    sqlx::query_scalar("SELECT local_date::text FROM costs ORDER BY local_date")
        .fetch_all(&s.pool)
        .await
        .unwrap()
}

/// Due dates of the reminders, oldest first.
async fn reminded(s: &Setup) -> Vec<String> {
    sqlx::query_scalar("SELECT due_date::text FROM reminders_sent ORDER BY due_date, subject")
        .fetch_all(&s.pool)
        .await
        .unwrap()
}

fn loan() -> Value {
    json!({ "category": "finance", "repeat_months": 1, "amount": "200", "auto_log": true })
}

/// Months in the archive: the app enters nothing, tells nothing and renews nothing. Back again, its payments go on
/// with the next one, on the day of the month that was typed.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn payments_and_contracts_rest_and_go_on(pool: PgPool) {
    let s = setup(pool).await;
    let paid = plan(&s, "2027-01-31", &loan()).await;
    let mut once = loan();
    once.as_object_mut().unwrap().remove("repeat_months");
    let once = plan(&s, "2027-04-10", &once).await;
    let contract = json!({
        "kind": "contract", "category": "insurance", "term_end": "2027-06-30", "notice_months": 1,
        "renew_months": 12, "due_date": "2027-05-01", "repeat_months": 12, "amount": "600", "auto_log": true
    });
    let contract = s.create(OWNER, "plans", &contract).await;
    let ends = json!({ "kind": "contract", "category": "membership", "term_end": "2027-05-31" });
    let ends = s.create(OWNER, "plans", &ends).await;
    // Deleted and brought back later, it has rested like the others.
    let undone = plan(&s, "2027-03-15", &loan()).await;
    let undone_path = format!("plans/{}", undone["id"].as_str().unwrap());
    s.send(OWNER, Method::DELETE, &undone_path, None).await;
    assert_eq!(run(&s, "2027-02-01").await.payments, 1);

    archive_on(&s, "2027-02-10").await;
    for day in ["2027-02-28", "2027-04-10", "2027-05-20", "2027-08-15"] {
        assert_eq!(run(&s, day).await, Reminded::default(), "{day}");
    }
    reactivate_on(&s, "2027-08-15").await;
    let restore = format!("{undone_path}/restore");
    s.send(OWNER, Method::POST, &restore, None)
        .await
        .assert(StatusCode::OK);
    assert_eq!(due(&s, &paid).await, "2027-08-31");
    assert_eq!(due(&s, &contract).await, "2028-05-01");
    // No next one to go on with: it is due, and a person's to tick off.
    let now = s.plan(&once["id"]).await;
    assert_eq!(
        (&now["due_date"], &now["auto_log"], &now["ended_at"]),
        (&json!("2027-04-10"), &json!(false), &Value::Null)
    );
    // The first run renews one contract and ends the other, each in one step. Today is not in between: the payment
    // of the one that came back is entered.
    let expected = Reminded {
        contracts: 2,
        reminders: 1,
        payments: 1,
        failed: 0,
    };
    assert_eq!(run(&s, "2027-08-15").await, expected);
    assert_eq!(run(&s, "2027-08-16").await, Reminded::default());
    assert_eq!(due(&s, &undone).await, "2027-09-15");
    assert_eq!(s.plan(&contract["id"]).await["term_end"], "2028-06-30");
    assert_eq!(s.plan(&ends["id"]).await["state"], "ended");
    assert_eq!(reminded(&s).await, ["2027-04-10"]);
    // On as ever.
    assert_eq!(run(&s, "2027-08-31").await.payments, 1);
    assert_eq!(
        payments(&s).await,
        ["2027-01-31", "2027-08-15", "2027-08-31"]
    );
    // Whoever did it is in the log, with names of fields only.
    let log = "SELECT count(*) FROM audit_log a JOIN vehicles v ON v.owner_id = a.actor_user_id
               WHERE a.action = 'plan_updated' AND a.detail->'fields' IN ('[\"due_date\"]', '[\"auto_log\"]')";
    assert_eq!(s.number(log).await, 3);
}

/// A payment that was due on the day of the archive, or before, and not entered yet: entered afterwards, that one
/// alone. Also when it waits for a rate and a person ticks it off.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_payment_from_before_is_still_entered(pool: PgPool) {
    let s = setup(pool).await;
    let paid = plan(&s, "2027-01-31", &loan()).await;
    let mut abroad = loan();
    abroad["currency"] = json!("EUR");
    let abroad = plan(&s, "2027-01-15", &abroad).await;
    archive_on(&s, "2027-01-31").await;
    assert_eq!(run(&s, "2027-03-31").await, Reminded::default());
    reactivate_on(&s, "2027-06-10").await;
    assert_eq!(due(&s, &paid).await, "2027-01-31");
    assert_eq!(run(&s, "2027-06-10").await.payments, 1);
    assert_eq!(payments(&s).await, ["2027-01-31"]);
    assert_eq!(due(&s, &paid).await, "2027-06-30");

    assert_eq!(due(&s, &abroad).await, "2027-01-15");
    let rate = json!({ "amount": "200", "currency": "EUR", "fx_rate": "0.95" });
    s.done(&abroad, "2026-12-01", &rate).await;
    assert_eq!(due(&s, &abroad).await, "2027-02-15");
    assert_eq!(run(&s, "2027-06-11").await.payments, 0);
    assert_eq!(due(&s, &abroad).await, "2027-06-15");

    // A person who sets a date in between means it.
    let now = s.plan(&paid["id"]).await;
    let body = json!({
        "version": now["version"], "category": "finance", "due_date": "2027-05-31", "repeat_months": 1,
        "amount": "200", "auto_log": true
    });
    let path = format!("plans/{}", paid["id"].as_str().unwrap());
    s.send(OWNER, Method::PUT, &path, Some(&body))
        .await
        .assert(StatusCode::OK);
    assert_eq!(run(&s, "2027-06-12").await.payments, 1);
    assert!(payments(&s).await.contains(&"2027-05-31".to_owned()));
}

/// Taken back after a year: what a person has to do and came due meanwhile is due, and told once, one entry per plan
/// however many of its dates have passed.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn there_is_one_entry_per_plan_that_is_due(pool: PgPool) {
    let s = setup(pool).await;
    let from_done = plan(&s, "2027-06-15", &json!({ "repeat_months": 12 })).await;
    let schedule = json!({ "repeat_months": 1, "repeat_from": "schedule" });
    let monthly = plan(&s, "2027-04-01", &schedule).await;
    let single = plan(&s, "2027-07-01", &json!({})).await;
    let was_due = plan(&s, "2027-02-01", &json!({ "repeat_months": 12 })).await;
    plan(&s, "2028-03-01", &json!({})).await;
    plan(&s, "2029-01-01", &json!({})).await;
    // A payment of a contract that nobody has ticked off.
    let contract = json!({
        "kind": "contract", "category": "insurance", "due_date": "2027-05-01", "repeat_months": 12
    });
    s.create(OWNER, "plans", &contract).await;
    // By the odometer: 50 km a day by the estimate.
    s.run_sql(
        "INSERT INTO costs (vehicle_id, occurred_at, local_date, utc_offset_minutes, category, odometer_km)
         SELECT v.id, r.day + time '08:00' AT TIME ZONE 'UTC', r.day, 0, 'wash', r.km
         FROM vehicles v, (VALUES (date '2027-01-01', 10000), (date '2027-01-21', 11000)) r(day, km)",
    )
    .await;
    let by_km = json!({ "kind": "task", "category": "service", "due_km": "15000" });
    s.create(OWNER, "plans", &by_km).await;
    // Put off by the owner until a day in between.
    s.run_sql(
        "INSERT INTO plan_snoozes
         SELECT p.id, v.owner_id, '2027-08-01' FROM plans p, vehicles v WHERE p.due_date = '2027-07-01'",
    )
    .await;
    assert_eq!(run(&s, "2027-02-01").await.reminders, 1);
    archive_on(&s, "2027-02-10").await;
    assert_eq!(run(&s, "2027-07-01").await, Reminded::default());
    assert_eq!(s.news(OWNER).await, [], "out of sight");

    reactivate_on(&s, "2028-02-15").await;
    for (plan, day) in [
        (&from_done, "2027-06-15"),
        (&monthly, "2027-04-01"),
        (&single, "2027-07-01"),
        (&was_due, "2027-02-01"),
    ] {
        let now = s.plan(&plan["id"]).await;
        assert_eq!(now["due_date"], day);
        assert_eq!(now["version"], plan["version"]);
    }
    // These four, the contract, the one by kilometres, and the one that lies ahead in March.
    let told = Reminded {
        reminders: 7,
        ..Reminded::default()
    };
    assert_eq!(run(&s, "2028-02-15").await, told);
    assert_eq!(s.news(OWNER).await.len(), 7);
    assert_eq!(run(&s, "2028-02-16").await, Reminded::default());
}

/// A notice deadline that is near is told although its stage began in the archive: missed, it costs a term.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_notice_deadline_ahead_is_told(pool: PgPool) {
    let s = setup(pool).await;
    let contract = json!({
        "kind": "contract", "category": "insurance", "term_end": "2027-12-31", "notice_months": 3
    });
    s.create(OWNER, "plans", &contract).await;
    archive_on(&s, "2027-03-01").await;
    reactivate_on(&s, "2027-09-24").await;
    assert_eq!(run(&s, "2027-09-24").await.reminders, 1);
    assert_eq!(reminded(&s).await, ["2027-09-30"]);
}

/// Everything anybody has of the vehicle and could notice: as it is stored, and as the API tells it.
async fn everything(s: &Setup) -> Value {
    let mut found = json!({});
    for table in [
        "plans",
        "inbox_entries",
        "reminders_sent",
        "plan_snoozes",
        "push_devices",
        "push_outbox",
        "notify_channels",
        "channel_outbox",
        "invitations",
        "vehicle_members",
        "vehicle_boards",
        "vehicle_notifications",
        "costs",
        "archived_defaults",
    ] {
        let sql = format!("SELECT COALESCE(jsonb_agg(t ORDER BY t::text), '[]') FROM {table} t");
        found[table] = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_one(&s.pool)
            .await
            .unwrap();
    }
    for who in [OWNER, MEMBER, READER] {
        found[format!("inbox {who}")] = s.get(who, "/inbox").await;
        found[format!("count {who}")] = s.get(who, "/inbox/count").await;
        found[format!("default {who}")] = s.default_vehicle(who).await;
        found[format!("plans {who}")] = s.get(who, "plans").await;
    }
    found
}

/// Archived by mistake and taken back a minute later: nobody notices anything, and what waited to be sent still
/// waits. The jobs run in between.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_mistake_taken_back_changes_nothing(pool: PgPool) {
    let s = setup(pool).await;
    // The owner has another vehicle, and this one as default; the reader chose nothing.
    let new = json!({ "name": "Second", "fuel_type": "diesel" });
    s.create(OWNER, "/vehicles", &new).await;
    let on = json!({ "enabled": true });
    s.send(MEMBER, Method::PUT, "reminders", Some(&on)).await;
    let own = json!({ "tiles": ["price"] });
    s.send(READER, Method::PATCH, "board", Some(&own)).await;
    s.create(OWNER, "invitations", &json!({ "role": "member" }))
        .await;
    s.create(
        OWNER,
        "plans",
        &json!({ "kind": "contract", "category": "insurance", "term_end": today() }),
    )
    .await;
    plan(&s, &days_ago(5), &json!({ "repeat_months": 12 })).await;
    let put_off = plan(&s, &today(), &json!({})).await;
    let later = format!("plans/{}/snooze", put_off["id"].as_str().unwrap());
    let until = json!({ "until": days_ago(-3) });
    s.send(OWNER, Method::PUT, &later, Some(&until)).await;
    s.run_sql("UPDATE plans SET dates_set_at = now() - interval '1 year'")
        .await;
    s.run_sql(
        "INSERT INTO push_devices (user_id, endpoint_hash, sealed, language)
         SELECT id, sha256(username::bytea), 'sealed', 'en' FROM users",
    )
    .await;
    s.run_sql(
        "INSERT INTO notify_channels (user_id, kind, sealed, language, confirmed_at)
         SELECT id, 'mail', 'sealed', 'en', now() FROM users",
    )
    .await;
    s.run_sql("UPDATE instance_settings SET mail_reminders = true")
        .await;
    // Owner: the late one. Member: that and the one of today.
    assert_eq!(run(&s, &today()).await.reminders, 3);
    // An automatic payment of today that the job has not come to yet.
    plan(&s, &today(), &loan()).await;
    // It was archived once before, and everyone read that it is back.
    s.run_sql(
        "INSERT INTO inbox_entries (user_id, kind, vehicle_id, created_at, updated_at, read_at)
         SELECT user_id, 'vehicle_reactivated', vehicle_id, '2026-01-01', '2026-01-01', '2026-01-02'
         FROM vehicle_members",
    )
    .await;

    let before = everything(&s).await;
    assert_eq!(before["push_outbox"].as_array().unwrap().len(), 3);
    assert_eq!(before["channel_outbox"].as_array().unwrap().len(), 3);
    s.archived().await;
    assert_eq!(s.get(OWNER, "/inbox/count").await["unread"], 0);
    assert_eq!(run(&s, &today()).await, Reminded::default());
    let now = at(&format!("{}T10:05:00Z", today()));
    let (again, settled) = (now + Duration::MINUTE, now - Duration::MINUTE);
    let devices = gefuel::db::push::claim(&s.pool, now, settled, again, &(0..24), 9).await;
    assert!(devices.unwrap().is_empty(), "nothing is sent meanwhile");
    let channels =
        gefuel::db::channels::claim(&s.pool, "mail", now, settled, again, &(0..24), 9).await;
    assert!(channels.unwrap().is_empty());
    s.reactivated().await;
    let after = everything(&s).await;
    for (what, value) in before.as_object().unwrap() {
        assert_eq!(&after[what], value, "{what}");
    }
    // What waited is sent now, and the payment entered.
    let devices = gefuel::db::push::claim(&s.pool, now, settled, again, &(0..24), 9).await;
    assert_eq!(devices.unwrap().len(), 2);
    assert_eq!(run(&s, &today()).await.payments, 1);
}

/// What was told and not read is back as it was after months, too.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn reminders_are_out_of_sight_in_the_archive(pool: PgPool) {
    let s = setup(pool).await;
    plan(&s, "2028-03-31", &json!({})).await;
    let on = json!({ "enabled": true });
    s.send(MEMBER, Method::PUT, "reminders", Some(&on)).await;
    assert_eq!(run(&s, "2028-04-10").await.reminders, 2);
    let before = s.get(OWNER, "/inbox").await;
    archive_on(&s, "2028-04-11").await;
    assert_eq!(
        s.get(OWNER, "/inbox").await,
        json!({ "entries": [], "unread": 0 })
    );
    assert_eq!(s.get(MEMBER, "/inbox/count").await["unread"], 1, "the news");
    reactivate_on(&s, "2028-09-01").await;
    assert_eq!(s.get(OWNER, "/inbox").await, before);
    assert_eq!(
        run(&s, "2028-09-01").await,
        Reminded::default(),
        "told already"
    );
}

// --- At the same time ----------------------------------------------------------------------

/// A stop or a cost that is being written: archiving waits and then sees it.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn archiving_waits_for_a_running_write(pool: PgPool) {
    let s = setup(pool).await;
    let mut write = s.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM vehicles FOR UPDATE")
        .execute(&mut *write)
        .await
        .unwrap();
    let body = json!({ "version": 1, "reason": "sold", "date": days_ago(5) });
    let path = format!("/api/v1/vehicles/{}/archive", s.vehicle);
    let archive = {
        let (app, call) = (s.app.clone(), call(Method::POST, &path));
        let call = call.token(&s.tokens[OWNER]).json(&body);
        tokio::spawn(async move { call.send(&app).await })
    };
    until_blocked(&s.pool).await;
    sqlx::query(
        "INSERT INTO fuel_stops (vehicle_id, occurred_at, local_date, utc_offset_minutes, odometer_km,
             volume_l, price_entry, pump_total, pump_price_per_l, paid_total, currency, fx_rate,
             fx_source, paid_total_vehicle)
         SELECT id, now(), (now() AT TIME ZONE 'UTC')::date, 0, 10000, 40, 'total', 80, 2, 80, 'CHF', 1,
                'same', 80 FROM vehicles",
    )
    .execute(&mut *write)
    .await
    .unwrap();
    write.commit().await.unwrap();
    let late = ("date".to_owned(), "before_last_stop".to_owned());
    assert_eq!(rejected(&archive.await.unwrap()), BTreeSet::from([late]));
}

/// The other way round: whatever waited for the archiving finds the vehicle archived.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_write_that_waited_for_the_archiving_is_refused(pool: PgPool) {
    let s = setup(pool).await;
    let cost = json!({
        "occurred_at": format!("{}T12:00:00Z", days_ago(9)), "category": "wash", "amount": "8"
    });
    let plan = json!({ "kind": "task", "category": "service", "due_date": "2028-03-31" });
    let plate = json!({ "plate": "ZH 1" });
    for (who, path, body) in [
        (MEMBER, "fuel-stops", stop(&today(), "10000")),
        (MEMBER, "costs", cost),
        (MEMBER, "plans", plan),
        (OWNER, "plates", plate),
        (OWNER, "/imports", import(&[(s.vehicle, None)])),
    ] {
        let mut change = s.pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM vehicles FOR UPDATE")
            .execute(&mut *change)
            .await
            .unwrap();
        let full = match path.strip_prefix('/') {
            Some(rest) => format!("/api/v1/{rest}"),
            None => format!("/api/v1/vehicles/{}/{path}", s.vehicle),
        };
        let write = {
            let (app, call) = (s.app.clone(), call(Method::POST, &full));
            let call = call.token(&s.tokens[who]).json(&body);
            tokio::spawn(async move { call.send(&app).await })
        };
        until_blocked(&s.pool).await;
        // Yesterday, so the stop is from after it.
        sqlx::query(
            "UPDATE vehicles SET archived_on = (now() AT TIME ZONE 'UTC')::date - 1, archived_at = now(),
                 archive_reason = 'sold'",
        )
        .execute(&mut *change)
        .await
        .unwrap();
        change.commit().await.unwrap();
        is_archived(&write.await.unwrap());
        s.run_sql(
            "UPDATE vehicles SET archived_on = NULL, archived_at = NULL, archive_reason = NULL",
        )
        .await;
    }
    let left = "SELECT (SELECT count(*) FROM fuel_stops) + (SELECT count(*) FROM costs)
                     + (SELECT count(*) FROM plans) + (SELECT count(*) FROM vehicle_plates)";
    assert_eq!(s.number(left).await, 0);
}

/// The hourly job had the vehicle on its list when it was archived.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_job_leaves_a_vehicle_that_is_archived_meanwhile(pool: PgPool) {
    let s = setup(pool).await;
    plan(&s, "2027-01-31", &loan()).await;
    let mut change = s.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM vehicles FOR UPDATE")
        .execute(&mut *change)
        .await
        .unwrap();
    let job = {
        let pool = s.pool.clone();
        tokio::spawn(async move {
            let rates = Arc::new(Rates::new(FxProvider::None));
            reminders::run(&pool, &rates, at("2027-02-01T10:00:00Z")).await
        })
    };
    until_blocked(&s.pool).await;
    sqlx::query(
        "UPDATE vehicles SET archived_on = '2027-02-01', archived_at = now(), archive_reason = 'sold'",
    )
    .execute(&mut *change)
    .await
    .unwrap();
    change.commit().await.unwrap();
    let done = job.await.unwrap().unwrap();
    assert_eq!(done, Some(Reminded::default()));
    assert_eq!(payments(&s).await, [] as [&str; 0]);
}
