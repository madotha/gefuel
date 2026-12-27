//! Plans through the API: what is stored, who may know of what, and what a cost does to its plan. The role
//! matrix of the routes is in `tests/server/vehicles.rs`, the due logic in the calc crate, the hourly job and
//! the inbox in `tests/server/reminders.rs`. All data is made up.

use crate::common;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use common::{
    Reply,
    plans::{MEMBER, OWNER, READER, Setup, setup},
};

/// A day from today on (UTC, which counts while nobody has told a time zone).
fn day(offset: i64) -> String {
    (OffsetDateTime::now_utc().date() + Duration::days(offset)).to_string()
}

fn inspection() -> Value {
    json!({ "kind": "task", "category": "inspection", "due_date": "2027-03-31", "repeat_months": 12 })
}

/// A contract nobody but the owner may know of.
fn contract() -> Value {
    json!({
        "kind": "contract", "category": "insurance", "title": "Secret title", "due_date": "2027-01-31",
        "repeat_months": 6, "amount": "390.5", "currency": "EUR", "provider": "Secret provider",
        "contract_number": "SECRET-1", "term_start": "2026-01-01", "term_end": "2027-12-31",
        "notice_months": 3, "renew_months": 12
    })
}

/// The body of an edit that changes nothing but this.
fn edit(plan: &Value, changes: &Value) -> Value {
    let mut body = json!({});
    for key in [
        "version",
        "category",
        "title",
        "due_date",
        "due_km",
        "repeat_months",
        "repeat_km",
        "repeat_from",
        "lead_days",
        "lead_km",
        "amount",
        "currency",
        "auto_log",
        "provider",
        "contract_number",
        "term_start",
        "term_end",
        "notice_months",
        "renew_months",
        "owner_only",
    ] {
        body[key] = plan[key].clone();
    }
    for (key, value) in changes.as_object().unwrap() {
        body[key] = value.clone();
    }
    body
}

fn path(plan: &Value) -> String {
    format!("plans/{}", plan["id"].as_str().unwrap())
}

fn cost_path(cost: &Value) -> String {
    format!("costs/{}", cost["id"].as_str().unwrap())
}

fn rejected(reply: &Reply) -> Vec<(String, String)> {
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    reply.json["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|error| (text(&error["field"]), text(&error["code"])))
        .collect()
}

/// (due date, due km, last done) of a plan now.
async fn stands(s: &Setup, plan: &Value) -> (Value, Value, Value) {
    let now = s.plan(&plan["id"]).await;
    (
        now["due_date"].clone(),
        now["due_km"].clone(),
        now["last_done_date"].clone(),
    )
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_plan_is_stored_and_answered_as_entered(pool: PgPool) {
    let s = setup(pool).await;
    let id = Uuid::now_v7();
    let mut body = contract();
    body["id"] = json!(id);
    let mut answer = s.create(OWNER, "plans", &body).await;
    assert_eq!(s.plan(&answer["id"]).await, answer);
    for key in ["created_at", "updated_at", "next_if_done_today"] {
        assert!(
            !answer
                .as_object_mut()
                .unwrap()
                .remove(key)
                .unwrap()
                .is_null()
        );
    }
    // How it stands depends on the day the test runs.
    for key in ["state", "due_state", "notice_state"] {
        answer.as_object_mut().unwrap().remove(key).unwrap();
    }
    assert_eq!(
        answer,
        json!({
            "id": id, "kind": "contract", "category": "insurance", "title": "Secret title",
            "due_date": "2027-01-31", "due_km": null, "estimated_due_date": null, "repeat_months": 6,
            "repeat_km": null, "repeat_from": "schedule", "lead_days": null, "lead_km": null,
            "amount": "390.50", "currency": "EUR", "auto_log": false, "provider": "Secret provider",
            "contract_number": "SECRET-1", "term_start": "2026-01-01", "term_end": "2027-12-31",
            "notice_months": 3, "renew_months": 12, "notice_deadline": "2027-09-30",
            "owner_only": true, "last_done_date": null, "last_done_km": null, "last_cost_id": null,
            "snoozed_until": null, "ended_at": null, "version": 1
        })
    );

    // The same request again changes nothing; the same ID otherwise is told apart.
    s.send(OWNER, Method::POST, "plans", Some(&body))
        .await
        .assert(StatusCode::OK);
    let mut other = inspection();
    other["id"] = json!(id);
    for (who, code) in [(OWNER, "plan_exists"), (MEMBER, "id_taken")] {
        let reply = s.send(who, Method::POST, "plans", Some(&other)).await;
        assert_eq!((reply.status, reply.code()), (StatusCode::CONFLICT, code));
    }
    assert_eq!(s.number("SELECT count(*) FROM plans").await, 1);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn wrong_fields_are_told_by_name(pool: PgPool) {
    let s = setup(pool).await;
    let base = |kind: &str| json!({ "kind": kind, "category": "other", "due_date": "2027-03-31" });
    for (kind, changes, field, code) in [
        ("task", json!({ "due_date": null }), "due_date", "required"),
        (
            "task",
            json!({ "due_date": "2027-02-29" }),
            "due_date",
            "invalid",
        ),
        (
            "task",
            json!({ "due_date": "2200-01-01" }),
            "due_date",
            "out_of_range",
        ),
        (
            "task",
            json!({ "repeat_months": 0 }),
            "repeat_months",
            "out_of_range",
        ),
        (
            "task",
            json!({ "repeat_km": "5000" }),
            "repeat_km",
            "not_allowed",
        ),
        (
            "task",
            json!({ "due_km": "10", "repeat_km": "0" }),
            "repeat_km",
            "out_of_range",
        ),
        (
            "task",
            json!({ "provider": "x" }),
            "provider",
            "not_allowed",
        ),
        (
            "task",
            json!({ "term_end": "2027-01-01" }),
            "term_end",
            "not_allowed",
        ),
        (
            "task",
            json!({ "lead_days": 367 }),
            "lead_days",
            "out_of_range",
        ),
        (
            "task",
            json!({ "title": "x".repeat(101) }),
            "title",
            "too_long",
        ),
        (
            "task",
            json!({ "amount": "1.234" }),
            "amount",
            "too_many_decimals",
        ),
        ("task", json!({ "amount": "-1" }), "amount", "out_of_range"),
        (
            "task",
            json!({ "currency": "XXX" }),
            "currency",
            "unknown_currency",
        ),
        ("task", json!({ "auto_log": true }), "amount", "required"),
        (
            "task",
            json!({ "auto_log": true, "amount": "1", "repeat_from": "done" }),
            "repeat_from",
            "not_allowed",
        ),
        (
            "task",
            json!({ "auto_log": true, "amount": "1", "due_km": "1000" }),
            "auto_log",
            "not_allowed",
        ),
        (
            "task",
            json!({ "auto_log": true, "amount": "1", "due_date": day(-368) }),
            "due_date",
            "out_of_range",
        ),
        (
            "contract",
            json!({ "due_km": "1000" }),
            "due_km",
            "not_allowed",
        ),
        (
            "contract",
            json!({ "repeat_from": "done" }),
            "repeat_from",
            "not_allowed",
        ),
        (
            "contract",
            json!({ "notice_months": 3 }),
            "notice_months",
            "not_allowed",
        ),
        (
            "contract",
            json!({ "renew_months": 3 }),
            "renew_months",
            "not_allowed",
        ),
        (
            "contract",
            json!({ "term_start": "2027-01-02", "term_end": "2027-01-01" }),
            "term_end",
            "out_of_range",
        ),
    ] {
        let mut body = base(kind);
        for (key, value) in changes.as_object().unwrap() {
            body[key] = value.clone();
        }
        let reply = s.send(OWNER, Method::POST, "plans", Some(&body)).await;
        let expected = vec![(field.to_owned(), code.to_owned())];
        assert_eq!(rejected(&reply), expected, "{kind} {changes}");
    }
    assert_eq!(s.number("SELECT count(*) FROM plans").await, 0);
}

/// Per role and per read path: a plan for the owner only leaves no trace, and every answer about it is the
/// one for an ID that was never given.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn nobody_but_the_owner_learns_of_a_plan_for_the_owner_only(pool: PgPool) {
    let s = setup(pool).await;
    let hidden = s.create(OWNER, "plans", &contract()).await;
    let shared = s.create(MEMBER, "plans", &inspection()).await;
    assert_eq!(shared["owner_only"], false);
    let cost = s.done(&hidden, "2026-03-10", &json!({})).await;
    assert_eq!(cost["plan"]["title"], "Secret title");
    // As the app writes it.
    s.run_sql("UPDATE plan_completions SET automatic = true")
        .await;
    let mine = s.get(OWNER, &cost_path(&cost)).await;
    assert_eq!(mine["automatic"], true);
    let unknown = json!({ "id": Uuid::now_v7() });
    let secrets = |text: &str| {
        [
            "Secret",
            "SECRET",
            "insurance",
            hidden["id"].as_str().unwrap(),
        ]
        .iter()
        .any(|word| text.contains(word))
    };

    for who in [MEMBER, READER] {
        let listed = s.get(who, "plans").await;
        assert_eq!(listed["plans"].as_array().unwrap().len(), 1);
        assert_eq!(listed["plans"][0]["id"], shared["id"]);
        // The cost itself is an ordinary one.
        let seen = s.get(who, &cost_path(&cost)).await;
        assert_eq!(
            (&seen["plan"], &seen["automatic"]),
            (&Value::Null, &json!(false))
        );
        let history = s.get(who, "history").await;
        let row = &history["entries"][0]["cost"];
        assert_eq!(
            (&row["plan"], &row["automatic"]),
            (&Value::Null, &json!(false))
        );
        let backup = s.get(who, "/me/export.json").await;
        let vehicle = &backup["vehicles"][0];
        assert_eq!(vehicle["plans"].as_array().unwrap().len(), 1);
        assert!(vehicle["costs"][0].get("plan_id").is_none());
        assert!(vehicle["costs"][0].get("automatic").is_none());
        for path in [
            "plans",
            "history",
            "history?q=secret",
            "/me/export.json",
            "/inbox",
        ] {
            let reply = s.send(who, Method::GET, path, None).await;
            let text = String::from_utf8(reply.body)
                .unwrap()
                .replace("\"insurance\"", "");
            let text = if path == "plans" || path == "/inbox" {
                reply.json.to_string()
            } else {
                text
            };
            assert!(!secrets(&text), "{who} {path}: {text}");
        }
        let csv = s.send(who, Method::GET, "export-costs.csv", None).await;
        assert!(!String::from_utf8(csv.body).unwrap().contains("Secret"));
        // Reading and putting off.
        let until = json!({ "until": day(20) });
        for (method, rest, body) in [
            (Method::GET, "", None),
            (Method::PUT, "/snooze", Some(&until)),
            (Method::DELETE, "/snooze", None),
        ] {
            for plan in [&hidden, &unknown] {
                let path = format!("{}{rest}", path(plan));
                let reply = s.send(who, method.clone(), &path, body).await;
                assert_eq!(
                    (reply.status, reply.code()),
                    (StatusCode::NOT_FOUND, "not_found")
                );
            }
        }
    }

    // Writing: a member gets the same answer for both, a reader the one of the route.
    let body = edit(&hidden, &json!({ "owner_only": false }));
    for plan in [&hidden, &unknown] {
        for (method, rest, body) in [
            (Method::PUT, "", Some(&body)),
            (Method::DELETE, "", None),
            (Method::POST, "/restore", None),
        ] {
            let path = format!("{}{rest}", path(plan));
            for (who, status) in [
                (MEMBER, StatusCode::NOT_FOUND),
                (READER, StatusCode::FORBIDDEN),
            ] {
                s.send(who, method.clone(), &path, body)
                    .await
                    .assert(status);
            }
        }
        for version in [1, 2] {
            let done = json!({
                "occurred_at": "2026-03-11T08:00:00Z", "category": "other", "amount": null,
                "completes": { "plan_id": plan["id"], "version": version }
            });
            let reply = s.send(MEMBER, Method::POST, "costs", Some(&done)).await;
            assert_eq!(
                rejected(&reply),
                [("completes".to_owned(), "unknown".to_owned())]
            );
        }
    }
    // The mark is the owner's to set.
    let mut mine = inspection();
    mine["owner_only"] = json!(true);
    let reply = s.send(MEMBER, Method::POST, "plans", Some(&mine)).await;
    assert_eq!(
        rejected(&reply),
        [("owner_only".to_owned(), "not_allowed".to_owned())]
    );
    let marked = edit(&shared, &json!({ "owner_only": true }));
    let reply = s
        .send(MEMBER, Method::PUT, &path(&shared), Some(&marked))
        .await;
    assert_eq!(
        rejected(&reply),
        [("owner_only".to_owned(), "not_allowed".to_owned())]
    );
    // Set by the owner, it is gone for the one who made it, also under its own ID.
    let marked = s
        .send(OWNER, Method::PUT, &path(&shared), Some(&marked))
        .await;
    marked.assert(StatusCode::OK);
    let mut again = inspection();
    again["id"] = shared["id"].clone();
    let reply = s.send(MEMBER, Method::POST, "plans", Some(&again)).await;
    assert_eq!(reply.code(), "id_taken");
    let reply = s.send(MEMBER, Method::GET, &path(&shared), None).await;
    reply.assert(StatusCode::NOT_FOUND);

    // The owner has both, and the backup of the owner alone holds them.
    let backup = s.get(OWNER, "/me/export.json").await;
    let vehicle = &backup["vehicles"][0];
    assert_eq!(vehicle["plans"].as_array().unwrap().len(), 2);
    assert_eq!(vehicle["plans"][0]["contract_number"], "SECRET-1");
    assert_eq!(vehicle["costs"][0]["plan_id"], hidden["id"]);
    assert_eq!(vehicle["costs"][0]["automatic"], true);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_cost_completes_a_plan_and_deleting_it_moves_the_plan_back(pool: PgPool) {
    let s = setup(pool).await;
    let mut service = inspection();
    service["due_km"] = json!("30000");
    service["repeat_km"] = json!("15000");
    let plan = s.create(MEMBER, "plans", &service).await;
    let begin = (json!("2027-03-31"), json!("30000"), Value::Null);

    let id = Uuid::now_v7();
    let first = json!({
        "id": id, "occurred_at": "2026-12-20T18:00:00+01:00", "category": "service", "amount": "340",
        "odometer_km": "28500", "completes": { "plan_id": plan["id"], "version": 1 }
    });
    let a = s.create(MEMBER, "costs", &first).await;
    let title = json!({ "id": plan["id"], "category": "inspection", "title": null });
    assert_eq!((&a["plan"], &a["automatic"]), (&title, &json!(false)));
    let after_a = (json!("2027-12-20"), json!("43500"), json!("2026-12-20"));
    assert_eq!(stands(&s, &plan).await, after_a);
    let now = s.plan(&plan["id"]).await;
    assert_eq!(
        (&now["last_done_km"], &now["last_cost_id"]),
        (&json!("28500"), &a["id"])
    );
    // The answer got lost: a repeat moves nothing. Someone else saw the plan before it moved.
    s.send(MEMBER, Method::POST, "costs", Some(&first))
        .await
        .assert(StatusCode::OK);
    let mut late = first.clone();
    late["id"] = json!(Uuid::now_v7());
    let reply = s.send(OWNER, Method::POST, "costs", Some(&late)).await;
    assert_eq!(
        (reply.status, reply.code()),
        (StatusCode::CONFLICT, "plan_changed")
    );
    assert_eq!(stands(&s, &plan).await, after_a);
    assert_eq!(s.number("SELECT count(*) FROM costs").await, 1);

    // Undo and undo of the undo.
    let restore = |cost: &Value| format!("{}/restore", cost_path(cost));
    s.send(MEMBER, Method::DELETE, &cost_path(&a), None)
        .await
        .assert(StatusCode::NO_CONTENT);
    assert_eq!(stands(&s, &plan).await, begin);
    s.send(MEMBER, Method::POST, &restore(&a), None)
        .await
        .assert(StatusCode::OK);
    assert_eq!(stands(&s, &plan).await, after_a);

    // Two in a row: only the last one moves the plan, whichever is deleted first.
    let b = s
        .done(
            &plan,
            "2027-01-05",
            &json!({ "occurred_at": day(0) + "T00:00:00Z" }),
        )
        .await;
    let after_b = stands(&s, &plan).await;
    assert_ne!(after_b, after_a);
    s.send(OWNER, Method::DELETE, &cost_path(&a), None).await;
    assert_eq!(stands(&s, &plan).await, after_b);
    s.send(OWNER, Method::DELETE, &cost_path(&b), None).await;
    assert_eq!(stands(&s, &plan).await, begin);
    s.send(OWNER, Method::POST, &restore(&b), None).await;
    assert_eq!(stands(&s, &plan).await, begin, "it did not start from here");
    s.send(OWNER, Method::POST, &restore(&a), None).await;
    assert_eq!(stands(&s, &plan).await, after_b);

    // Both at once.
    let versions = |costs: [&Value; 2]| -> Value {
        costs
            .iter()
            .map(|cost| json!({ "id": cost["id"], "version": cost["version"] }))
            .collect()
    };
    let (now_a, now_b) = (
        s.get(OWNER, &cost_path(&a)).await,
        s.get(OWNER, &cost_path(&b)).await,
    );
    let batch = json!({ "action": "delete", "costs": versions([&now_a, &now_b]) });
    let reply = s
        .send(OWNER, Method::POST, "costs/batch", Some(&batch))
        .await;
    reply.assert(StatusCode::OK);
    assert_eq!(stands(&s, &plan).await, begin);

    // An edit by hand wins over an undo.
    let c = s.done(&plan, "2026-12-01", &json!({})).await;
    let now = s.plan(&plan["id"]).await;
    let moved = edit(&now, &json!({ "due_date": "2028-05-05" }));
    s.send(OWNER, Method::PUT, &path(&plan), Some(&moved))
        .await
        .assert(StatusCode::OK);
    s.send(OWNER, Method::DELETE, &cost_path(&c), None).await;
    assert_eq!(stands(&s, &plan).await.0, "2028-05-05");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn correcting_the_date_of_a_cost_corrects_what_comes_next(pool: PgPool) {
    let s = setup(pool).await;
    let plan = s.create(OWNER, "plans", &inspection()).await;
    let cost = s.done(&plan, "2026-12-02", &json!({})).await;
    assert_eq!(stands(&s, &plan).await.0, "2027-12-02");
    let correct = |version: i64, day: &str, note: &str| {
        json!({
            "version": version, "occurred_at": format!("{day}T18:00:00+01:00"),
            "category": "inspection", "amount": "100", "note": note
        })
    };
    let body = correct(1, "2026-11-02", "");
    let reply = s
        .send(OWNER, Method::PUT, &cost_path(&cost), Some(&body))
        .await;
    assert_eq!(reply.assert(StatusCode::OK).json["plan"]["id"], plan["id"]);
    let after = (json!("2027-11-02"), Value::Null, json!("2026-11-02"));
    assert_eq!(stands(&s, &plan).await, after);
    // Another field moves nothing, and an undo still leads to the beginning.
    let version = s.plan(&plan["id"]).await["version"].clone();
    let body = correct(2, "2026-11-02", "a note");
    s.send(OWNER, Method::PUT, &cost_path(&cost), Some(&body))
        .await;
    assert_eq!(s.plan(&plan["id"]).await["version"], version);
    s.send(OWNER, Method::DELETE, &cost_path(&cost), None).await;
    assert_eq!(
        stands(&s, &plan).await,
        (json!("2027-03-31"), Value::Null, Value::Null)
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_plan_that_does_not_repeat_ends(pool: PgPool) {
    let s = setup(pool).await;
    let once =
        json!({ "kind": "task", "category": "other", "title": "Recall", "due_date": "2027-02-01" });
    let plan = s.create(OWNER, "plans", &once).await;
    assert_eq!(plan["next_if_done_today"]["ends"], true);
    // Done without a cost.
    let cost = s
        .done(&plan, "2026-12-01", &json!({ "amount": null }))
        .await;
    assert_eq!(cost["amount"], Value::Null);
    let ended = s.plan(&plan["id"]).await;
    assert_eq!(
        (&ended["state"], &ended["due_date"]),
        (&json!("ended"), &Value::Null)
    );
    assert_eq!(ended["last_done_date"], "2026-12-01");
    let again = json!({
        "occurred_at": "2026-12-02T08:00:00Z", "category": "other", "amount": null,
        "completes": { "plan_id": plan["id"], "version": ended["version"] }
    });
    let reply = s.send(OWNER, Method::POST, "costs", Some(&again)).await;
    assert_eq!(reply.code(), "nothing_due");
    // Its title can be corrected; a new date opens it again.
    let body = edit(&ended, &json!({ "title": "Recall 1" }));
    let reply = s.send(OWNER, Method::PUT, &path(&plan), Some(&body)).await;
    assert_eq!(reply.assert(StatusCode::OK).json["state"], "ended");
    let body = edit(&reply.json, &json!({ "due_date": "2029-02-01" }));
    let reply = s.send(OWNER, Method::PUT, &path(&plan), Some(&body)).await;
    let reply = reply.assert(StatusCode::OK);
    assert_eq!(
        (&reply.json["state"], &reply.json["ended_at"]),
        (&json!("later"), &Value::Null)
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_edit_needs_the_version_and_a_deleted_plan_comes_back(pool: PgPool) {
    let s = setup(pool).await;
    let plan = s.create(OWNER, "plans", &inspection()).await;
    let body = edit(&plan, &json!({ "title": "New" }));
    let first = s.send(MEMBER, Method::PUT, &path(&plan), Some(&body)).await;
    assert_eq!(first.assert(StatusCode::OK).json["version"], 2);
    let second = s.send(OWNER, Method::PUT, &path(&plan), Some(&body)).await;
    assert_eq!(
        (second.status, second.code()),
        (StatusCode::CONFLICT, "version_conflict")
    );
    assert_eq!(second.json["current"], first.json);
    // The same again changes nothing.
    let same = edit(&first.json, &json!({}));
    let reply = s.send(OWNER, Method::PUT, &path(&plan), Some(&same)).await;
    assert_eq!(reply.json, first.json);

    let cost = s.done(&plan, "2026-12-01", &json!({})).await;
    s.send(MEMBER, Method::DELETE, &path(&plan), None)
        .await
        .assert(StatusCode::NO_CONTENT);
    for method in [Method::GET, Method::DELETE] {
        let reply = s.send(OWNER, method, &path(&plan), None).await;
        reply.assert(StatusCode::NOT_FOUND);
    }
    // The cost stays and leads nowhere.
    assert_eq!(s.get(OWNER, &cost_path(&cost)).await["plan"], Value::Null);
    let restore = format!("{}/restore", path(&plan));
    for _ in 0..2 {
        let reply = s.send(MEMBER, Method::POST, &restore, None).await;
        assert_eq!(reply.assert(StatusCode::OK).json["title"], "New");
    }
}

/// The 31st stays the 31st: an edit of something else must not make it the 28th for good.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_day_that_was_typed_survives_short_months(pool: PgPool) {
    let s = setup(pool).await;
    let monthly = json!({
        "kind": "task", "category": "finance", "due_date": "2027-01-31", "repeat_months": 1,
        "repeat_from": "schedule"
    });
    let plan = s.create(OWNER, "plans", &monthly).await;
    s.done(&plan, "2026-12-20", &json!({})).await;
    let february = s.plan(&plan["id"]).await;
    assert_eq!(february["due_date"], "2027-02-28");
    let body = edit(&february, &json!({ "title": "Loan" }));
    s.send(OWNER, Method::PUT, &path(&plan), Some(&body)).await;
    s.done(&plan, "2026-12-21", &json!({})).await;
    assert_eq!(stands(&s, &plan).await.0, "2027-03-31");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn how_plans_stand_and_in_which_order(pool: PgPool) {
    let s = setup(pool).await;
    let task = |title: &str, due: Value, km: Value| json!({ "kind": "task", "category": "service", "title": title, "due_date": due, "due_km": km });
    for body in [
        task("later", json!(day(200)), Value::Null),
        task("soon", json!(day(20)), Value::Null),
        task("overdue", json!(day(-1)), Value::Null),
        task("due", json!(day(0)), Value::Null),
        // 50 km a day, 10 500 today: in 10 days.
        task("by km", Value::Null, json!("11000")),
        task("passed", Value::Null, json!("10400")),
    ] {
        s.create(OWNER, "plans", &body).await;
    }
    assert_eq!(s.get(READER, "plans").await["odometer"], Value::Null);
    for (days, km) in [(-30, "9000"), (-10, "10000")] {
        let cost = json!({
            "occurred_at": day(days) + "T08:00:00Z", "category": "wash", "amount": null,
            "odometer_km": km
        });
        s.create(OWNER, "costs", &cost).await;
    }
    let found = s.get(READER, "plans").await;
    let states: Vec<(&str, &str)> = found["plans"]
        .as_array()
        .unwrap()
        .iter()
        .map(|plan| {
            (
                plan["title"].as_str().unwrap(),
                plan["state"].as_str().unwrap(),
            )
        })
        .collect();
    // "passed" is only estimated, so it is due and not overdue.
    let expected = [
        ("passed", "due"),
        ("overdue", "overdue"),
        ("due", "due"),
        ("by km", "soon"),
        ("soon", "soon"),
        ("later", "later"),
    ];
    assert_eq!(states, expected);
    assert_eq!(found["plans"][3]["estimated_due_date"], json!(day(10)));
    assert_eq!(
        found["odometer"],
        json!({ "last_km": "10000", "last_date": day(-10), "today_km": "10500", "estimated": true })
    );
    // A stop of a later day contradicts the last cost: its reading does not count any more.
    let stop = json!({
        "occurred_at": day(-5) + "T08:00:00Z", "odometer_km": "9500", "volume_l": "40",
        "price_entry": "total", "pump_total": "80"
    });
    s.create(OWNER, "fuel-stops", &stop).await;
    assert_eq!(s.get(OWNER, "plans").await["odometer"]["last_km"], "9500");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn putting_off_is_personal_and_ends_when_it_is_done(pool: PgPool) {
    let s = setup(pool).await;
    let plan = s.create(OWNER, "plans", &inspection()).await;
    let snooze = format!("{}/snooze", path(&plan));
    for (until, code) in [
        (day(0), "out_of_range"),
        (day(367), "out_of_range"),
        ("x".to_owned(), "invalid"),
    ] {
        let body = json!({ "until": until });
        let reply = s.send(READER, Method::PUT, &snooze, Some(&body)).await;
        assert_eq!(rejected(&reply), [("until".to_owned(), code.to_owned())]);
    }
    let body = json!({ "until": day(7) });
    let reply = s.send(READER, Method::PUT, &snooze, Some(&body)).await;
    assert_eq!(
        reply.assert(StatusCode::OK).json["snoozed_until"],
        json!(day(7))
    );
    assert_eq!(s.plan(&plan["id"]).await["snoozed_until"], Value::Null);
    s.done(&plan, "2026-12-01", &json!({})).await;
    let now = s.get(READER, &path(&plan)).await;
    assert_eq!(now["snoozed_until"], Value::Null);
    s.send(OWNER, Method::PUT, &snooze, Some(&body)).await;
    let reply = s.send(OWNER, Method::DELETE, &snooze, None).await;
    assert_eq!(
        reply.assert(StatusCode::OK).json["snoozed_until"],
        Value::Null
    );
}

/// As for costs: the switch stops new ones, the rest goes on.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn with_costs_off_there_are_no_new_plans(pool: PgPool) {
    let s = setup(pool).await;
    let plan = s.create(OWNER, "plans", &inspection()).await;
    s.run_sql("UPDATE instance_settings SET costs_enabled = false")
        .await;
    let reply = s
        .send(OWNER, Method::POST, "plans", Some(&inspection()))
        .await;
    assert_eq!(
        (reply.status, reply.code()),
        (StatusCode::FORBIDDEN, "costs_off")
    );
    let done = json!({
        "occurred_at": "2026-12-02T08:00:00Z", "category": "inspection", "amount": null,
        "completes": { "plan_id": plan["id"], "version": 1 }
    });
    let reply = s.send(OWNER, Method::POST, "costs", Some(&done)).await;
    assert_eq!(reply.code(), "costs_off");
    let body = edit(&plan, &json!({ "title": "Still here" }));
    s.send(OWNER, Method::PUT, &path(&plan), Some(&body))
        .await
        .assert(StatusCode::OK);
    assert_eq!(
        s.get(OWNER, "plans").await["plans"][0]["title"],
        "Still here"
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn there_is_a_limit_per_vehicle(pool: PgPool) {
    let s = setup(pool).await;
    s.run_sql(
        "INSERT INTO plans (vehicle_id, kind, category, due_date, due_day, repeat_from, deleted_at)
         SELECT v.id, 'task', 'other', '2027-01-01', 1, 'done', CASE WHEN n = 1 THEN now() END
         FROM vehicles v, generate_series(1, 500) n",
    )
    .await;
    let reply = s
        .send(OWNER, Method::POST, "plans", Some(&inspection()))
        .await;
    assert_eq!(
        (reply.status, reply.code()),
        (StatusCode::CONFLICT, "too_many_plans")
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_audit_log_names_fields_and_never_contents(pool: PgPool) {
    let s = setup(pool).await;
    let plan = s.create(OWNER, "plans", &contract()).await;
    let changes =
        json!({ "provider": "Secret other", "contract_number": "SECRET-2", "amount": "400" });
    let body = edit(&plan, &changes);
    s.send(OWNER, Method::PUT, &path(&plan), Some(&body)).await;
    let cost = s.done(&plan, "2026-12-01", &json!({})).await;
    s.send(OWNER, Method::DELETE, &cost_path(&cost), None).await;
    s.send(OWNER, Method::DELETE, &path(&plan), None).await;
    s.send(
        OWNER,
        Method::POST,
        &format!("{}/restore", path(&plan)),
        None,
    )
    .await;
    let entries: Vec<(String, Value)> = sqlx::query_as(
        "SELECT action, detail FROM audit_log WHERE target_type = 'plan' ORDER BY id",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap();
    let vehicle = s.vehicle;
    let entry = |action: &str, detail: Value| (action.to_owned(), detail);
    assert_eq!(
        entries,
        [
            entry("plan_created", json!({ "vehicle_id": vehicle })),
            entry(
                "plan_updated",
                json!({ "vehicle_id": vehicle, "fields": ["amount", "provider", "contract_number"] })
            ),
            entry(
                "plan_done",
                json!({ "vehicle_id": vehicle, "cost_id": cost["id"] })
            ),
            entry(
                "plan_updated",
                json!({ "vehicle_id": vehicle, "fields": ["completion"] })
            ),
            entry("plan_deleted", json!({ "vehicle_id": vehicle })),
            entry("plan_restored", json!({ "vehicle_id": vehicle })),
        ]
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn parts_are_a_filter_of_the_history(pool: PgPool) {
    let s = setup(pool).await;
    for (category, amount, warranty) in [
        ("part", "129.9", Value::Null),
        ("tyres", "520", json!("2028-10-28")),
        ("repair", "80", json!("2027-10-28")),
        ("wash", "12", Value::Null),
    ] {
        let cost = json!({
            "occurred_at": "2026-03-08T08:00:00Z", "category": category, "amount": amount,
            "warranty_until": warranty
        });
        s.create(OWNER, "costs", &cost).await;
    }
    let stop = json!({
        "occurred_at": "2026-03-09T08:00:00Z", "odometer_km": null, "volume_l": "40",
        "price_entry": "total", "pump_total": "80"
    });
    s.create(OWNER, "fuel-stops", &stop).await;
    let parts = s.get(READER, "history?kind=parts").await;
    assert_eq!(parts["entries"].as_array().unwrap().len(), 3);
    assert_eq!(parts["matching"]["total"], "729.90");
    assert_eq!(parts["matching"]["stop_count"], 0);
    let all = s.get(READER, "history?kind=costs").await;
    assert_eq!(all["entries"].as_array().unwrap().len(), 4);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_person_sets_time_zone_leads_and_the_switch_of_a_vehicle(pool: PgPool) {
    let s = setup(pool).await;
    let me = s.get(OWNER, "/me").await;
    assert_eq!(
        (&me["time_zone"], &me["lead_days"], &me["lead_km"]),
        (&Value::Null, &Value::Null, &Value::Null)
    );
    let set = json!({ "time_zone": "Europe/Vienna", "lead_days": 14, "lead_km": "500.5" });
    let me = s.send(OWNER, Method::PATCH, "/me", Some(&set)).await;
    me.assert(StatusCode::OK);
    for (key, value) in set.as_object().unwrap() {
        assert_eq!(&me.json[key], value);
    }
    let reset = json!({ "lead_days": null, "lead_km": null });
    let me = s.send(OWNER, Method::PATCH, "/me", Some(&reset)).await;
    assert_eq!(
        (&me.json["lead_days"], &me.json["lead_km"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(me.json["time_zone"], "Europe/Vienna");
    for (body, field, code) in [
        (json!({ "time_zone": "Mars/Base" }), "time_zone", "unknown"),
        (json!({ "lead_days": 367 }), "lead_days", "out_of_range"),
        (
            json!({ "lead_days": 5_000_000_000_i64 }),
            "lead_days",
            "out_of_range",
        ),
        (json!({ "lead_km": "-1" }), "lead_km", "out_of_range"),
    ] {
        let reply = s.send(OWNER, Method::PATCH, "/me", Some(&body)).await;
        assert_eq!(rejected(&reply), [(field.to_owned(), code.to_owned())]);
    }

    let vehicle = format!("/vehicles/{}", s.vehicle);
    for (who, before) in [(OWNER, true), (MEMBER, false), (READER, false)] {
        assert_eq!(s.get(who, &vehicle).await["reminders"], before);
        let body = json!({ "enabled": !before });
        let reply = s.send(who, Method::PUT, "reminders", Some(&body)).await;
        assert_eq!(reply.assert(StatusCode::OK).json, body);
        assert_eq!(s.get(who, "/vehicles").await[0]["reminders"], !before);
    }
}
