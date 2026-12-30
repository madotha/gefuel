//! How much one account can store (architecture, section 4, "Limits per account"). Costs, plans, plates,
//! invitations and push devices have their limits tested with the rest of them. All data is made up.

use crate::common;

use axum::{
    Router,
    http::{Method, StatusCode},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use common::{Call, NewUser, app, burst, call, count, create_user, get_as, login, try_login};

const PASSWORD: &str = "correct horse battery";

async fn vehicle(pool: &PgPool, owner: Uuid) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO vehicles (owner_id, name, fuel_type, currency)
         VALUES ($1, 'Vehicle', 'petrol', 'CHF') RETURNING id",
    )
    .bind(owner)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// `n` more vehicles, every other one deleted.
async fn vehicles(pool: &PgPool, owner: Uuid, n: i32) {
    sqlx::query(
        "INSERT INTO vehicles (owner_id, name, fuel_type, currency, deleted_at)
         SELECT $1, 'Vehicle ' || g, 'petrol', 'CHF', CASE WHEN g % 2 = 0 THEN now() END
         FROM generate_series(1, $2) g",
    )
    .bind(owner)
    .bind(n)
    .execute(pool)
    .await
    .unwrap();
}

/// `n` stops from the year 2000 on, without a reading, a third of them deleted.
async fn stops(pool: &PgPool, vehicle: Uuid, n: i32) {
    sqlx::query(
        "INSERT INTO fuel_stops (vehicle_id, occurred_at, local_date, utc_offset_minutes, volume_l,
             price_entry, pump_total, pump_price_per_l, paid_total, currency, fx_rate, fx_source,
             paid_total_vehicle, deleted_at)
         SELECT $1, t, (t AT TIME ZONE 'UTC')::date, 0, 40, 'total', 80, 2, 80, 'CHF', 1, 'same', 80,
                CASE WHEN g % 3 = 0 THEN now() END
         FROM generate_series(1, $2) g,
              LATERAL (SELECT timestamptz '2000-01-01Z' + g * interval '1 hour') x(t)",
    )
    .bind(vehicle)
    .bind(n)
    .execute(pool)
    .await
    .unwrap();
}

fn stop() -> Value {
    json!({
        "id": Uuid::now_v7(), "occurred_at": "2026-03-08T12:00:00+01:00", "odometer_km": null,
        "volume_l": "40", "price_entry": "total", "pump_total": "80.00"
    })
}

fn post(path: &str, token: &str, body: &Value) -> Call {
    call(Method::POST, &format!("/api/v1{path}"))
        .token(token)
        .json(body)
}

fn log(vehicle: Uuid, token: &str, stop: &Value) -> Call {
    post(&format!("/vehicles/{vehicle}/fuel-stops"), token, stop)
}

/// The same import as a check and for real; both have to be refused with this code, and nothing is stored.
async fn import_is_refused(app: &Router, token: &str, vehicles: Value, code: &str) {
    for mode in ["check", "store"] {
        let body = json!({
            "id": Uuid::now_v7(), "mode": mode, "file_kind": "csv", "vehicles": vehicles
        });
        let reply = post("/imports", token, &body).send(app).await;
        reply.assert(StatusCode::CONFLICT);
        assert_eq!(reply.code(), code, "{mode}");
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_person_owns_a_hundred_vehicles_at_most(pool: PgPool) {
    let owner = create_user(&pool, "owner", PASSWORD, NewUser::default()).await;
    let friend = create_user(&pool, "friend", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "owner", PASSWORD).await;
    vehicles(&pool, owner, 98).await;
    let new = json!({ "name": "New", "fuel_type": "petrol" });
    post("/vehicles", &token, &new)
        .send(&app)
        .await
        .assert(StatusCode::CREATED);

    // One place is left: two for it at once, and only one gets it.
    let two = (0..2).map(|_| post("/vehicles", &token, &new)).collect();
    let replies = burst(&app, two).await;
    assert_eq!(count(&replies, StatusCode::CREATED), 1);
    let refused = replies
        .iter()
        .find(|reply| reply.status == StatusCode::CONFLICT)
        .unwrap();
    assert_eq!(refused.code(), "too_many_vehicles");
    let row = json!({ "row": 2, "stop": stop() });
    let into_new = json!([{ "vehicle_id": Uuid::now_v7(), "new": new, "fuel_stops": [row] }]);
    import_is_refused(&app, &token, into_new, "too_many_vehicles").await;

    // Nobody can hand over one more either.
    let friends = vehicle(&pool, friend).await;
    sqlx::query(
        "INSERT INTO vehicle_members (vehicle_id, user_id, role) VALUES ($1, $2, 'member')",
    )
    .bind(friends)
    .bind(owner)
    .execute(&pool)
    .await
    .unwrap();
    let friend_token = login(&app, "friend", PASSWORD).await;
    let to_owner = json!({ "user_id": owner });
    let path = format!("/vehicles/{friends}/transfer");
    let refused = post(&path, &friend_token, &to_owner).send(&app).await;
    refused.assert(StatusCode::CONFLICT);
    assert_eq!(refused.code(), "recipient_has_too_many_vehicles");

    // Above the limit, from before there was one: everything is there and can be changed.
    vehicles(&pool, owner, 5).await;
    let list = get_as("/api/v1/vehicles", &token).send(&app).await;
    assert_eq!(list.json.as_array().unwrap().len(), 49 + 2 + 3 + 1);
    let id = list.json[0]["id"].as_str().unwrap();
    log(id.parse().unwrap(), &token, &stop())
        .send(&app)
        .await
        .assert(StatusCode::CREATED);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn fuel_stops_have_a_limit_per_vehicle_and_per_owner(pool: PgPool) {
    let owner = create_user(&pool, "owner", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "owner", PASSWORD).await;
    let full = vehicle(&pool, owner).await;
    stops(&pool, full, 19_999).await;
    let last = stop();
    log(full, &token, &last)
        .send(&app)
        .await
        .assert(StatusCode::CREATED);
    let refused = log(full, &token, &stop()).send(&app).await;
    refused.assert(StatusCode::CONFLICT);
    assert_eq!(refused.code(), "too_many_fuel_stops");
    // The answer got lost: the same stop again is no new one.
    log(full, &token, &last)
        .send(&app)
        .await
        .assert(StatusCode::OK);
    // A deleted one comes back.
    let path = format!(
        "/api/v1/vehicles/{full}/fuel-stops/{}",
        last["id"].as_str().unwrap()
    );
    call(Method::DELETE, &path)
        .token(&token)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    call(Method::POST, &format!("{path}/restore"))
        .token(&token)
        .send(&app)
        .await
        .assert(StatusCode::OK);
    let rows = |vehicle: Uuid, n: u32| {
        let rows: Vec<Value> = (0..n)
            .map(|row| json!({ "row": row, "stop": stop(), "allow_duplicate": true }))
            .collect();
        json!([{ "vehicle_id": vehicle, "fuel_stops": rows }])
    };
    import_is_refused(&app, &token, rows(full, 1), "too_many_fuel_stops").await;

    // All vehicles of the owner together: two places are left, on two vehicles that have room themselves.
    for _ in 0..3 {
        stops(&pool, vehicle(&pool, owner).await, 20_000).await;
    }
    let (one, other) = (vehicle(&pool, owner).await, vehicle(&pool, owner).await);
    stops(&pool, one, 10_000).await;
    stops(&pool, other, 9_998).await;
    import_is_refused(&app, &token, rows(one, 3), "too_many_fuel_stops").await;
    let calls = (0..6)
        .map(|n| log(if n % 2 == 0 { one } else { other }, &token, &stop()))
        .collect();
    let replies = burst(&app, calls).await;
    assert_eq!(count(&replies, StatusCode::CREATED), 2);
    assert_eq!(count(&replies, StatusCode::CONFLICT), 4);

    // Somebody else has room.
    let friend = create_user(&pool, "friend", PASSWORD, NewUser::default()).await;
    let theirs = vehicle(&pool, friend).await;
    let friend_token = login(&app, "friend", PASSWORD).await;
    log(theirs, &friend_token, &stop())
        .send(&app)
        .await
        .assert(StatusCode::CREATED);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_vehicle_is_shared_with_fifty_people_at_most(pool: PgPool) {
    let owner = create_user(&pool, "owner", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "owner", PASSWORD).await;
    let shared = vehicle(&pool, owner).await;
    sqlx::query("UPDATE instance_settings SET share_from_list = true, share_by_link = true")
        .execute(&pool)
        .await
        .unwrap();
    let mut people = Vec::new();
    for n in 0..52 {
        people.push(create_user(&pool, &format!("p{n}"), PASSWORD, NewUser::default()).await);
    }
    sqlx::query(
        "INSERT INTO vehicle_members (vehicle_id, user_id, role)
         SELECT $1, unnest($2::uuid[]), 'read_only'",
    )
    .bind(shared)
    .bind(&people[..49])
    .execute(&pool)
    .await
    .unwrap();
    let path = format!("/vehicles/{shared}/invitations");
    let link = post(&path, &token, &json!({ "role": "member" }))
        .send(&app)
        .await;
    link.assert(StatusCode::CREATED);
    let add = async |person: Uuid| {
        let body = json!({ "user_id": person, "role": "member" });
        post(&format!("/vehicles/{shared}/members"), &token, &body)
            .send(&app)
            .await
    };
    add(people[49]).await.assert(StatusCode::CREATED);
    let refused = add(people[50]).await;
    refused.assert(StatusCode::CONFLICT);
    assert_eq!(refused.code(), "too_many_members");
    // By the link neither, and it stays open for when there is room.
    let joining = login(&app, "p51", PASSWORD).await;
    let secret = link.json["link"]
        .as_str()
        .unwrap()
        .split_once('#')
        .unwrap()
        .1;
    let join = || post("/invitations/join", &joining, &json!({ "token": secret }));
    let refused = join().send(&app).await;
    refused.assert(StatusCode::CONFLICT);
    assert_eq!(refused.code(), "too_many_members");
    call(
        Method::DELETE,
        &format!("/api/v1/vehicles/{shared}/members/{}", people[0]),
    )
    .token(&token)
    .send(&app)
    .await
    .assert(StatusCode::NO_CONTENT);
    join().send(&app).await.assert(StatusCode::OK);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_device_unused_for_longest_is_signed_out(pool: PgPool) {
    let alice = create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let phone = login(&app, "alice", PASSWORD).await;
    let phone_session: Uuid = sqlx::query_scalar("SELECT id FROM sessions")
        .fetch_one(&pool)
        .await
        .unwrap();
    // 49 more, each used a minute earlier than the one before, the phone before all of them. And networks.
    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, state, auth_method, authenticated_at, last_seen_at, idle_expires_at,
             absolute_expires_at, user_agent)
         SELECT decode(repeat(lpad(to_hex(g), 2, '0'), 32), 'hex'), $1, 'active', 'password', now(),
                now() - g * interval '1 minute', now() + interval '1 day', now() + interval '1 day', g::text
         FROM generate_series(1, 49) g",
    )
    .bind(alice)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE sessions SET last_seen_at = now() - interval '1 hour' WHERE user_agent IS NULL",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO login_known_networks (user_id, network_hash, last_success_at)
         SELECT $1, decode(repeat(lpad(to_hex(g), 4, '0'), 16), 'hex'), now() - g * interval '1 hour'
         FROM generate_series(1, 250) g",
    )
    .bind(alice)
    .execute(&pool)
    .await
    .unwrap();
    let laptop = login(&app, "alice", PASSWORD).await;
    let signed_in = async |token: &str| get_as("/api/v1/me", token).send(&app).await.status;
    assert_eq!(signed_in(&phone).await, StatusCode::UNAUTHORIZED);
    let list = get_as("/api/v1/me/sessions", &laptop).send(&app).await;
    let list = list.json.as_array().unwrap().clone();
    assert_eq!(list.len(), 50);
    // It leaves a trace: whose device, which one, and why.
    let ended: Vec<(Option<Uuid>, Option<Uuid>, serde_json::Value)> = sqlx::query_as(
        "SELECT actor_user_id, target_id, detail FROM audit_log WHERE action = 'session_ended'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        ended,
        [(
            Some(alice),
            Some(phone_session),
            json!({ "reason": "too_many_devices" })
        )]
    );
    assert!(list.iter().any(|session| session["user_agent"] == "49"));
    let networks: i64 = sqlx::query_scalar("SELECT count(*) FROM login_known_networks")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(networks, 200);
    // Somebody else's sign-in ends nothing of hers.
    create_user(&pool, "bob", PASSWORD, NewUser::default()).await;
    try_login(&app, "bob", PASSWORD, "203.0.113.5")
        .await
        .assert(StatusCode::OK);
    assert_eq!(signed_in(&laptop).await, StatusCode::OK);
}
