//! The hourly job and the inbox, with a clock that the test sets: every stage once, payments, contracts,
//! what happens after a crash or a missed day, and who may read what. All data is made up.

use crate::common;

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use gefuel::{
    config::FxProvider,
    db::{JobLock, try_job_lock},
    jobs::purge,
    rates::Rates,
    reminders::{self, Reminded},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

use common::{
    call,
    plans::{MEMBER, OWNER, PASSWORD, READER, Setup, setup},
};

fn at(text: &str) -> OffsetDateTime {
    OffsetDateTime::parse(text, &Rfc3339).unwrap()
}

/// One run at ten in the morning (UTC) of this day, or at this instant.
async fn run(s: &Setup, when: &str) -> Reminded {
    let now = if when.len() == 10 {
        at(&format!("{when}T10:00:00Z"))
    } else {
        at(when)
    };
    let rates = Arc::new(Rates::new(FxProvider::None));
    let done = reminders::run(&s.pool, &rates, now).await.unwrap();
    done.expect("no other run is at it")
}

fn told(reminders: u64) -> Reminded {
    Reminded {
        reminders,
        ..Reminded::default()
    }
}

fn paid(payments: u64) -> Reminded {
    Reminded {
        payments,
        ..Reminded::default()
    }
}

/// (kind, stage, due date, unread) of the inbox, the newest first.
async fn inbox(s: &Setup, who: usize) -> Vec<(String, String, String, bool)> {
    let found = s.get(who, "/inbox").await;
    let text = |value: &Value| value.as_str().unwrap_or("-").to_owned();
    let entries: Vec<_> = found["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            (
                text(&entry["kind"]),
                text(&entry["stage"]),
                text(&entry["due_date"]),
                entry["unread"].as_bool().unwrap(),
            )
        })
        .collect();
    let unread = entries.iter().filter(|entry| entry.3).count();
    assert_eq!(found["unread"], unread, "the list and the count agree");
    assert_eq!(s.get(who, "/inbox/count").await["unread"], unread);
    entries
}

fn entry(kind: &str, stage: &str, date: &str, unread: bool) -> (String, String, String, bool) {
    (kind.to_owned(), stage.to_owned(), date.to_owned(), unread)
}

async fn see(s: &Setup, who: usize, entries: &Value) -> Value {
    let named: Value = entries
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| json!({ "id": entry["id"], "version": entry["version"] }))
        .collect();
    let body = json!({ "entries": named });
    let reply = s.send(who, Method::POST, "/inbox/seen", Some(&body)).await;
    reply.assert(StatusCode::OK);
    reply.json
}

/// An inspection due on 2028-03-31, typed long before.
async fn inspection(s: &Setup) -> Value {
    let body = json!({
        "kind": "task", "category": "inspection", "title": "Inspection", "due_date": "2028-03-31",
        "repeat_months": 24
    });
    s.create(OWNER, "plans", &body).await
}

/// The server's clock is finer than the database's: the offset is still whole.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_payment_has_the_offset_of_its_owner(pool: PgPool) {
    let s = setup(pool).await;
    s.create(OWNER, "plans", &loan()).await;
    s.run_sql("UPDATE users SET time_zone = 'Europe/Zurich'")
        .await;
    assert_eq!(run(&s, "2027-01-31T14:00:00.000000300Z").await.payments, 1);
    let offset = "SELECT utc_offset_minutes::bigint FROM costs";
    assert_eq!(s.number(offset).await, 60);
    // West of UTC, a moment after midnight there.
    s.run_sql("UPDATE users SET time_zone = 'America/New_York'")
        .await;
    assert_eq!(run(&s, "2027-02-28T05:00:00.000000300Z").await.payments, 1);
    assert_eq!(
        s.number("SELECT min(utc_offset_minutes)::bigint FROM costs")
            .await,
        -300
    );
}

/// A payment the app enters, on the 31st of each month from 2027-01-31 on.
fn loan() -> Value {
    json!({
        "kind": "task", "category": "finance", "title": "Loan", "due_date": "2027-01-31",
        "repeat_months": 1, "amount": "200", "auto_log": true
    })
}

async fn payments(s: &Setup) -> Vec<String> {
    sqlx::query_scalar("SELECT local_date::text FROM costs ORDER BY local_date")
        .fetch_all(&s.pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn each_stage_is_told_once_in_one_entry(pool: PgPool) {
    let s = setup(pool).await;
    inspection(&s).await;
    assert_eq!(run(&s, "2028-02-29").await, told(0));
    for (day, stage) in [
        ("2028-03-01", "early"),
        ("2028-03-31", "due"),
        ("2028-04-07", "overdue"),
    ] {
        assert_eq!(run(&s, day).await, told(1), "{day}");
        assert_eq!(run(&s, day).await, told(0), "{day} again");
        // One entry, unread again.
        assert_eq!(
            inbox(&s, OWNER).await,
            [entry("plan_due", stage, "2028-03-31", true)]
        );
        let entries = s.get(OWNER, "/inbox").await["entries"].clone();
        assert_eq!(see(&s, OWNER, &entries).await["unread"], 0);
        assert_eq!(
            inbox(&s, OWNER).await,
            [entry("plan_due", stage, "2028-03-31", false)]
        );
    }
    assert_eq!(run(&s, "2029-04-07").await, told(0));
    let found = &s.get(OWNER, "/inbox").await["entries"][0];
    assert_eq!(found["plan"]["title"], "Inspection");
    assert_eq!(
        (&found["subject"], &found["version"]),
        (&json!("due"), &json!(3))
    );
    assert_eq!(
        found["vehicle"],
        json!({ "id": s.vehicle, "name": "Vehicle" })
    );
}

/// The app stood still over two stages: the one that counts now is told, and none that is behind it.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_missed_time_is_caught_up(pool: PgPool) {
    let s = setup(pool).await;
    inspection(&s).await;
    assert_eq!(run(&s, "2028-05-20").await, told(1));
    assert_eq!(
        inbox(&s, OWNER).await,
        [entry("plan_due", "overdue", "2028-03-31", true)]
    );
    // A clock set back tells nothing older.
    assert_eq!(run(&s, "2028-03-31").await, told(0));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn everyone_is_told_on_their_own_day_between_nine_and_eight(pool: PgPool) {
    let s = setup(pool).await;
    inspection(&s).await;
    s.run_sql(
        "INSERT INTO vehicle_notifications (vehicle_id, user_id, enabled)
         SELECT vehicle_id, user_id, true FROM vehicle_members",
    )
    .await;
    // UTC+14, UTC-11, and one this server does not know: UTC.
    s.run_sql(
        "UPDATE users SET time_zone = CASE username WHEN 'owner' THEN 'Pacific/Kiritimati'
             WHEN 'member' THEN 'Pacific/Pago_Pago' ELSE 'Gone/Zone' END",
    )
    .await;
    // The owner's 1 March, 08:59, 09:00.
    assert_eq!(run(&s, "2028-02-29T18:59:00Z").await, told(0));
    assert_eq!(run(&s, "2028-02-29T19:00:00Z").await, told(1));
    assert_eq!(inbox(&s, OWNER).await.len(), 1);
    // The reader's: 09:00 to before 20:00.
    assert_eq!(run(&s, "2028-03-01T08:59:00Z").await, told(0));
    assert_eq!(
        run(&s, "2028-03-01T20:00:00Z").await,
        told(1),
        "the member's 09:00"
    );
    assert_eq!(
        (inbox(&s, MEMBER).await.len(), inbox(&s, READER).await.len()),
        (1, 0)
    );
    assert_eq!(run(&s, "2028-03-02T09:00:00Z").await, told(1));
    assert_eq!(inbox(&s, READER).await.len(), 1);
}

/// What had passed for more than two days when it was typed is not told; the next stage is.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn typing_in_old_plans_starts_no_burst(pool: PgPool) {
    let s = setup(pool).await;
    for due in ["2028-03-20", "2028-03-31", "2028-01-01", "2028-04-28"] {
        let body = json!({ "kind": "task", "category": "service", "due_date": due });
        s.create(OWNER, "plans", &body).await;
    }
    s.run_sql("UPDATE plans SET dates_set_at = '2028-03-31T08:00Z'")
        .await;
    // Early since 2028-03-29 and due since today are fresh enough; the other two are old.
    assert_eq!(run(&s, "2028-03-31").await, told(2));
    let mut found = inbox(&s, OWNER).await;
    found.sort_by(|a, b| a.2.cmp(&b.2));
    let expected = [
        entry("plan_due", "due", "2028-03-31", true),
        entry("plan_due", "early", "2028-04-28", true),
    ];
    assert_eq!(found, expected);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn putting_off_holds_everything_and_then_tells_once(pool: PgPool) {
    let s = setup(pool).await;
    let plan = inspection(&s).await;
    assert_eq!(run(&s, "2028-03-01").await, told(1));
    // Through the API it could only be a day within a year from now.
    s.run_sql(
        "INSERT INTO plan_snoozes SELECT p.id, v.owner_id, '2028-04-02' FROM plans p, vehicles v",
    )
    .await;
    s.run_sql("DELETE FROM reminders_sent").await;
    assert_eq!(run(&s, "2028-04-01").await, told(0));
    assert_eq!(run(&s, "2028-04-02").await, told(1));
    assert_eq!(run(&s, "2028-04-03").await, told(0));
    assert_eq!(
        inbox(&s, OWNER).await,
        [entry("plan_due", "due", "2028-03-31", true)]
    );
    // The API forgets what was told, as assumed above.
    let until = (OffsetDateTime::now_utc().date() + time::Duration::days(7)).to_string();
    let path = format!("plans/{}/snooze", plan["id"].as_str().unwrap());
    let body = json!({ "until": until });
    s.send(OWNER, Method::PUT, &path, Some(&body)).await;
    assert_eq!(s.number("SELECT count(*) FROM reminders_sent").await, 0);
}

/// Who is told: the switch of the vehicle, a plan for the owner only, hidden costs, a disabled account.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn who_is_told_what(pool: PgPool) {
    let s = setup(pool).await;
    inspection(&s).await;
    let mut hidden = loan();
    hidden["owner_only"] = json!(true);
    s.create(OWNER, "plans", &hidden).await;
    let contract = json!({
        "kind": "contract", "category": "insurance", "provider": "Secret", "term_end": "2028-06-30",
        "notice_months": 3
    });
    s.create(OWNER, "plans", &contract).await;
    for who in [MEMBER, READER] {
        let body = json!({ "enabled": true });
        s.send(who, Method::PUT, "reminders", Some(&body)).await;
    }
    s.run_sql("UPDATE plans SET due_date = '2028-02-29' WHERE auto_log")
        .await;
    s.run_sql("UPDATE users SET costs_hidden = true WHERE username = 'reader'")
        .await;
    let done = run(&s, "2028-03-20").await;
    assert_eq!((done.reminders, done.payments), (3, 1));
    assert_eq!(inbox(&s, OWNER).await.len(), 3);
    assert_eq!(
        inbox(&s, MEMBER).await,
        [entry("plan_due", "early", "2028-03-31", true)]
    );
    assert_eq!(inbox(&s, READER).await.len(), 0);

    // Not hidden any more, and an account that is disabled.
    s.run_sql("UPDATE users SET costs_hidden = false").await;
    s.run_sql("UPDATE users SET disabled_at = now() WHERE username = 'owner'")
        .await;
    let done = run(&s, "2028-03-31").await;
    assert_eq!((done.reminders, done.payments), (2, 1));
    assert_eq!(
        inbox(&s, READER).await,
        [entry("plan_due", "due", "2028-03-31", true)]
    );
}

/// Rights are checked when an entry is read, in the list and in the count.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_entry_is_read_with_the_rights_of_the_moment(pool: PgPool) {
    let s = setup(pool).await;
    let plan = inspection(&s).await;
    let mut shared = loan();
    shared["owner_only"] = json!(false);
    s.create(OWNER, "plans", &shared).await;
    let body = json!({ "enabled": true });
    s.send(MEMBER, Method::PUT, "reminders", Some(&body)).await;
    run(&s, "2027-01-31").await;
    run(&s, "2028-03-31").await;
    let before = inbox(&s, MEMBER).await;
    assert!(before.len() > 2);
    // The mark set in the database, without the clean-up of the API: the view alone holds.
    s.run_sql("UPDATE plans SET owner_only = true").await;
    assert_eq!(inbox(&s, MEMBER).await, []);
    s.run_sql("UPDATE plans SET owner_only = false").await;
    assert_eq!(inbox(&s, MEMBER).await, before);
    s.run_sql("DELETE FROM vehicle_members WHERE role = 'member'")
        .await;
    assert_eq!(inbox(&s, MEMBER).await, []);

    // A deleted plan and a deleted cost are gone for the owner, too; back, the plan is not unread.
    let path = format!("plans/{}", plan["id"].as_str().unwrap());
    let about = |entries: Vec<(String, String, String, bool)>| {
        entries
            .into_iter()
            .filter(|one| one.0 == "plan_due")
            .collect::<Vec<_>>()
    };
    s.send(OWNER, Method::DELETE, &path, None).await;
    assert_eq!(about(inbox(&s, OWNER).await), []);
    s.send(OWNER, Method::POST, &format!("{path}/restore"), None)
        .await;
    assert_eq!(
        about(inbox(&s, OWNER).await),
        [entry("plan_due", "due", "2028-03-31", false)]
    );
    s.run_sql("UPDATE costs SET deleted_at = now()").await;
    assert_eq!(inbox(&s, OWNER).await.len(), 1);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn making_a_plan_the_owners_takes_it_from_the_others(pool: PgPool) {
    let s = setup(pool).await;
    let plan = inspection(&s).await;
    let body = json!({ "enabled": true });
    s.send(MEMBER, Method::PUT, "reminders", Some(&body)).await;
    run(&s, "2028-03-31").await;
    let body = json!({
        "version": 1, "category": "inspection", "due_date": "2028-03-31", "owner_only": true
    });
    let path = format!("plans/{}", plan["id"].as_str().unwrap());
    let reply = s.send(OWNER, Method::PUT, &path, Some(&body)).await;
    reply.assert(StatusCode::OK);
    // For good, also in the table.
    let left: Vec<Uuid> = sqlx::query_scalar("SELECT user_id FROM inbox_entries")
        .fetch_all(&s.pool)
        .await
        .unwrap();
    assert_eq!(left, [s.owner]);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn done_resolves_the_entries_of_everyone(pool: PgPool) {
    let s = setup(pool).await;
    let plan = inspection(&s).await;
    let body = json!({ "enabled": true });
    s.send(MEMBER, Method::PUT, "reminders", Some(&body)).await;
    run(&s, "2028-03-31").await;
    let resolved = async |who: usize| {
        let found = s.get(who, "/inbox").await;
        let one = &found["entries"][0];
        (!one["resolved_at"].is_null(), found["unread"].clone())
    };
    assert_eq!(resolved(MEMBER).await, (false, json!(1)));
    let cost = s.done(&plan, "2026-12-01", &json!({})).await;
    assert_eq!(resolved(OWNER).await, (true, json!(0)));
    assert_eq!(resolved(MEMBER).await, (true, json!(0)));
    // Undone it is open again, but not unread, and the same stage is not told again.
    let path = format!("costs/{}", cost["id"].as_str().unwrap());
    s.send(OWNER, Method::DELETE, &path, None).await;
    assert_eq!(resolved(MEMBER).await, (false, json!(0)));
    assert_eq!(run(&s, "2028-03-31").await, told(0));
    // Moved by hand the old day is forgotten, and the new one is told.
    let now = s.plan(&plan["id"]).await;
    let body =
        json!({ "version": now["version"], "category": "inspection", "due_date": "2028-05-31" });
    let path = format!("plans/{}", plan["id"].as_str().unwrap());
    s.send(OWNER, Method::PUT, &path, Some(&body)).await;
    assert_eq!(inbox(&s, OWNER).await, []);
    assert_eq!(run(&s, "2028-05-31").await, told(2));
}

/// A date corrected by mistake and set back: people are told, as if nothing had been.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_date_set_back_is_told_again(pool: PgPool) {
    let s = setup(pool).await;
    let plan = inspection(&s).await;
    assert_eq!(run(&s, "2028-03-31").await, told(1));
    let path = format!("plans/{}", plan["id"].as_str().unwrap());
    for (version, due) in [(1, "2028-09-30"), (2, "2028-03-31")] {
        let body = json!({ "version": version, "category": "inspection", "due_date": due });
        let reply = s.send(OWNER, Method::PUT, &path, Some(&body)).await;
        reply.assert(StatusCode::OK);
        assert_eq!(inbox(&s, OWNER).await, []);
    }
    assert_eq!(run(&s, "2028-03-31").await, told(1));
    assert_eq!(run(&s, "2028-03-31").await, told(0));
}

/// Something new since the list was read stays unread, and nobody marks what is someone else's.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn seen_is_only_what_was_shown(pool: PgPool) {
    let s = setup(pool).await;
    inspection(&s).await;
    run(&s, "2028-03-01").await;
    let shown = s.get(OWNER, "/inbox").await["entries"].clone();
    see(&s, MEMBER, &shown).await;
    assert_eq!(s.get(OWNER, "/inbox/count").await["unread"], 1);
    run(&s, "2028-03-31").await;
    assert_eq!(see(&s, OWNER, &shown).await["unread"], 1);
    let shown = s.get(OWNER, "/inbox").await["entries"].clone();
    assert_eq!(see(&s, OWNER, &shown).await["unread"], 0);
    let empty = json!({ "entries": [] });
    let reply = s
        .send(OWNER, Method::POST, "/inbox/seen", Some(&empty))
        .await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn payments_are_entered_on_their_day_and_once(pool: PgPool) {
    let s = setup(pool).await;
    let plan = s.create(OWNER, "plans", &loan()).await;
    assert_eq!(run(&s, "2027-01-30").await, paid(0));
    // The day begins where the owner is, at any hour.
    s.run_sql("UPDATE users SET time_zone = 'Pacific/Kiritimati' WHERE username = 'owner'")
        .await;
    assert_eq!(run(&s, "2027-01-30T10:00:00Z").await, paid(1));
    assert_eq!(run(&s, "2027-01-30T11:00:00Z").await, paid(0));
    // Three months without a run.
    assert_eq!(run(&s, "2027-05-02").await, paid(3));
    assert_eq!(run(&s, "2027-05-02").await, paid(0));
    let days = ["2027-01-31", "2027-02-28", "2027-03-31", "2027-04-30"];
    assert_eq!(payments(&s).await, days);
    let now = s.plan(&plan["id"]).await;
    assert_eq!(
        (&now["due_date"], &now["state"]),
        (&json!("2027-05-31"), &json!("later"))
    );

    // An ordinary cost, marked, with one line each in the inbox.
    let history = s.get(READER, "history").await;
    let cost = &history["entries"][0]["cost"];
    assert_eq!(
        (
            &cost["title"],
            &cost["amount"],
            &cost["category"],
            &cost["automatic"]
        ),
        (
            &json!("Loan"),
            &json!("200.00"),
            &json!("finance"),
            &json!(true)
        )
    );
    assert_eq!(cost["plan"]["id"], plan["id"]);
    let found = inbox(&s, OWNER).await;
    assert_eq!(found.len(), 4);
    assert!(found.iter().all(|one| one.0 == "cost_logged"));
    let first = &s.get(OWNER, "/inbox").await["entries"][0];
    assert_eq!(first["cost"]["amount"], "200.00");

    // Deleted it stays deleted: the plan does not move back, and it is not written again.
    let path = format!("costs/{}", cost["id"].as_str().unwrap());
    s.send(OWNER, Method::DELETE, &path, None).await;
    assert_eq!(s.plan(&plan["id"]).await["due_date"], "2027-05-31");
    // Not even when someone sets the date back.
    s.run_sql("UPDATE plans SET due_date = '2027-04-30', due_day = 31")
        .await;
    assert_eq!(run(&s, "2027-05-02").await, paid(0));
    assert_eq!(s.plan(&plan["id"]).await["due_date"], "2027-05-31");
    assert_eq!(s.number("SELECT count(*) FROM costs").await, 4);
}

/// Everyone sees the cost of a plan for the owner only, so it says nothing of the plan.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_payment_of_a_hidden_plan_tells_nothing(pool: PgPool) {
    let s = setup(pool).await;
    let body = json!({
        "kind": "contract", "category": "insurance", "title": "Secret title", "due_date": "2027-01-31",
        "repeat_months": 1, "amount": "39", "auto_log": true, "provider": "Secret provider"
    });
    s.create(OWNER, "plans", &body).await;
    assert_eq!(run(&s, "2027-01-31").await, paid(1));
    let reply = s.send(MEMBER, Method::GET, "history", None).await;
    let cost = &reply.json["entries"][0]["cost"];
    assert_eq!(
        (&cost["automatic"], &cost["plan"]),
        (&json!(false), &Value::Null)
    );
    assert!(
        !String::from_utf8(reply.body.clone())
            .unwrap()
            .contains("Secret")
    );
    let mine = s.get(OWNER, "history").await;
    let cost = &mine["entries"][0]["cost"];
    assert_eq!(
        (&cost["automatic"], &cost["plan"]["title"]),
        (&json!(true), &json!("Secret title"))
    );
    // Also not in the log of the admins.
    let secret = "SELECT count(*) FROM audit_log WHERE detail::text LIKE '%Secret%'";
    assert_eq!(s.number(secret).await, 0);
}

/// Breaks off between the mark, the payment and the entry: nothing of it is stored, and the next run does
/// all of it once.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_crash_in_between_loses_and_doubles_nothing(pool: PgPool) {
    let s = setup(pool).await;
    inspection(&s).await;
    s.create(OWNER, "plans", &loan()).await;
    s.run_sql("UPDATE plans SET due_date = '2028-03-31' WHERE auto_log")
        .await;
    s.run_sql(
        "CREATE FUNCTION crash() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN RAISE EXCEPTION 'crash'; END $$",
    )
    .await;
    for trigger in [
        "CREATE TRIGGER crash BEFORE INSERT ON inbox_entries FOR EACH ROW
             WHEN (NEW.kind = 'plan_due') EXECUTE FUNCTION crash()",
        "CREATE TRIGGER crash BEFORE INSERT ON plan_completions FOR EACH ROW EXECUTE FUNCTION crash()",
    ] {
        s.run_sql(trigger).await;
        let done = run(&s, "2028-03-31").await;
        let failed = Reminded {
            failed: 1,
            ..Reminded::default()
        };
        assert_eq!(done, failed);
        let left =
            "SELECT (SELECT count(*) FROM reminders_sent) + (SELECT count(*) FROM inbox_entries)
                         + (SELECT count(*) FROM costs) + (SELECT count(*) FROM plan_completions)";
        assert_eq!(s.number(left).await, 0);
        s.run_sql("DROP TRIGGER IF EXISTS crash ON inbox_entries")
            .await;
        s.run_sql("DROP TRIGGER IF EXISTS crash ON plan_completions")
            .await;
    }
    let done = run(&s, "2028-03-31").await;
    assert_eq!((done.reminders, done.payments, done.failed), (1, 1, 0));
    assert_eq!(inbox(&s, OWNER).await.len(), 2);
}

/// Several instances of the app at the same moment.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn two_instances_at_once_do_it_once(pool: PgPool) {
    let s = setup(pool).await;
    inspection(&s).await;
    s.create(OWNER, "plans", &loan()).await;
    s.run_sql("UPDATE plans SET due_date = '2028-03-31' WHERE auto_log")
        .await;
    let mut runs = tokio::task::JoinSet::new();
    for _ in 0..4 {
        let pool = s.pool.clone();
        runs.spawn(async move {
            let rates = Arc::new(Rates::new(FxProvider::None));
            reminders::run(&pool, &rates, at("2028-03-31T10:00:00Z"))
                .await
                .unwrap()
        });
    }
    let done: Vec<Reminded> = runs.join_all().await.into_iter().flatten().collect();
    assert_eq!(done.iter().map(|one| one.reminders).sum::<u64>(), 1);
    assert_eq!(done.iter().map(|one| one.payments).sum::<u64>(), 1);
    assert_eq!(payments(&s).await, ["2028-03-31"]);
    assert_eq!(inbox(&s, OWNER).await.len(), 2);
}

/// Without a rate the payment waits; once it is late people are told, and nothing is made up.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_payment_without_an_exchange_rate_waits(pool: PgPool) {
    let s = setup(pool).await;
    let mut body = loan();
    body["currency"] = json!("EUR");
    let plan = s.create(OWNER, "plans", &body).await;
    assert_eq!(run(&s, "2027-02-01").await, Reminded::default());
    assert_eq!(run(&s, "2027-02-02").await, told(1));
    assert_eq!(
        inbox(&s, OWNER).await,
        [entry("plan_due", "due", "2027-01-31", true)]
    );
    assert_eq!(s.plan(&plan["id"]).await["due_date"], "2027-01-31");
    // By hand with a typed rate it goes on.
    let cost = json!({ "amount": "200", "currency": "EUR", "fx_rate": "0.95" });
    s.done(&plan, "2026-12-01", &cost).await;
    assert_eq!(s.plan(&plan["id"]).await["due_date"], "2027-02-28");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn contracts_tell_their_deadline_then_renew_or_end(pool: PgPool) {
    let s = setup(pool).await;
    let contract = |renew: Value| {
        json!({
            "kind": "contract", "category": "insurance", "term_end": "2027-12-31", "notice_months": 3,
            "renew_months": renew
        })
    };
    let renews = s.create(OWNER, "plans", &contract(json!(12))).await;
    // Deadline 2027-09-30: 60 and 14 days before, nothing after it.
    for (day, count) in [
        ("2027-07-31", 0),
        ("2027-08-01", 1),
        ("2027-09-16", 1),
        ("2027-09-30", 0),
        ("2027-10-01", 0),
    ] {
        assert_eq!(run(&s, day).await, told(count), "{day}");
    }
    assert_eq!(
        inbox(&s, OWNER).await,
        [entry("plan_due", "due", "2027-09-30", true)]
    );
    let ends = s.create(OWNER, "plans", &contract(Value::Null)).await;
    // Paid until its end, not after it.
    let mut paying = contract(Value::Null);
    for (key, value) in loan().as_object().unwrap() {
        if key != "kind" {
            paying[key] = value.clone();
        }
    }
    s.create(OWNER, "plans", &paying).await;
    s.run_sql("UPDATE plans SET due_date = '2027-11-30' WHERE auto_log")
        .await;
    assert_eq!(run(&s, "2027-12-31").await.contracts, 0);
    let done = run(&s, "2028-02-01").await;
    assert_eq!((done.contracts, done.payments), (3, 0));
    assert_eq!(payments(&s).await, ["2027-11-30", "2027-12-31"]);
    let now = s.plan(&renews["id"]).await;
    assert_eq!(
        (&now["term_end"], &now["notice_deadline"]),
        (&json!("2028-12-31"), &json!("2028-09-30"))
    );
    assert_eq!(s.plan(&ends["id"]).await["state"], "ended");
    // The new term has its own deadline.
    assert_eq!(run(&s, "2028-08-01").await, told(1));
}

/// A payment nobody has ticked off keeps a contract open after its end; the deadline is settled.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_contract_ends_only_when_it_is_paid(pool: PgPool) {
    let s = setup(pool).await;
    let body = json!({
        "kind": "contract", "category": "insurance", "term_end": "2027-12-31", "notice_months": 3,
        "due_date": "2027-12-01", "repeat_months": 12, "repeat_from": "schedule"
    });
    let plan = s.create(OWNER, "plans", &body).await;
    run(&s, "2027-09-20").await;
    assert_eq!(run(&s, "2028-01-10").await.contracts, 0);
    let notice =
        "SELECT count(*) FROM inbox_entries WHERE subject = 'notice' AND resolved_at IS NOT NULL
                  AND read_at IS NOT NULL";
    assert_eq!(s.number(notice).await, 1);
    let open = s.plan(&plan["id"]).await;
    assert_eq!(
        (&open["ended_at"], &open["due_date"]),
        (&Value::Null, &json!("2027-12-01"))
    );
    s.done(&open, "2026-12-01", &json!({})).await;
    assert_eq!(run(&s, "2028-01-11").await.contracts, 1);
    assert_eq!(s.plan(&plan["id"]).await["state"], "ended");
}

/// Putting off a payment does not hide a notice deadline that is over by then; a short delay does.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn putting_off_does_not_hide_a_notice_deadline(pool: PgPool) {
    let s = setup(pool).await;
    let body = json!({
        "kind": "contract", "category": "insurance", "term_end": "2027-12-31", "notice_months": 3
    });
    s.create(OWNER, "plans", &body).await;
    let until = async |day: &'static str| {
        s.run_sql("DELETE FROM plan_snoozes").await;
        sqlx::query(
            "INSERT INTO plan_snoozes SELECT p.id, v.owner_id, $1::date FROM plans p, vehicles v",
        )
        .bind(at(&format!("{day}T00:00:00Z")).date())
        .execute(&s.pool)
        .await
        .unwrap();
    };
    until("2027-08-10").await;
    assert_eq!(run(&s, "2027-08-05").await, told(0));
    until("2027-12-01").await;
    assert_eq!(run(&s, "2027-08-05").await, told(1));
    assert_eq!(run(&s, "2027-09-16").await, told(1));
    assert_eq!(run(&s, "2027-09-17").await, told(0));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_plan_by_the_odometer_is_told_by_estimate(pool: PgPool) {
    let s = setup(pool).await;
    let body = json!({ "kind": "task", "category": "service", "due_km": "13000" });
    s.create(OWNER, "plans", &body).await;
    // 50 km a day: 11 000 on 21 March.
    s.run_sql(
        "INSERT INTO costs (vehicle_id, occurred_at, local_date, utc_offset_minutes, category, odometer_km)
         SELECT v.id, r.day + time '08:00' AT TIME ZONE 'UTC', r.day, 0, 'wash', r.km
         FROM vehicles v, (VALUES (date '2028-03-01', 10000), (date '2028-03-21', 11000)) r(day, km)",
    )
    .await;
    assert_eq!(run(&s, "2028-04-09").await, told(0));
    assert_eq!(run(&s, "2028-04-10").await, told(1));
    assert_eq!(run(&s, "2028-04-30").await, told(1));
    // However long ago: an estimate is never overdue.
    assert_eq!(run(&s, "2028-06-10").await, told(0));
    let found = &s.get(OWNER, "/inbox").await["entries"][0];
    assert_eq!(
        (&found["stage"], &found["due_km"]),
        (&json!("due"), &json!("13000"))
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn nothing_happens_while_costs_are_off(pool: PgPool) {
    let s = setup(pool).await;
    s.create(OWNER, "plans", &loan()).await;
    s.run_sql("UPDATE instance_settings SET costs_enabled = false")
        .await;
    // The run has let go of the job's lock when it is done: the next one is not turned away.
    let mut other = s.pool.acquire().await.unwrap();
    for _ in 0..20 {
        assert_eq!(run(&s, "2027-02-10").await, Reminded::default());
        // Without a transaction: asked at once, and given back with the answer.
        let free = try_job_lock(&mut other, JobLock::Reminders).await.unwrap();
        assert!(free, "the run is done and still has the lock");
    }
    drop(other);
    s.run_sql("UPDATE instance_settings SET costs_enabled = true")
        .await;
    assert_eq!(run(&s, "2027-02-28").await, paid(2));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn sharing_is_told_to_the_person_it_happened_to(pool: PgPool) {
    let s = setup(pool).await;
    s.run_sql("UPDATE instance_settings SET share_from_list = true, share_by_link = true")
        .await;
    let friend = common::create_user(&s.pool, "friend", PASSWORD, common::NewUser::default()).await;
    let friends = common::login(&s.app, "friend", PASSWORD).await;
    let read = async |token: &str| {
        let reply = common::get_as("/api/v1/inbox", token).send(&s.app).await;
        let entries = reply.json["entries"].as_array().unwrap().clone();
        entries
            .iter()
            .map(|one| {
                json!([
                    one["kind"],
                    one["person"],
                    one["role"],
                    one["vehicle"]["name"],
                    one["unread"]
                ])
            })
            .collect::<Vec<_>>()
    };
    let add = json!({ "user_id": friend, "role": "member" });
    s.send(OWNER, Method::POST, "members", Some(&add))
        .await
        .assert(StatusCode::CREATED);
    assert_eq!(
        read(&friends).await,
        [json!([
            "access_granted",
            "owner",
            "member",
            "Vehicle",
            true
        ])]
    );
    // Back and forth is one line.
    let member = format!("members/{friend}");
    for role in ["read_only", "member", "read_only"] {
        let body = json!({ "role": role });
        s.send(OWNER, Method::PUT, &member, Some(&body)).await;
    }
    let found = read(&friends).await;
    assert_eq!(found.len(), 2);
    assert_eq!(
        found[0],
        json!(["access_changed", "owner", "read_only", "Vehicle", true])
    );
    // Taken away: one entry is left, with the name and nothing that leads there.
    s.send(OWNER, Method::DELETE, &member, None).await;
    assert_eq!(
        read(&friends).await,
        [json!(["access_removed", null, null, "Vehicle", true])]
    );
    let reply = common::get_as("/api/v1/inbox", &friends).send(&s.app).await;
    assert!(!reply.json.to_string().contains(&s.vehicle.to_string()));

    // Through a link the owner is told, and when someone leaves; not whoever did it.
    let invited = s
        .create(OWNER, "invitations", &json!({ "role": "member" }))
        .await;
    let token = invited["link"]
        .as_str()
        .unwrap()
        .split_once('#')
        .unwrap()
        .1
        .to_owned();
    let reply = call(Method::POST, "/api/v1/invitations/join")
        .token(&friends)
        .json(&json!({ "token": token }))
        .send(&s.app)
        .await;
    reply.assert(StatusCode::OK);
    assert_eq!(read(&friends).await.len(), 1);
    let owners = &s.tokens[OWNER];
    assert_eq!(
        read(owners).await,
        [json!([
            "member_joined",
            "friend",
            "member",
            "Vehicle",
            true
        ])]
    );
    s.send(MEMBER, Method::POST, "leave", None)
        .await
        .assert(StatusCode::NO_CONTENT);
    assert_eq!(
        read(owners).await[0],
        json!(["member_left", "member", null, "Vehicle", true])
    );
    assert_eq!(read(&s.tokens[MEMBER]).await, [] as [Value; 0]);

    // Handed over: the new owner is told; entries about members and hidden plans are the owner's.
    let hidden = json!({
        "kind": "contract", "category": "insurance", "term_end": "2028-06-30", "notice_months": 3
    });
    s.create(OWNER, "plans", &hidden).await;
    assert_eq!(run(&s, "2028-03-20").await, told(1));
    assert_eq!(read(owners).await.len(), 3);
    let to = json!({ "user_id": friend });
    s.send(OWNER, Method::POST, "transfer", Some(&to))
        .await
        .assert(StatusCode::OK);
    assert_eq!(read(owners).await, [] as [Value; 0]);
    assert_eq!(
        read(&friends).await[0],
        json!(["ownership_received", "owner", null, "Vehicle", true])
    );

    // Deleted: whoever saw it is told.
    let path = format!("/api/v1/vehicles/{}", s.vehicle);
    let reply = call(Method::DELETE, &path)
        .token(&friends)
        .send(&s.app)
        .await;
    reply.assert(StatusCode::NO_CONTENT);
    assert_eq!(
        read(owners).await,
        [json!(["access_removed", null, null, "Vehicle", true])]
    );
    assert_eq!(read(&s.tokens[READER]).await.len(), 1);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn old_entries_go_and_so_do_too_many(pool: PgPool) {
    let s = setup(pool).await;
    s.run_sql(
        "INSERT INTO inbox_entries (user_id, kind, vehicle_name, created_at, updated_at)
         SELECT u.id, 'access_removed', n::text, now(), now() - make_interval(hours => n)
         FROM users u, generate_series(1, 203) n WHERE u.username = 'owner'
         UNION ALL
         SELECT u.id, 'access_removed', 'old', now(), now() - interval '2161 hours'
         FROM users u WHERE u.username = 'member'
         UNION ALL
         SELECT u.id, 'access_removed', 'young', now(), now() - interval '2159 hours'
         FROM users u WHERE u.username = 'member'",
    )
    .await;
    purge(&s.pool).await.unwrap();
    let left: Vec<(String, i64)> = sqlx::query_as(
        "SELECT CASE WHEN u.username = 'owner' THEN 'owner' ELSE e.vehicle_name END, count(*)
         FROM inbox_entries e JOIN users u ON u.id = e.user_id GROUP BY 1 ORDER BY 1",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap();
    assert_eq!(left, [("owner".to_owned(), 200), ("young".to_owned(), 1)]);
    let newest = &s.get(OWNER, "/inbox").await["entries"][0]["vehicle"]["name"];
    assert_eq!(newest, "1");
}
