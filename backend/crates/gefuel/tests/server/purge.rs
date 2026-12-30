//! The final deletion after 30 days (architecture, section 4, "The purge"): what goes, and
//! above all what stays. The rows get the age they need directly in the database.

use crate::common;

use std::{collections::BTreeMap, time::Duration};

use axum::http::{Method, StatusCode};
use gefuel::{
    db::{JobLock, try_job_lock},
    jobs::{Purged, purge},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use common::{NewUser, app, call, create_user, get_as, login};

const PASSWORD: &str = "correct horse battery";

async fn seed_user(pool: &PgPool, name: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO users (username, display_name) VALUES ($1, $1) RETURNING id")
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn seed_vehicle(pool: &PgPool, owner: Uuid, name: &str) -> Uuid {
    let id = sqlx::query_scalar(
        "INSERT INTO vehicles (owner_id, name, fuel_type, currency)
         VALUES ($1, $2, 'petrol', 'CHF') RETURNING id",
    )
    .bind(owner)
    .bind(name)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO vehicle_plates (vehicle_id, plate, position) VALUES ($1, $2, 0)")
        .bind(id)
        .bind(name)
        .execute(pool)
        .await
        .unwrap();
    id
}

async fn seed_stop(pool: &PgPool, vehicle: Uuid, note: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO fuel_stops (vehicle_id, occurred_at, local_date, utc_offset_minutes, volume_l,
             price_entry, pump_total, pump_price_per_l, paid_total, currency, fx_rate, fx_source,
             paid_total_vehicle, note)
         VALUES ($1, '2026-03-08T08:00Z', '2026-03-08', 0, 40, 'total', 80, 2, 80, 'CHF', 1, 'same',
                 80, $2) RETURNING id",
    )
    .bind(vehicle)
    .bind(note)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn seed_cost(pool: &PgPool, vehicle: Uuid, note: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO costs (vehicle_id, occurred_at, local_date, utc_offset_minutes, category, amount,
             currency, fx_rate, fx_source, amount_vehicle, note)
         VALUES ($1, '2026-03-08T08:00Z', '2026-03-08', 0, 'service', 80, 'CHF', 1, 'same', 80, $2)
         RETURNING id",
    )
    .bind(vehicle)
    .bind(note)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A plan, and the note about the cost that completed it.
async fn seed_plan(pool: &PgPool, vehicle: Uuid, done_with: Option<Uuid>) -> Uuid {
    let plan = sqlx::query_scalar(
        "INSERT INTO plans (vehicle_id, kind, category, due_date, due_day, repeat_from)
         VALUES ($1, 'task', 'service', '2027-03-08', 8, 'done') RETURNING id",
    )
    .bind(vehicle)
    .fetch_one(pool)
    .await
    .unwrap();
    if let Some(cost) = done_with {
        sqlx::query(
            "INSERT INTO plan_completions (cost_id, plan_id, automatic, ended) VALUES ($1, $2, false, false)",
        )
        .bind(cost)
        .bind(plan)
        .execute(pool)
        .await
        .unwrap();
    }
    plan
}

/// An import into these vehicles.
async fn seed_import(pool: &PgPool, user: Uuid, vehicles: &[Uuid]) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO imports (id, user_id, file_kind) VALUES ($1, $2, 'csv')")
        .bind(id)
        .bind(user)
        .execute(pool)
        .await
        .unwrap();
    for (position, vehicle) in (0_i16..).zip(vehicles) {
        sqlx::query(
            "INSERT INTO import_vehicles (import_id, vehicle_id, position, fuel_stops)
             VALUES ($1, $2, $3, 1)",
        )
        .bind(id)
        .bind(vehicle)
        .bind(position)
        .execute(pool)
        .await
        .unwrap();
    }
    id
}

async fn share(pool: &PgPool, vehicle: Uuid, owner: Uuid, member: Uuid) {
    sqlx::query(
        "INSERT INTO vehicle_members (vehicle_id, user_id, role) VALUES ($1, $2, 'member')",
    )
    .bind(vehicle)
    .bind(member)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO invitations (token_hash, kind, vehicle_id, role, created_by, expires_at)
         VALUES (sha256($1::uuid::text::bytea), 'vehicle', $1, 'member', $2, now() + interval '7 days')",
    )
    .bind(vehicle)
    .bind(owner)
    .execute(pool)
    .await
    .unwrap();
}

/// Marks a row as deleted this long ago, by the clock of the database.
async fn deleted_since(pool: &PgPool, table: &str, id: Uuid, age: &str) {
    let sql = match table {
        "vehicles" => "UPDATE vehicles SET deleted_at = now() - $2::interval WHERE id = $1",
        "plans" => "UPDATE plans SET deleted_at = now() - $2::interval WHERE id = $1",
        "costs" => "UPDATE costs SET deleted_at = now() - $2::interval WHERE id = $1",
        _ => "UPDATE fuel_stops SET deleted_at = now() - $2::interval WHERE id = $1",
    };
    let done = sqlx::query(sql)
        .bind(id)
        .bind(age)
        .execute(pool)
        .await
        .unwrap();
    assert_eq!(done.rows_affected(), 1);
}

const JUST_OVER: &str = "720 hours 1 minute";
const JUST_UNDER: &str = "719 hours 59 minutes";

/// Every row of every table as text, except the audit log.
async fn everything(pool: &PgPool) -> BTreeMap<String, Vec<String>> {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT relname::text FROM pg_class
         WHERE relkind = 'r' AND relnamespace = 'public'::regnamespace
           AND relname NOT IN ('_sqlx_migrations', 'audit_log')",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let mut found = BTreeMap::new();
    for table in tables {
        let sql = format!("SELECT to_jsonb(t)::text FROM {table} t ORDER BY 1");
        let rows = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_all(pool)
            .await
            .unwrap();
        found.insert(table, rows);
    }
    found
}

/// Without the rows that hold one of the IDs.
fn without(
    mut tables: BTreeMap<String, Vec<String>>,
    gone: &[Uuid],
) -> BTreeMap<String, Vec<String>> {
    for rows in tables.values_mut() {
        rows.retain(|row| !gone.iter().any(|id| row.contains(&id.to_string())));
    }
    tables
}

async fn purge_entries(pool: &PgPool) -> Vec<Value> {
    sqlx::query_scalar(
        "SELECT detail || jsonb_build_object('named', actor_user_id IS NOT NULL
             OR target_id IS NOT NULL OR target_type IS NOT NULL)
         FROM audit_log WHERE action = 'deleted_data_purged' ORDER BY id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

/// Everything at once: after the purge the database is, row by row and column by column,
/// what it was, without exactly the vehicles and stops that were due.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn only_what_was_deleted_long_enough_ago_goes(pool: PgPool) {
    let owner = seed_user(&pool, "owner").await;
    let member = seed_user(&pool, "member").await;
    let other = seed_user(&pool, "other").await;

    let live = seed_vehicle(&pool, owner, "LIVE").await;
    seed_stop(&pool, live, "live stop, live vehicle").await;
    let stop_over = seed_stop(&pool, live, "just over the limit").await;
    let stop_under = seed_stop(&pool, live, "just under the limit").await;
    let stop_now = seed_stop(&pool, live, "deleted now").await;

    // Deleted long ago: goes with everything in it, however old that is.
    let over = seed_vehicle(&pool, owner, "OVER").await;
    let in_over = [
        seed_stop(&pool, over, "live stop in a purged vehicle").await,
        seed_stop(&pool, over, "deleted yesterday in it").await,
        seed_stop(&pool, over, "deleted long ago in it").await,
    ];
    // Deleted recently: stays, but its old deleted stop has its own 30 days.
    let under = seed_vehicle(&pool, owner, "UNDER").await;
    seed_stop(&pool, under, "live stop in a deleted vehicle").await;
    let old_in_under = seed_stop(&pool, under, "deleted long ago").await;
    let new_in_under = seed_stop(&pool, under, "deleted recently").await;

    // Costs go by the same rules.
    seed_cost(&pool, live, "live cost").await;
    let cost_over = seed_cost(&pool, live, "just over the limit").await;
    let cost_under = seed_cost(&pool, live, "just under the limit").await;
    seed_cost(&pool, over, "live cost in a purged vehicle").await;
    let old_cost_in_under = seed_cost(&pool, under, "deleted long ago").await;

    // Plans, too. The cost that completed a purged one stays.
    let done_cost = seed_cost(&pool, live, "completed a purged plan").await;
    seed_plan(&pool, live, None).await;
    let plan_over = seed_plan(&pool, live, Some(done_cost)).await;
    let plan_under = seed_plan(&pool, live, None).await;
    seed_plan(&pool, over, None).await;

    // Of someone else, shared with the member too, who has chosen it.
    let elses = seed_vehicle(&pool, other, "ELSE").await;
    seed_stop(&pool, elses, "someone else's").await;
    for (vehicle, by) in [(live, owner), (over, owner), (under, owner), (elses, other)] {
        share(&pool, vehicle, by, member).await;
    }
    for (user, vehicle) in [(owner, live), (member, elses), (other, elses)] {
        sqlx::query("UPDATE users SET default_vehicle_id = $2 WHERE id = $1")
            .bind(user)
            .bind(vehicle)
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::query(
        "INSERT INTO invitations (token_hash, kind, created_by, expires_at)
         VALUES (sha256('instance'), 'instance', $1, now() + interval '7 days')",
    )
    .bind(owner)
    .execute(&pool)
    .await
    .unwrap();

    // Goes with its only vehicle; the other one has a part left.
    let import_over = seed_import(&pool, owner, &[over]).await;
    seed_import(&pool, owner, &[over, live]).await;

    deleted_since(&pool, "vehicles", over, JUST_OVER).await;
    deleted_since(&pool, "vehicles", under, JUST_UNDER).await;
    for (stop, age) in [
        (stop_over, JUST_OVER),
        (stop_under, JUST_UNDER),
        (stop_now, "0 seconds"),
        (in_over[1], "1 day"),
        (in_over[2], "90 days"),
        (old_in_under, "400 days"),
        (new_in_under, JUST_UNDER),
    ] {
        deleted_since(&pool, "fuel_stops", stop, age).await;
    }

    for (cost, age) in [
        (cost_over, JUST_OVER),
        (cost_under, JUST_UNDER),
        (old_cost_in_under, "400 days"),
    ] {
        deleted_since(&pool, "costs", cost, age).await;
    }
    for (plan, age) in [(plan_over, JUST_OVER), (plan_under, JUST_UNDER)] {
        deleted_since(&pool, "plans", plan, age).await;
    }

    let before = everything(&pool).await;
    let purged = purge(&pool).await.unwrap();
    let expected = Purged {
        vehicles: 1,
        fuel_stops: 5,
        costs: 3,
        plans: 2,
    };
    assert_eq!(purged, Some(expected));
    let after = everything(&pool).await;
    // The vehicle's ID takes its stops, plate, membership and invitation out too.
    assert_eq!(
        after,
        without(
            before.clone(),
            &[
                over,
                stop_over,
                old_in_under,
                import_over,
                cost_over,
                old_cost_in_under,
                plan_over
            ]
        )
    );
    for (table, gone) in [
        ("vehicles", 1),
        ("fuel_stops", 5),
        ("costs", 3),
        ("plans", 2),
        ("plan_completions", 1),
        ("vehicle_plates", 1),
        ("vehicle_members", 1),
        ("invitations", 1),
        ("imports", 1),
        ("import_vehicles", 2),
        ("users", 0),
    ] {
        assert_eq!(before[table].len() - after[table].len(), gone, "{table}");
    }
    // The log counts and names nothing.
    let entry = json!({ "vehicles": 1, "fuel_stops": 5, "costs": 3, "plans": 2, "named": false });
    assert_eq!(purge_entries(&pool).await, std::slice::from_ref(&entry));

    // A second run has nothing to do and says nothing.
    assert_eq!(purge(&pool).await.unwrap(), Some(Purged::default()));
    assert_eq!(everything(&pool).await, after);
    assert_eq!(purge_entries(&pool).await, [entry]);
}

/// Whoever comes second waits for the lock of the first: here until PostgreSQL says so.
async fn wait_for_a_lock(pool: &PgPool) {
    for _ in 0..600 {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity
             WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if waiting > 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("nobody waited");
}

async fn exists(pool: &PgPool, table: &str, id: Uuid) -> bool {
    let sql = format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE id = $1 AND deleted_at IS NULL)");
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// A restore that is first keeps the row, although it was due when the purge began to
/// wait for it: for a stop (the app's undo) and for a vehicle (by hand in the database).
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_restore_that_comes_first_wins(pool: PgPool) {
    let owner = seed_user(&pool, "owner").await;
    for table in ["fuel_stops", "vehicles"] {
        let vehicle = seed_vehicle(&pool, owner, table).await;
        let stop = seed_stop(&pool, vehicle, "kept").await;
        let id = if table == "vehicles" { vehicle } else { stop };
        deleted_since(&pool, table, id, JUST_OVER).await;

        let mut restore = pool.begin().await.unwrap();
        let sql = format!("UPDATE {table} SET deleted_at = NULL WHERE id = $1");
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .execute(&mut *restore)
            .await
            .unwrap();
        let purging = tokio::spawn({
            let pool = pool.clone();
            async move { purge(&pool).await }
        });
        wait_for_a_lock(&pool).await;
        restore.commit().await.unwrap();
        let purged = purging.await.unwrap().unwrap();
        assert_eq!(purged, Some(Purged::default()), "{table}");
        assert!(exists(&pool, "vehicles", vehicle).await, "{table}");
        assert!(exists(&pool, "fuel_stops", stop).await, "{table}");
    }
    assert_eq!(purge_entries(&pool).await, Vec::<Value>::new());
}

/// Through the API: an undo that comes during the purge waits and gets "not found"; one that
/// comes before it is run still works. Afterwards the currency can be changed again.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_restore_that_comes_later_finds_nothing(pool: PgPool) {
    let owner = create_user(&pool, "owner", PASSWORD, NewUser::default()).await;
    let vehicle = seed_vehicle(&pool, owner, "CAR").await;
    let stop = seed_stop(&pool, vehicle, "undone twice").await;
    let app = app(pool.clone());
    let token = login(&app, "owner", PASSWORD).await;
    let path = format!("/api/v1/vehicles/{vehicle}/fuel-stops/{stop}");
    let restore = || {
        call(Method::POST, &format!("{path}/restore"))
            .token(&token)
            .json(&json!({}))
    };
    let set_currency = || {
        call(Method::PUT, &format!("/api/v1/vehicles/{vehicle}"))
            .token(&token)
            .json(&json!({ "version": 1, "name": "Car", "vehicle_kind": "car",
                           "fuel_type": "petrol", "currency": "EUR" }))
    };

    // Due, but not purged yet: the undo still works.
    deleted_since(&pool, "fuel_stops", stop, JUST_OVER).await;
    restore().send(&app).await.assert(StatusCode::OK);
    assert_eq!(purge(&pool).await.unwrap(), Some(Purged::default()));

    // Deleted for good in a transaction that is not done yet.
    deleted_since(&pool, "fuel_stops", stop, JUST_OVER).await;
    let locked = set_currency().send(&app).await;
    locked.assert(StatusCode::CONFLICT);
    assert_eq!(locked.code(), "currency_locked");
    let mut purging = pool.begin().await.unwrap();
    let cutoff = gefuel::db::purge::cutoff(&mut purging).await.unwrap();
    assert_eq!(
        gefuel::db::purge::stops(&mut purging, cutoff)
            .await
            .unwrap(),
        1
    );
    let undo = tokio::spawn({
        let (app, call) = (app.clone(), restore());
        async move { call.send(&app).await }
    });
    wait_for_a_lock(&pool).await;
    purging.commit().await.unwrap();
    let reply = undo.await.unwrap();
    reply.assert(StatusCode::NOT_FOUND);
    assert_eq!(reply.code(), "not_found");
    get_as(&path, &token)
        .send(&app)
        .await
        .assert(StatusCode::NOT_FOUND);

    set_currency().send(&app).await.assert(StatusCode::OK);
}

/// Two instances: one of them does the work, once. While one has the job, the other
/// touches nothing.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn two_runners_purge_once(pool: PgPool) {
    let owner = seed_user(&pool, "owner").await;
    let vehicle = seed_vehicle(&pool, owner, "OLD").await;
    seed_stop(&pool, vehicle, "goes too").await;
    deleted_since(&pool, "vehicles", vehicle, JUST_OVER).await;
    let before = everything(&pool).await;

    let mut elsewhere = pool.begin().await.unwrap();
    let lock = try_job_lock(&mut elsewhere, JobLock::Purge).await.unwrap();
    assert!(lock);
    assert_eq!(purge(&pool).await.unwrap(), None);
    assert_eq!(everything(&pool).await, before);
    // The other one fails and gives the job back without having done it.
    elsewhere.rollback().await.unwrap();

    let (one, two) = tokio::join!(purge(&pool), purge(&pool));
    let both = [one.unwrap(), two.unwrap()];
    let vehicles: u64 = both.iter().flatten().map(|purged| purged.vehicles).sum();
    let stops: u64 = both.iter().flatten().map(|purged| purged.fuel_stops).sum();
    assert_eq!((vehicles, stops), (1, 1));
    assert_eq!(purge_entries(&pool).await.len(), 1);
}

/// When the last step fails, everything is there as before.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_purge_that_fails_deletes_nothing(pool: PgPool) {
    let owner = seed_user(&pool, "owner").await;
    let vehicle = seed_vehicle(&pool, owner, "OLD").await;
    seed_stop(&pool, vehicle, "stays this time").await;
    deleted_since(&pool, "vehicles", vehicle, JUST_OVER).await;
    let before = everything(&pool).await;
    sqlx::query(
        "ALTER TABLE audit_log ADD CONSTRAINT broken CHECK (action <> 'deleted_data_purged')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let error = purge(&pool).await.unwrap_err();
    // What the job logs: the code and the constraint, nothing of the row.
    let logged = gefuel::db::error_for_log(&error);
    assert_eq!(logged, "database error 23514 broken");
    assert_eq!(everything(&pool).await, before);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn old_records_go_and_open_invitations_stay(pool: PgPool) {
    let owner = seed_user(&pool, "owner").await;
    for (action, age) in [("old", "365 days 1 minute"), ("young", "364 days 23 hours")] {
        sqlx::query(
            "INSERT INTO audit_log (actor_user_id, action, at) VALUES ($1, $2, now() - $3::interval)",
        )
        .bind(owner)
        .bind(action)
        .bind(age)
        .execute(&pool)
        .await
        .unwrap();
    }
    // Made long ago each; what counts is when it ended.
    let (old, young) = ("90 days 1 minute", "89 days 23 hours");
    for (note, accepted, revoked, expires) in [
        ("used, old", Some(old), None, old),
        ("used, young", Some(young), None, old),
        ("revoked, old", None, Some(old), old),
        ("revoked, young", None, Some(young), old),
        ("ran out, old", None, None, old),
        ("ran out, young", None, None, young),
        ("open", None, None, "-1 day"),
        (
            "used before it would have run out",
            Some(old),
            None,
            "-1 day",
        ),
    ] {
        sqlx::query(
            "INSERT INTO invitations (token_hash, note, created_by, created_at, accepted_at, revoked_at, expires_at)
             VALUES (sha256(convert_to($1, 'UTF8')), $1, $2, now() - interval '200 days',
                     now() - $3::interval, now() - $4::interval, now() - $5::interval)",
        )
        .bind(note)
        .bind(owner)
        .bind(accepted)
        .bind(revoked)
        .bind(expires)
        .execute(&pool)
        .await
        .unwrap();
    }

    assert_eq!(purge(&pool).await.unwrap(), Some(Purged::default()));

    let audit: Vec<String> = sqlx::query_scalar("SELECT action FROM audit_log")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(audit, ["young"]);
    let left: Vec<String> = sqlx::query_scalar("SELECT note FROM invitations ORDER BY note")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(
        left,
        ["open", "ran out, young", "revoked, young", "used, young"]
    );
}
