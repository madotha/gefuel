//! Keys of other programs: what they reach, what they never reach, and when they end.

use crate::common;

use axum::{
    Router,
    http::{Method, StatusCode},
};
use gefuel::{
    auth::access_key::{KeyKind, READ_ROUTES, WIDGET_ROUTE},
    db,
};
use rust_decimal::Decimal;
use serde_json::{Value, json};
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};

use common::{Call, NewUser, Reply, app, app_and_clock, call, create_user, get_as, login};

const PASSWORD: &str = "correct horse battery";
const KEYS: &str = "/api/v1/me/access-keys";

fn with_key(method: Method, path: &str, key: &str) -> Call {
    call(method, path).header("authorization", &format!("Bearer {key}"))
}

async fn read(app: &Router, path: &str, key: &str) -> Reply {
    with_key(Method::GET, path, key).send(app).await
}

async fn post(app: &Router, path: &str, token: &str, body: &Value) -> Reply {
    call(Method::POST, path)
        .token(token)
        .json(body)
        .send(app)
        .await
}

async fn vehicle(app: &Router, token: &str, name: &str) -> String {
    let body = json!({ "name": name, "fuel_type": "petrol", "currency": "CHF" });
    let made = post(app, "/api/v1/vehicles", token, &body).await;
    made.assert(StatusCode::CREATED);
    made.json["id"].as_str().unwrap().to_owned()
}

async fn stop(
    app: &Router,
    token: &str,
    vehicle: &str,
    at: OffsetDateTime,
    litres: &str,
    km: &str,
) {
    let at = at
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    // 1.70 a litre.
    let total = litres.parse::<Decimal>().unwrap() * Decimal::new(170, 2);
    let body = json!({ "occurred_at": at, "volume_l": litres, "odometer_km": km, "is_full": true,
                       "price_entry": "total", "pump_total": total.round_dp(2).to_string() });
    let path = format!("/api/v1/vehicles/{vehicle}/fuel-stops");
    post(app, &path, token, &body)
        .await
        .assert(StatusCode::CREATED);
}

fn widget_key(vehicle: &str) -> Value {
    json!({ "name": "Dashboard", "kind": "widget", "vehicle_id": vehicle, "valid_days": 365 })
}

fn read_key(vehicle: Option<&str>) -> Value {
    json!({ "name": "Script", "kind": "read", "vehicle_id": vehicle, "valid_days": 90 })
}

/// The key and its ID.
async fn make(app: &Router, token: &str, body: &Value) -> (String, String) {
    let made = post(app, KEYS, token, body).await;
    made.assert(StatusCode::CREATED);
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    (text(&made.json["key"]), text(&made.json["info"]["id"]))
}

async fn run(pool: &PgPool, sql: &'static str) {
    sqlx::query(sql).execute(pool).await.unwrap();
}

/// An admin with a vehicle: the strongest person there is.
async fn admin(pool: &PgPool, app: &Router) -> (String, String) {
    let admin = NewUser {
        admin: true,
        ..NewUser::default()
    };
    create_user(pool, "owner", PASSWORD, admin).await;
    let token = login(app, "owner", PASSWORD).await;
    let id = vehicle(app, &token, "Family car").await;
    (token, id)
}

fn operations() -> Vec<(Method, String)> {
    let doc = serde_json::to_value(gefuel::api::openapi()).unwrap();
    let mut found = Vec::new();
    for (path, item) in doc["paths"].as_object().unwrap() {
        for method in item.as_object().unwrap().keys() {
            let method = Method::from_bytes(method.to_ascii_uppercase().as_bytes()).unwrap();
            found.push((method, path.clone()));
        }
    }
    found
}

/// Closed by default: every route of the document, also a new one, answers 403 unless it is on the list.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_key_reaches_only_what_is_on_its_list(pool: PgPool) {
    let (app, clock) = app_and_clock(pool.clone());
    let (token, id) = admin(&pool, &app).await;
    let (widget, _) = make(&app, &token, &widget_key(&id)).await;
    let (reader, _) = make(&app, &token, &read_key(None)).await;
    let public: Vec<(String, String)> = gefuel::api::policy()
        .public()
        .map(|(method, path)| (method.to_owned(), path.to_owned()))
        .collect();
    let (mut open, mut known) = (0, 0);
    for (method, template) in operations() {
        if public.contains(&(method.to_string(), template.clone())) {
            continue;
        }
        let path = template
            .replace("{vehicle_id}", &id)
            .replace(['{', '}'], "");
        for (kind, key) in [(KeyKind::Widget, &widget), (KeyKind::Read, &reader)] {
            let listed = match kind {
                KeyKind::Widget => template == WIDGET_ROUTE,
                KeyKind::Read => READ_ROUTES.contains(&template.as_str()),
            };
            let mut request = with_key(method.clone(), &path, key);
            if method != Method::GET {
                request = request.json(&json!({}));
            }
            let reply = request.send(&app).await;
            clock.advance(std::time::Duration::from_secs(2));
            if listed && method == Method::GET {
                open += 1;
                assert!(
                    ![StatusCode::UNAUTHORIZED, StatusCode::FORBIDDEN].contains(&reply.status),
                    "{method} {template}: {}",
                    reply.status
                );
            } else {
                assert_eq!(reply.status, StatusCode::FORBIDDEN, "{method} {template}");
                assert_eq!(reply.code(), "forbidden");
            }
        }
        known += usize::from(method == Method::GET && READ_ROUTES.contains(&template.as_str()));
    }
    assert_eq!(known, READ_ROUTES.len(), "the list names routes there are");
    assert_eq!(open, READ_ROUTES.len() + 1);
    // Nothing was written by all that.
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM vehicles WHERE deleted_at IS NULL")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 1);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_key_for_one_vehicle_knows_of_no_other(pool: PgPool) {
    let (app, clock) = app_and_clock(pool.clone());
    let (token, id) = admin(&pool, &app).await;
    let other = vehicle(&app, &token, "Other").await;
    let (one, _) = make(&app, &token, &read_key(Some(&id))).await;
    let (all, _) = make(&app, &token, &read_key(None)).await;
    let names = async |key: &str| {
        let list = read(&app, "/api/v1/vehicles", key).await;
        list.assert(StatusCode::OK);
        let list = list.json.as_array().unwrap().clone();
        list.into_iter()
            .map(|vehicle| vehicle["name"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&one).await, ["Family car"]);
    assert_eq!(names(&all).await, ["Family car", "Other"]);
    for template in READ_ROUTES
        .iter()
        .filter(|path| path.contains("vehicle_id"))
    {
        let path = template
            .replace("{vehicle_id}", &other)
            .replace(['{', '}'], "");
        let reply = read(&app, &path, &one).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{template}");
        clock.advance(std::time::Duration::from_secs(2));
    }
}

/// A key has the rights of its person at that moment, and of nobody else.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_key_sees_what_its_person_sees_now(pool: PgPool) {
    let app = app(pool.clone());
    let (_, id) = admin(&pool, &app).await;
    let member = create_user(&pool, "member", PASSWORD, NewUser::default()).await;
    let token = login(&app, "member", PASSWORD).await;
    // Somebody else's vehicle: as if it did not exist.
    let refused = post(&app, KEYS, &token, &widget_key(&id)).await;
    refused.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused.json["errors"][0]["code"], "unknown");
    sqlx::query(
        "INSERT INTO vehicle_members (vehicle_id, user_id, role) SELECT id, $1, 'read_only' FROM vehicles",
    )
    .bind(member)
    .execute(&pool)
    .await
    .unwrap();
    let (widget, _) = make(&app, &token, &widget_key(&id)).await;
    let (reader, _) = make(&app, &token, &read_key(None)).await;
    let path = format!("/api/v1/vehicles/{id}");
    read(&app, WIDGET_ROUTE, &widget)
        .await
        .assert(StatusCode::OK);
    read(&app, &path, &reader).await.assert(StatusCode::OK);

    run(&pool, "DELETE FROM vehicle_members").await;
    let gone = StatusCode::NOT_FOUND;
    read(&app, WIDGET_ROUTE, &widget).await.assert(gone);
    read(&app, &path, &reader).await.assert(gone);
    // The list names the vehicle no more, either.
    let list = get_as(KEYS, &token).send(&app).await;
    assert_eq!(list.json[1]["vehicle_name"], Value::Null);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_key_ends_or_rests_at_once(pool: PgPool) {
    let app = app(pool.clone());
    let (token, id) = admin(&pool, &app).await;
    let (key, key_id) = make(&app, &token, &widget_key(&id)).await;
    let status = async || read(&app, WIDGET_ROUTE, &key).await.status;
    assert_eq!(status().await, StatusCode::OK);
    for (rest, wake) in [
        (
            "UPDATE users SET disabled_at = now()",
            "UPDATE users SET disabled_at = NULL",
        ),
        (
            "UPDATE users SET must_change_password = true",
            "UPDATE users SET must_change_password = false",
        ),
        (
            "UPDATE instance_settings SET access_keys_enabled = false",
            "UPDATE instance_settings SET access_keys_enabled = true",
        ),
        (
            "UPDATE access_keys SET expires_at = now()",
            "UPDATE access_keys SET expires_at = now() + interval '1 day'",
        ),
    ] {
        run(&pool, rest).await;
        assert_eq!(status().await, StatusCode::UNAUTHORIZED, "{rest}");
        run(&pool, wake).await;
        assert_eq!(status().await, StatusCode::OK, "{wake}");
    }
    let revoke = format!("{KEYS}/{key_id}");
    // Not by somebody else.
    create_user(&pool, "other", PASSWORD, NewUser::default()).await;
    let other = login(&app, "other", PASSWORD).await;
    for path in [revoke.clone(), format!("{revoke}/renew")] {
        let method = if path == revoke {
            Method::DELETE
        } else {
            Method::POST
        };
        let reply = call(method, &path).token(&other).send(&app).await;
        reply.assert(StatusCode::NOT_FOUND);
    }
    assert_eq!(status().await, StatusCode::OK);
    let done = call(Method::DELETE, &revoke).token(&token).send(&app).await;
    done.assert(StatusCode::NO_CONTENT);
    assert_eq!(status().await, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_changed_password_ends_the_keys_unless_told_otherwise(pool: PgPool) {
    let app = app(pool.clone());
    let (token, id) = admin(&pool, &app).await;
    let (key, _) = make(&app, &token, &widget_key(&id)).await;
    let change = async |token: &str, from: &str, to: &str, revoke: Option<bool>| {
        let mut body = json!({ "current_password": from, "new_password": to });
        if let Some(revoke) = revoke {
            body["revoke_access_keys"] = json!(revoke);
        }
        let reply = post(&app, "/api/v1/me/password", token, &body).await;
        reply.assert(StatusCode::NO_CONTENT);
        reply.token().unwrap()
    };
    let token = change(&token, PASSWORD, "another long password", Some(false)).await;
    read(&app, WIDGET_ROUTE, &key).await.assert(StatusCode::OK);
    change(
        &token,
        "another long password",
        "a third long password",
        None,
    )
    .await;
    let over = StatusCode::UNAUTHORIZED;
    read(&app, WIDGET_ROUTE, &key).await.assert(over);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn making_one_needs_a_recent_sign_in_and_has_rules(pool: PgPool) {
    let app = app(pool.clone());
    let (token, id) = admin(&pool, &app).await;
    for (change, field, code) in [
        (json!({ "name": " " }), "name", "required"),
        (json!({ "name": "x".repeat(61) }), "name", "too_long"),
        (json!({ "name": "a\u{202e}b" }), "name", "invalid"),
        (json!({ "vehicle_id": null }), "vehicle_id", "required"),
        (json!({ "valid_days": 366 }), "valid_days", "out_of_range"),
        (
            json!({ "kind": "read", "show_due": true }),
            "show_due",
            "not_allowed",
        ),
    ] {
        let mut body = widget_key(&id);
        for (name, value) in change.as_object().unwrap() {
            body[name] = value.clone();
        }
        let reply = post(&app, KEYS, &token, &body).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.json["errors"],
            json!([{ "field": field, "code": code }])
        );
    }
    let (key, key_id) = make(&app, &token, &widget_key(&id)).await;
    // The key is stored nowhere, and no list or log entry has it.
    let secret = key.rsplit_once('_').unwrap().1;
    let listed = get_as(KEYS, &token).send(&app).await;
    assert!(!listed.json.to_string().contains(secret));
    assert!(key.starts_with(listed.json[0]["prefix"].as_str().unwrap()));
    let stored: String = sqlx::query_scalar(
        "SELECT (SELECT string_agg(to_jsonb(k)::text, '') FROM access_keys k)
             || (SELECT string_agg(to_jsonb(a)::text, '') FROM audit_log a)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!stored.contains(secret) && stored.contains("access_key_created"));

    run(
        &pool,
        "UPDATE sessions SET authenticated_at = now() - interval '11 minutes'",
    )
    .await;
    for path in [KEYS.to_owned(), format!("{KEYS}/{key_id}/renew")] {
        let reply = post(&app, &path, &token, &widget_key(&id)).await;
        reply.assert(StatusCode::FORBIDDEN);
        assert_eq!(reply.code(), "reauthentication_required");
    }
    run(&pool, "UPDATE sessions SET authenticated_at = now()").await;
    run(
        &pool,
        "UPDATE instance_settings SET access_keys_enabled = false",
    )
    .await;
    let off = post(&app, KEYS, &token, &widget_key(&id)).await;
    assert_eq!(off.code(), "access_keys_off");
    run(
        &pool,
        "UPDATE instance_settings SET access_keys_enabled = true",
    )
    .await;
    for _ in 1..20 {
        make(&app, &token, &read_key(None)).await;
    }
    let full = post(&app, KEYS, &token, &read_key(None)).await;
    full.assert(StatusCode::CONFLICT);
    assert_eq!(full.code(), "too_many_access_keys");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_wrong_key_or_one_beside_a_cookie_is_refused(pool: PgPool) {
    let (app, _clock) = app_and_clock(pool.clone());
    let (token, id) = admin(&pool, &app).await;
    let (key, _) = make(&app, &token, &read_key(None)).await;
    let list = "/api/v1/vehicles";
    let last = if key.ends_with('A') { 'B' } else { 'A' };
    let wrong = format!("{}{last}", &key[..key.len() - 1]);
    for wrong in [wrong.as_str(), "gfl_", &key[..20]] {
        let reply = read(&app, list, wrong).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{wrong}");
    }
    let both = with_key(Method::GET, list, &key)
        .token(&token)
        .send(&app)
        .await;
    both.assert(StatusCode::UNAUTHORIZED);
    // What a proxy in front adds does not disturb the app.
    let proxy = get_as(list, &token)
        .header("authorization", "Bearer something.of.a.proxy")
        .send(&app)
        .await;
    proxy.assert(StatusCode::OK);
    // Nobody signed in with a browser gets the widget, and no key in an address counts.
    let app_user = get_as(WIDGET_ROUTE, &token).send(&app).await;
    app_user.assert(StatusCode::FORBIDDEN);
    let address = call(Method::GET, &format!("{list}?key={key}"))
        .send(&app)
        .await;
    address.assert(StatusCode::UNAUTHORIZED);

    // 60 a minute for each key, and another one is not held up by it.
    let (fast, _) = make(&app, &token, &widget_key(&id)).await;
    for _ in 0..60 {
        read(&app, WIDGET_ROUTE, &fast).await.assert(StatusCode::OK);
    }
    let held = read(&app, WIDGET_ROUTE, &fast).await;
    held.assert(StatusCode::TOO_MANY_REQUESTS);
    assert!(held.headers.contains_key("retry-after"));
    read(&app, list, &key).await.assert(StatusCode::OK);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_widget_has_the_numbers_of_the_overview(pool: PgPool) {
    let app = app(pool.clone());
    let (token, id) = admin(&pool, &app).await;
    run(&pool, "UPDATE users SET time_zone = 'UTC', language = 'de'").await;
    let (key, _) = make(&app, &token, &widget_key(&id)).await;
    let empty = read(&app, WIDGET_ROUTE, &key).await;
    empty.assert(StatusCode::OK);
    assert_eq!(empty.json["vehicle"], "Family car");
    for field in [
        "last_stop_date",
        "days_since_last_stop",
        "last_litres",
        "consumption_l_per_100km",
        "fuel_30_days",
        "next_due_title",
    ] {
        assert_eq!(empty.json[field], Value::Null, "{field}");
    }
    let now = OffsetDateTime::now_utc();
    stop(&app, &token, &id, now - Duration::days(14), "40", "1000").await;
    stop(&app, &token, &id, now - Duration::days(4), "41.2", "1600").await;
    let body = json!({ "kind": "task", "category": "service",
                       "due_date": (now + Duration::days(10)).date().to_string() });
    let plans = format!("/api/v1/vehicles/{id}/plans");
    post(&app, &plans, &token, &body)
        .await
        .assert(StatusCode::CREATED);
    let hidden = json!({ "kind": "task", "category": "insurance", "title": "Secret", "owner_only": true,
                         "due_date": (now + Duration::days(2)).date().to_string() });
    post(&app, &plans, &token, &hidden)
        .await
        .assert(StatusCode::CREATED);

    let found = read(&app, WIDGET_ROUTE, &key).await.json;
    let today = now.date();
    let overview = get_as(
        &format!("/api/v1/vehicles/{id}/summary?today={today}"),
        &token,
    )
    .send(&app)
    .await
    .json;
    let number = |value: &Value| value.as_str().unwrap().parse::<f64>().unwrap();
    assert_eq!(found["days_since_last_stop"], 4);
    assert_eq!(found["last_litres"], 41.2);
    assert_eq!(
        found["last_paid"],
        number(&overview["last_stop"]["paid_total"])
    );
    assert_eq!(found["last_price_per_l"], 1.7);
    assert_eq!(found["last_currency"], "CHF");
    let average = number(&overview["averages"]["l_per_100km"]);
    assert_eq!(found["consumption_l_per_100km"], average);
    assert_eq!(
        found["fuel_30_days"],
        number(&overview["last_30_days"]["paid_total"])
    );
    // Not asked for when the key was made: not told.
    assert_eq!(found["next_due_title"], Value::Null);

    let mut with_due = widget_key(&id);
    with_due["show_due"] = json!(true);
    let (key, _) = make(&app, &token, &with_due).await;
    let found = read(&app, WIDGET_ROUTE, &key).await.json;
    assert_eq!(found["next_due_title"], "Service");
    assert_eq!(found["next_due_in_days"], 10);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_inbox_tells_once_that_a_key_ends_and_that_it_has(pool: PgPool) {
    let app = app(pool.clone());
    let (token, id) = admin(&pool, &app).await;
    let (key, key_id) = make(&app, &token, &widget_key(&id)).await;
    let now = OffsetDateTime::now_utc();
    let tell = async |days: i64| {
        db::access_keys::tell(&pool, now + Duration::days(days))
            .await
            .unwrap()
    };
    let inbox = async || {
        let inbox = get_as("/api/v1/inbox", &token).send(&app).await.json;
        let entries = inbox["entries"].as_array().unwrap().clone();
        assert_eq!(inbox["unread"], entries.len());
        entries
            .into_iter()
            .map(|entry| (entry["kind"].clone(), entry["key"]["name"].clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(tell(350).await, 0);
    assert_eq!((tell(352).await, tell(353).await), (1, 0));
    assert_eq!(inbox().await, [(json!("key_expiring"), json!("Dashboard"))]);
    assert_eq!((tell(366).await, tell(367).await), (1, 0));
    assert_eq!(inbox().await, [(json!("key_expired"), json!("Dashboard"))]);
    // The clean-up of every hour leaves it.
    gefuel::jobs::purge(&pool).await.unwrap();
    assert_eq!(inbox().await.len(), 1);

    // Over, and renewed: the same key works again, and the entry is gone.
    run(
        &pool,
        "UPDATE access_keys SET expires_at = now() - interval '89 days'",
    )
    .await;
    gefuel::jobs::purge(&pool).await.unwrap();
    read(&app, WIDGET_ROUTE, &key)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    let renewed = post(&app, &format!("{KEYS}/{key_id}/renew"), &token, &json!({})).await;
    renewed.assert(StatusCode::OK);
    assert_eq!(renewed.json["expired"], false);
    read(&app, WIDGET_ROUTE, &key).await.assert(StatusCode::OK);
    assert_eq!(inbox().await, []);

    run(
        &pool,
        "UPDATE access_keys SET expires_at = now() - interval '91 days'",
    )
    .await;
    gefuel::jobs::purge(&pool).await.unwrap();
    let list = get_as(KEYS, &token).send(&app).await;
    assert_eq!(list.json, json!([]));
}
