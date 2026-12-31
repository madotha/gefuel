//! Vehicles, plates and the default vehicle (architecture, sections 4 and 7).
//!
//! Members are seeded directly in the database; the sharing API itself is tested
//! in `tests/server/sharing.rs`.
//! The access matrix walks every route below `/vehicles/{vehicle_id}` of the `OpenAPI`
//! document, so a new vehicle route must be added to [`VEHICLE_ROUTES`].

use crate::common;

use std::collections::BTreeSet;

use axum::{
    Router,
    http::{Method, StatusCode},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use common::{Call, NewUser, Reply, app, audit_actions, call, create_user, get_as, login, png};

const PASSWORD: &str = "correct horse battery";

/// What a route needs, as in the role table of section 7.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Need {
    Read,
    Write,
    Own,
    /// Leaving: every role but the owner (`409`: transfer it first).
    Leave,
}

/// A user's role for the vehicle in the matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    ReadOnly,
    Member,
    Owner,
}

impl Role {
    fn allows(self, need: Need) -> bool {
        match need {
            Need::Read | Need::Leave => true,
            Need::Write => self >= Role::Member,
            Need::Own => self == Role::Owner,
        }
    }
}

/// Every route below `/vehicles/{vehicle_id}` and what it needs.
const VEHICLE_ROUTES: &[(&str, &str, Need)] = &[
    ("GET", "/api/v1/vehicles/{vehicle_id}", Need::Read),
    ("PUT", "/api/v1/vehicles/{vehicle_id}", Need::Own),
    ("DELETE", "/api/v1/vehicles/{vehicle_id}", Need::Own),
    ("POST", "/api/v1/vehicles/{vehicle_id}/archive", Need::Own),
    (
        "POST",
        "/api/v1/vehicles/{vehicle_id}/reactivate",
        Need::Own,
    ),
    ("GET", "/api/v1/vehicles/{vehicle_id}/photo", Need::Read),
    ("PUT", "/api/v1/vehicles/{vehicle_id}/photo", Need::Own),
    ("DELETE", "/api/v1/vehicles/{vehicle_id}/photo", Need::Own),
    ("GET", "/api/v1/vehicles/{vehicle_id}/plates", Need::Read),
    ("POST", "/api/v1/vehicles/{vehicle_id}/plates", Need::Own),
    (
        "PUT",
        "/api/v1/vehicles/{vehicle_id}/plates/{plate_id}",
        Need::Own,
    ),
    (
        "DELETE",
        "/api/v1/vehicles/{vehicle_id}/plates/{plate_id}",
        Need::Own,
    ),
    (
        "GET",
        "/api/v1/vehicles/{vehicle_id}/fuel-stops",
        Need::Read,
    ),
    (
        "POST",
        "/api/v1/vehicles/{vehicle_id}/fuel-stops",
        Need::Write,
    ),
    (
        "GET",
        "/api/v1/vehicles/{vehicle_id}/fuel-stops/{stop_id}",
        Need::Read,
    ),
    (
        "PUT",
        "/api/v1/vehicles/{vehicle_id}/fuel-stops/{stop_id}",
        Need::Write,
    ),
    (
        "DELETE",
        "/api/v1/vehicles/{vehicle_id}/fuel-stops/{stop_id}",
        Need::Write,
    ),
    (
        "POST",
        "/api/v1/vehicles/{vehicle_id}/fuel-stops/{stop_id}/restore",
        Need::Write,
    ),
    (
        "POST",
        "/api/v1/vehicles/{vehicle_id}/fuel-stops/batch",
        Need::Write,
    ),
    (
        "POST",
        "/api/v1/vehicles/{vehicle_id}/fuel-stops/gaps",
        Need::Write,
    ),
    (
        "GET",
        "/api/v1/vehicles/{vehicle_id}/fuel-stops/months",
        Need::Read,
    ),
    ("POST", "/api/v1/vehicles/{vehicle_id}/costs", Need::Write),
    (
        "GET",
        "/api/v1/vehicles/{vehicle_id}/costs/{cost_id}",
        Need::Read,
    ),
    (
        "PUT",
        "/api/v1/vehicles/{vehicle_id}/costs/{cost_id}",
        Need::Write,
    ),
    (
        "DELETE",
        "/api/v1/vehicles/{vehicle_id}/costs/{cost_id}",
        Need::Write,
    ),
    (
        "POST",
        "/api/v1/vehicles/{vehicle_id}/costs/{cost_id}/restore",
        Need::Write,
    ),
    (
        "POST",
        "/api/v1/vehicles/{vehicle_id}/costs/batch",
        Need::Write,
    ),
    (
        "GET",
        "/api/v1/vehicles/{vehicle_id}/costs/years",
        Need::Read,
    ),
    ("GET", "/api/v1/vehicles/{vehicle_id}/plans", Need::Read),
    ("POST", "/api/v1/vehicles/{vehicle_id}/plans", Need::Write),
    (
        "GET",
        "/api/v1/vehicles/{vehicle_id}/plans/{plan_id}",
        Need::Read,
    ),
    (
        "PUT",
        "/api/v1/vehicles/{vehicle_id}/plans/{plan_id}",
        Need::Write,
    ),
    (
        "DELETE",
        "/api/v1/vehicles/{vehicle_id}/plans/{plan_id}",
        Need::Write,
    ),
    (
        "POST",
        "/api/v1/vehicles/{vehicle_id}/plans/{plan_id}/restore",
        Need::Write,
    ),
    (
        "PUT",
        "/api/v1/vehicles/{vehicle_id}/plans/{plan_id}/snooze",
        Need::Read,
    ),
    (
        "DELETE",
        "/api/v1/vehicles/{vehicle_id}/plans/{plan_id}/snooze",
        Need::Read,
    ),
    ("PUT", "/api/v1/vehicles/{vehicle_id}/reminders", Need::Read),
    ("PATCH", "/api/v1/vehicles/{vehicle_id}/board", Need::Read),
    ("GET", "/api/v1/vehicles/{vehicle_id}/history", Need::Read),
    (
        "GET",
        "/api/v1/vehicles/{vehicle_id}/history/months",
        Need::Read,
    ),
    (
        "GET",
        "/api/v1/vehicles/{vehicle_id}/export-costs.csv",
        Need::Read,
    ),
    (
        "POST",
        "/api/v1/vehicles/{vehicle_id}/export-costs.csv",
        Need::Read,
    ),
    ("GET", "/api/v1/vehicles/{vehicle_id}/summary", Need::Read),
    ("GET", "/api/v1/vehicles/{vehicle_id}/years", Need::Read),
    (
        "GET",
        "/api/v1/vehicles/{vehicle_id}/stats/consumption",
        Need::Read,
    ),
    (
        "GET",
        "/api/v1/vehicles/{vehicle_id}/stats/distance",
        Need::Read,
    ),
    (
        "GET",
        "/api/v1/vehicles/{vehicle_id}/stats/fuel-costs",
        Need::Read,
    ),
    (
        "GET",
        "/api/v1/vehicles/{vehicle_id}/stats/price",
        Need::Read,
    ),
    (
        "GET",
        "/api/v1/vehicles/{vehicle_id}/stats/savings",
        Need::Read,
    ),
    (
        "GET",
        "/api/v1/vehicles/{vehicle_id}/stats/stations",
        Need::Read,
    ),
    (
        "GET",
        "/api/v1/vehicles/{vehicle_id}/stats/stops",
        Need::Read,
    ),
    (
        "GET",
        "/api/v1/vehicles/{vehicle_id}/invitations",
        Need::Own,
    ),
    (
        "POST",
        "/api/v1/vehicles/{vehicle_id}/invitations",
        Need::Own,
    ),
    (
        "DELETE",
        "/api/v1/vehicles/{vehicle_id}/invitations/{invitation_id}",
        Need::Own,
    ),
    (
        "GET",
        "/api/v1/vehicles/{vehicle_id}/member-candidates",
        Need::Own,
    ),
    ("GET", "/api/v1/vehicles/{vehicle_id}/members", Need::Read),
    ("POST", "/api/v1/vehicles/{vehicle_id}/members", Need::Own),
    (
        "PUT",
        "/api/v1/vehicles/{vehicle_id}/members/{user_id}",
        Need::Own,
    ),
    (
        "DELETE",
        "/api/v1/vehicles/{vehicle_id}/members/{user_id}",
        Need::Own,
    ),
    ("POST", "/api/v1/vehicles/{vehicle_id}/leave", Need::Leave),
    ("POST", "/api/v1/vehicles/{vehicle_id}/transfer", Need::Own),
    ("GET", "/api/v1/vehicles/{vehicle_id}/stations", Need::Read),
    (
        "GET",
        "/api/v1/vehicles/{vehicle_id}/map-stations",
        Need::Read,
    ),
    (
        "GET",
        "/api/v1/vehicles/{vehicle_id}/map-stations/search",
        Need::Read,
    ),
    (
        "GET",
        "/api/v1/vehicles/{vehicle_id}/export.csv",
        Need::Read,
    ),
    (
        "POST",
        "/api/v1/vehicles/{vehicle_id}/export.csv",
        Need::Read,
    ),
];

/// The routes that change something and work with an archived vehicle, too. Every other one, also one that is
/// new, answers `409 vehicle_archived`: adding to this list is a decision.
const WORKS_IN_ARCHIVE: &[(&str, &str)] = &[
    ("POST", "/api/v1/vehicles/{vehicle_id}/reactivate"),
    ("DELETE", "/api/v1/vehicles/{vehicle_id}"),
    // Only to a lower role, as here.
    ("PUT", "/api/v1/vehicles/{vehicle_id}/members/{user_id}"),
    ("DELETE", "/api/v1/vehicles/{vehicle_id}/members/{user_id}"),
    (
        "DELETE",
        "/api/v1/vehicles/{vehicle_id}/invitations/{invitation_id}",
    ),
    ("POST", "/api/v1/vehicles/{vehicle_id}/leave"),
    // One's own settings.
    ("PUT", "/api/v1/vehicles/{vehicle_id}/reminders"),
    ("PATCH", "/api/v1/vehicles/{vehicle_id}/board"),
    (
        "PUT",
        "/api/v1/vehicles/{vehicle_id}/plans/{plan_id}/snooze",
    ),
    (
        "DELETE",
        "/api/v1/vehicles/{vehicle_id}/plans/{plan_id}/snooze",
    ),
    // They only read: the list of IDs is in the body.
    ("POST", "/api/v1/vehicles/{vehicle_id}/export.csv"),
    ("POST", "/api/v1/vehicles/{vehicle_id}/export-costs.csv"),
];

/// Reading works, but for the search for people to share it with.
const NOT_READ_IN_ARCHIVE: &str = "/api/v1/vehicles/{vehicle_id}/member-candidates";

/// The IDs a vehicle route may name.
struct Ids {
    vehicle: Uuid,
    plate: Uuid,
    stop: Uuid,
    cost: Uuid,
    plan: Uuid,
    /// A member of the vehicle.
    member: Uuid,
    /// An account without access to it.
    candidate: Uuid,
    invitation: Uuid,
}

/// A valid body for each route, so an allowed call succeeds.
fn body_for(method: &str, path: &str, ids: &Ids) -> Option<Value> {
    match (method, path) {
        ("POST", "/api/v1/vehicles/{vehicle_id}/invitations") => Some(json!({ "role": "member" })),
        ("POST", "/api/v1/vehicles/{vehicle_id}/members") => {
            Some(json!({ "user_id": ids.candidate, "role": "member" }))
        }
        ("PUT", "/api/v1/vehicles/{vehicle_id}/members/{user_id}") => {
            Some(json!({ "role": "read_only" }))
        }
        ("POST", "/api/v1/vehicles/{vehicle_id}/transfer") => {
            Some(json!({ "user_id": ids.member }))
        }
        ("PUT", "/api/v1/vehicles/{vehicle_id}") => Some(json!({
            "version": 1, "name": "Renamed", "vehicle_type": "van", "fuel_type": "diesel",
            "currency": "CHF"
        })),
        ("POST", "/api/v1/vehicles/{vehicle_id}/archive") => Some(json!({
            "version": 1, "reason": "other", "date": "2026-03-10"
        })),
        ("POST", "/api/v1/vehicles/{vehicle_id}/reactivate") => Some(json!({ "version": 1 })),
        ("POST", "/api/v1/vehicles/{vehicle_id}/plates") => Some(json!({ "plate": "NEW 1" })),
        ("PUT", "/api/v1/vehicles/{vehicle_id}/plates/{plate_id}") => {
            Some(json!({ "plate": "EDIT 1" }))
        }
        ("POST", "/api/v1/vehicles/{vehicle_id}/fuel-stops") => Some(json!({
            "occurred_at": "2026-03-09T08:00:00+01:00", "odometer_km": "10500", "volume_l": "40",
            "price_entry": "total", "pump_total": "80"
        })),
        ("POST", "/api/v1/vehicles/{vehicle_id}/fuel-stops/batch") => Some(json!({
            "action": "delete", "stops": [{ "id": ids.stop, "version": 1 }]
        })),
        ("POST", "/api/v1/vehicles/{vehicle_id}/fuel-stops/gaps") => Some(json!({
            "stops": [{ "id": ids.stop, "version": 1 }]
        })),
        ("POST", "/api/v1/vehicles/{vehicle_id}/export.csv") => Some(json!({ "ids": [ids.stop] })),
        ("POST", "/api/v1/vehicles/{vehicle_id}/costs") => Some(json!({
            "occurred_at": "2026-03-09T08:00:00+01:00", "category": "service", "amount": "80"
        })),
        ("POST", "/api/v1/vehicles/{vehicle_id}/plans") => Some(json!({
            "kind": "task", "category": "inspection", "due_date": "2027-03-08"
        })),
        ("PUT", "/api/v1/vehicles/{vehicle_id}/plans/{plan_id}") => Some(json!({
            "version": 1, "category": "inspection", "due_date": "2027-04-08"
        })),
        ("PUT", "/api/v1/vehicles/{vehicle_id}/plans/{plan_id}/snooze") => {
            let until = time::OffsetDateTime::now_utc().date() + time::Duration::days(30);
            Some(json!({ "until": until.to_string() }))
        }
        ("PUT", "/api/v1/vehicles/{vehicle_id}/reminders") => Some(json!({ "enabled": true })),
        ("PATCH", "/api/v1/vehicles/{vehicle_id}/board") => Some(json!({ "tiles": ["price"] })),
        ("PUT", "/api/v1/vehicles/{vehicle_id}/costs/{cost_id}") => Some(json!({
            "version": 1, "occurred_at": "2026-03-09T08:00:00+01:00", "category": "repair",
            "amount": "81"
        })),
        ("POST", "/api/v1/vehicles/{vehicle_id}/costs/batch") => Some(json!({
            "action": "delete", "costs": [{ "id": ids.cost, "version": 1 }]
        })),
        ("POST", "/api/v1/vehicles/{vehicle_id}/export-costs.csv") => {
            Some(json!({ "ids": [ids.cost] }))
        }
        ("PUT", "/api/v1/vehicles/{vehicle_id}/fuel-stops/{stop_id}") => Some(json!({
            "version": 1, "occurred_at": "2026-03-08T08:00:00+01:00", "odometer_km": "10100",
            "is_full": true, "missed_previous": false, "volume_l": "40", "price_entry": "total",
            "pump_total": "81", "paid_entry": "calculated", "currency": "CHF"
        })),
        _ => None,
    }
}

/// (method, route template) of every vehicle route in the generated document.
fn vehicle_routes_in_document() -> BTreeSet<(String, String)> {
    let doc = serde_json::to_value(gefuel::api::openapi()).unwrap();
    let mut found = BTreeSet::new();
    for (path, item) in doc["paths"].as_object().unwrap() {
        if !path.starts_with("/api/v1/vehicles/{vehicle_id}") {
            continue;
        }
        for method in item.as_object().unwrap().keys() {
            found.insert((method.to_ascii_uppercase(), path.clone()));
        }
    }
    found
}

/// The path of a call that succeeds with enough rights: IDs filled in, and the
/// query a route needs.
fn fill(template: &str, ids: &Ids) -> String {
    let path = template
        .replace("{vehicle_id}", &ids.vehicle.to_string())
        .replace("{plate_id}", &ids.plate.to_string())
        .replace("{stop_id}", &ids.stop.to_string())
        .replace("{cost_id}", &ids.cost.to_string())
        .replace("{plan_id}", &ids.plan.to_string())
        .replace("{user_id}", &ids.member.to_string())
        .replace("{invitation_id}", &ids.invitation.to_string());
    assert!(!path.contains('{'), "an ID is missing: {path}");
    if template.ends_with("/summary") {
        // The tiles that read more than the stops.
        path + "?today=2026-03-08&tiles=price,costs_year"
    } else if template.contains("/stats/") {
        path + "?today=2026-03-08"
    } else if template.ends_with("/map-stations") {
        path + "?south=47&west=8&north=48&east=9"
    } else if template.ends_with("/map-stations/search") {
        path + "?q=alpha"
    } else {
        path
    }
}

fn request(method: &str, path: &str, token: &str, body: Option<Value>) -> Call {
    let request = call(Method::from_bytes(method.as_bytes()).unwrap(), path).token(token);
    match body {
        // The one body that is no JSON.
        _ if method == "PUT" && path.ends_with("/photo") => request.bytes("image/png", &png(8)),
        Some(body) => request.json(&body),
        None => request,
    }
}

async fn send(app: &Router, method: &str, path: &str, token: &str, body: Option<Value>) -> Reply {
    request(method, path, token, body).send(app).await
}

async fn user(pool: &PgPool, name: &str) -> Uuid {
    create_user(pool, name, PASSWORD, NewUser::default()).await
}

/// A vehicle owned by `owner`, inserted directly (currency CHF, petrol).
async fn seed_vehicle(pool: &PgPool, owner: Uuid, name: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO vehicles (owner_id, name, fuel_type, currency)
         VALUES ($1, $2, 'petrol', 'CHF') RETURNING id",
    )
    .bind(owner)
    .bind(name)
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

async fn remove_member(pool: &PgPool, vehicle: Uuid, user: Uuid) {
    sqlx::query("DELETE FROM vehicle_members WHERE vehicle_id = $1 AND user_id = $2")
        .bind(vehicle)
        .bind(user)
        .execute(pool)
        .await
        .unwrap();
}

async fn seed_plate(pool: &PgPool, vehicle: Uuid, plate: &str, position: i16) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO vehicle_plates (vehicle_id, plate, position) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(vehicle)
    .bind(plate)
    .bind(position)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// 40 L for CHF 80 on 8 March 2026 at 10000 km.
async fn seed_stop(pool: &PgPool, vehicle: Uuid) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO fuel_stops (vehicle_id, occurred_at, local_date, utc_offset_minutes, odometer_km,
             volume_l, price_entry, pump_total, pump_price_per_l, paid_total, currency, fx_rate,
             fx_source, paid_total_vehicle)
         VALUES ($1, '2026-03-08T07:00Z', '2026-03-08', 60, 10000, 40, 'total', 80, 2, 80, 'CHF',
                 1, 'same', 80)
         RETURNING id",
    )
    .bind(vehicle)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A service for CHF 100 on 8 March 2026.
async fn seed_cost(pool: &PgPool, vehicle: Uuid) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO costs (vehicle_id, occurred_at, local_date, utc_offset_minutes, category, amount,
             currency, fx_rate, fx_source, amount_vehicle)
         VALUES ($1, '2026-03-08T07:00Z', '2026-03-08', 60, 'service', 100, 'CHF', 1, 'same', 100)
         RETURNING id",
    )
    .bind(vehicle)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// An inspection due on 8 March 2027.
async fn seed_plan(pool: &PgPool, vehicle: Uuid) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO plans (vehicle_id, kind, category, due_date, due_day, repeat_from)
         VALUES ($1, 'task', 'inspection', '2027-03-08', 8, 'done') RETURNING id",
    )
    .bind(vehicle)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn seed_photo(pool: &PgPool, vehicle: Uuid) {
    sqlx::query("INSERT INTO vehicle_photos (vehicle_id, picture) VALUES ($1, 'JPEG')")
        .bind(vehicle)
        .execute(pool)
        .await
        .unwrap();
}

/// An open invitation to the vehicle, by its owner.
async fn seed_invitation(pool: &PgPool, vehicle: Uuid, owner: Uuid) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO invitations (token_hash, kind, vehicle_id, role, created_by, expires_at)
         VALUES (sha256(uuid_send(gen_random_uuid())), 'vehicle', $1, 'member', $2,
                 now() + interval '7 days')
         RETURNING id",
    )
    .bind(vehicle)
    .bind(owner)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn default_vehicle(pool: &PgPool, user: Uuid) -> Option<Uuid> {
    sqlx::query_scalar("SELECT default_vehicle_id FROM users WHERE id = $1")
        .bind(user)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn set_default_vehicle(pool: &PgPool, user: Uuid, vehicle: Option<Uuid>) {
    sqlx::query("UPDATE users SET default_vehicle_id = $2 WHERE id = $1")
        .bind(user)
        .bind(vehicle)
        .execute(pool)
        .await
        .unwrap();
}

async fn create_vehicle(app: &Router, token: &str, body: Value) -> Reply {
    call(Method::POST, "/api/v1/vehicles")
        .token(token)
        .json(&body)
        .send(app)
        .await
}

fn field_codes(reply: &Reply) -> BTreeSet<(String, String)> {
    reply.json["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["field"].as_str().unwrap().to_owned(),
                e["code"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn id_of(reply: &Reply) -> Uuid {
    reply.json["id"].as_str().unwrap().parse().unwrap()
}

#[test]
fn every_vehicle_route_is_in_the_matrix() {
    let listed: BTreeSet<(String, String)> = VEHICLE_ROUTES
        .iter()
        .map(|(m, p, _)| ((*m).to_owned(), (*p).to_owned()))
        .collect();
    assert_eq!(
        vehicle_routes_in_document(),
        listed,
        "a vehicle route changed: add it to VEHICLE_ROUTES with what it needs"
    );
}

/// Section 7: no role 404, a role that is too low 403, else what the table
/// says; an instance admin who is not a member gets 404 like anyone else.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_access_matrix(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let member = user(&pool, "member").await;
    let reader = user(&pool, "reader").await;
    user(&pool, "stranger").await;
    let candidate = user(&pool, "candidate").await;
    // Both ways of sharing are on; what happens when they are off is tested in
    // `tests/server/sharing.rs`.
    sqlx::query("UPDATE instance_settings SET share_from_list = true")
        .execute(&pool)
        .await
        .unwrap();
    create_user(
        &pool,
        "admin",
        PASSWORD,
        NewUser {
            admin: true,
            ..NewUser::default()
        },
    )
    .await;
    let app = app(pool.clone());
    let actors = [
        ("stranger", None),
        ("admin", None),
        ("reader", Some(Role::ReadOnly)),
        ("member", Some(Role::Member)),
        ("owner", Some(Role::Owner)),
    ];
    let mut tokens = Vec::new();
    for (name, role) in actors {
        tokens.push((name, role, login(&app, name, PASSWORD).await));
    }

    for (method, template, need) in VEHICLE_ROUTES {
        for (name, role, token) in &tokens {
            // At most 20 open invitations per user.
            sqlx::query("DELETE FROM invitations")
                .execute(&pool)
                .await
                .unwrap();
            // A fresh vehicle for every call: a delete must not change the next one.
            let vehicle = seed_vehicle(&pool, owner, "Matrix").await;
            seed_member(&pool, vehicle, member, "member").await;
            seed_member(&pool, vehicle, reader, "read_only").await;
            let plate = seed_plate(&pool, vehicle, "ZH 1", 0).await;
            let stop = seed_stop(&pool, vehicle).await;
            seed_photo(&pool, vehicle).await;
            let ids = Ids {
                vehicle,
                plate,
                stop,
                cost: seed_cost(&pool, vehicle).await,
                plan: seed_plan(&pool, vehicle).await,
                member,
                candidate,
                invitation: seed_invitation(&pool, vehicle, owner).await,
            };
            let body = body_for(method, template, &ids);
            let reply = send(&app, method, &fill(template, &ids), token, body).await;
            let what = format!("{method} {template} as {name}");
            match role {
                None => {
                    assert_eq!(
                        reply.status,
                        StatusCode::NOT_FOUND,
                        "{what}: {}",
                        reply.json
                    );
                    assert_eq!(reply.code(), "not_found", "{what}");
                }
                Some(role) if !role.allows(*need) => {
                    assert_eq!(
                        reply.status,
                        StatusCode::FORBIDDEN,
                        "{what}: {}",
                        reply.json
                    );
                    assert_eq!(reply.code(), "forbidden", "{what}");
                }
                Some(Role::Owner) if *need == Need::Leave => {
                    assert_eq!(reply.status, StatusCode::CONFLICT, "{what}");
                    assert_eq!(reply.code(), "owner_cannot_leave", "{what}");
                }
                Some(_) => assert!(
                    reply.status.is_success(),
                    "{what}: {} {}",
                    reply.status,
                    reply.json
                ),
            }

            // A deleted vehicle is not found for anyone, the owner included.
            let gone = seed_vehicle(&pool, owner, "Gone").await;
            seed_member(&pool, gone, member, "member").await;
            seed_member(&pool, gone, reader, "read_only").await;
            seed_photo(&pool, gone).await;
            let gone_ids = Ids {
                vehicle: gone,
                plate: seed_plate(&pool, gone, "ZH 2", 0).await,
                stop: seed_stop(&pool, gone).await,
                cost: seed_cost(&pool, gone).await,
                plan: seed_plan(&pool, gone).await,
                member,
                candidate,
                invitation: seed_invitation(&pool, gone, owner).await,
            };
            sqlx::query("UPDATE vehicles SET deleted_at = now() WHERE id = $1")
                .bind(gone)
                .execute(&pool)
                .await
                .unwrap();
            // From another network: one has 600 requests per minute, and the table is that long.
            let reply = request(
                method,
                &fill(template, &gone_ids),
                token,
                body_for(method, template, &gone_ids),
            )
            .ip("192.0.2.11")
            .send(&app)
            .await;
            assert_eq!(
                reply.status,
                StatusCode::NOT_FOUND,
                "deleted vehicle: {what}"
            );
        }
    }

    // A vehicle ID that is no UUID, or an unknown one, is simply not found.
    let (_, _, owner_token) = &tokens[4];
    let unknown = format!("/api/v1/vehicles/{}", Uuid::now_v7());
    for path in ["/api/v1/vehicles/nope", unknown.as_str()] {
        let reply = get_as(path, owner_token).send(&app).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path}");
    }
}

/// The same walk with an archived vehicle: rights first, then the archive.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_access_matrix_of_an_archived_vehicle(pool: PgPool) {
    for (method, path) in WORKS_IN_ARCHIVE {
        let listed = VEHICLE_ROUTES
            .iter()
            .any(|(m, p, _)| (m, p) == (method, path));
        assert!(listed, "{method} {path} is no route");
    }
    let owner = user(&pool, "owner").await;
    let member = user(&pool, "member").await;
    let reader = user(&pool, "reader").await;
    user(&pool, "stranger").await;
    let candidate = user(&pool, "candidate").await;
    sqlx::query("UPDATE instance_settings SET share_from_list = true")
        .execute(&pool)
        .await
        .unwrap();
    let app = app(pool.clone());
    let mut tokens = Vec::new();
    for (name, role) in [
        ("stranger", None),
        ("reader", Some(Role::ReadOnly)),
        ("member", Some(Role::Member)),
        ("owner", Some(Role::Owner)),
    ] {
        tokens.push((name, role, login(&app, name, PASSWORD).await));
    }
    for (method, template, need) in VEHICLE_ROUTES {
        for (name, role, token) in &tokens {
            sqlx::query("DELETE FROM invitations")
                .execute(&pool)
                .await
                .unwrap();
            let vehicle = seed_vehicle(&pool, owner, "Archive").await;
            seed_member(&pool, vehicle, member, "member").await;
            seed_member(&pool, vehicle, reader, "read_only").await;
            seed_photo(&pool, vehicle).await;
            let ids = Ids {
                vehicle,
                plate: seed_plate(&pool, vehicle, "ZH 1", 0).await,
                stop: seed_stop(&pool, vehicle).await,
                cost: seed_cost(&pool, vehicle).await,
                plan: seed_plan(&pool, vehicle).await,
                member,
                candidate,
                invitation: seed_invitation(&pool, vehicle, owner).await,
            };
            // The day of the stop; the new stop of `body_for` is from the day after.
            sqlx::query(
                "UPDATE vehicles SET archived_on = '2026-03-08', archived_at = now(),
                     archive_reason = 'sold' WHERE id = $1",
            )
            .bind(vehicle)
            .execute(&pool)
            .await
            .unwrap();
            let body = body_for(method, template, &ids);
            let reply = send(&app, method, &fill(template, &ids), token, body).await;
            let what = format!(
                "{method} {template} as {name}: {} {}",
                reply.status, reply.json
            );
            let works = if *method == "GET" {
                *template != NOT_READ_IN_ARCHIVE
            } else {
                WORKS_IN_ARCHIVE.contains(&(*method, *template))
            };
            match role {
                None => assert_eq!(reply.status, StatusCode::NOT_FOUND, "{what}"),
                Some(role) if !role.allows(*need) => {
                    assert_eq!(reply.status, StatusCode::FORBIDDEN, "{what}");
                }
                Some(_) if !works => {
                    assert_eq!(reply.status, StatusCode::CONFLICT, "{what}");
                    assert_eq!(reply.code(), "vehicle_archived", "{what}");
                }
                Some(Role::Owner) if *need == Need::Leave => {
                    assert_eq!(reply.code(), "owner_cannot_leave", "{what}");
                }
                Some(_) => assert!(reply.status.is_success(), "{what}"),
            }
        }
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn child_ids_of_another_vehicle_are_not_found(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let a = seed_vehicle(&pool, owner, "A").await;
    let b = seed_vehicle(&pool, owner, "B").await;
    let plate_of_b = seed_plate(&pool, b, "B 1", 0).await;
    let app = app(pool.clone());
    let token = login(&app, "owner", PASSWORD).await;
    // An invitation to B and a member of B are nothing to A.
    let member = user(&pool, "member").await;
    seed_member(&pool, b, member, "member").await;
    let invitation = seed_invitation(&pool, b, owner).await;
    for (method, path, body) in [
        ("DELETE", format!("invitations/{invitation}"), None),
        ("DELETE", format!("members/{member}"), None),
        (
            "PUT",
            format!("members/{member}"),
            Some(json!({ "role": "read_only" })),
        ),
    ] {
        send(
            &app,
            method,
            &format!("/api/v1/vehicles/{a}/{path}"),
            &token,
            body,
        )
        .await
        .assert(StatusCode::NOT_FOUND);
    }
    let kept: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM vehicle_members WHERE role = 'member'),
                (SELECT count(*) FROM invitations WHERE revoked_at IS NULL)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(kept, (1, 1));
    let path = format!("/api/v1/vehicles/{a}/plates/{plate_of_b}");
    let reply = send(&app, "PUT", &path, &token, Some(json!({ "plate": "X" }))).await;
    reply.assert(StatusCode::NOT_FOUND);
    let reply = send(&app, "DELETE", &path, &token, None).await;
    reply.assert(StatusCode::NOT_FOUND);
    let plate: String = sqlx::query_scalar("SELECT plate FROM vehicle_plates WHERE id = $1")
        .bind(plate_of_b)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(plate, "B 1", "the plate of vehicle B is untouched");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_list_has_owned_and_shared_vehicles_with_the_role(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let member = user(&pool, "member").await;
    user(&pool, "stranger").await;
    create_user(
        &pool,
        "admin",
        PASSWORD,
        NewUser {
            admin: true,
            ..NewUser::default()
        },
    )
    .await;
    let golf = seed_vehicle(&pool, owner, "Golf").await;
    let alto = seed_vehicle(&pool, owner, "alto").await;
    let deleted = seed_vehicle(&pool, owner, "Deleted").await;
    sqlx::query("UPDATE vehicles SET deleted_at = now() WHERE id = $1")
        .bind(deleted)
        .execute(&pool)
        .await
        .unwrap();
    seed_member(&pool, golf, member, "read_only").await;
    seed_plate(&pool, golf, "ZH 2", 1).await;
    seed_plate(&pool, golf, "ZH 1", 0).await;
    let mine = seed_vehicle(&pool, member, "Mine").await;
    let app = app(pool.clone());

    let token = login(&app, "owner", PASSWORD).await;
    let reply = get_as("/api/v1/vehicles", &token).send(&app).await;
    reply.assert(StatusCode::OK);
    let names: Vec<&str> = reply
        .json
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["alto", "Golf"],
        "by name, deleted vehicles left out"
    );
    assert_eq!(reply.json[0]["id"], alto.to_string());
    assert_eq!(reply.json[1]["role"], "owner");
    assert_eq!(reply.json[1]["plates"][0]["plate"], "ZH 1");
    assert_eq!(reply.json[1]["plates"][1]["plate"], "ZH 2");

    let token = login(&app, "member", PASSWORD).await;
    let reply = get_as("/api/v1/vehicles", &token).send(&app).await;
    let vehicles = reply.json.as_array().unwrap();
    assert_eq!(vehicles.len(), 2);
    assert_eq!(vehicles[0]["id"], golf.to_string());
    assert_eq!(vehicles[0]["role"], "read_only");
    assert_eq!(vehicles[0]["owner_display_name"], "owner");
    assert_eq!(vehicles[0]["plates"].as_array().unwrap().len(), 2);
    assert_eq!(vehicles[1]["id"], mine.to_string());
    assert_eq!(vehicles[1]["role"], "owner");

    // A user without a vehicle, and an admin who is no member, see an empty list.
    for name in ["stranger", "admin"] {
        let token = login(&app, name, PASSWORD).await;
        let reply = get_as("/api/v1/vehicles", &token).send(&app).await;
        reply.assert(StatusCode::OK);
        assert_eq!(reply.json, json!([]), "{name}");
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_new_vehicle_takes_the_currency_of_the_user_else_the_instance(pool: PgPool) {
    let me = user(&pool, "driver").await;
    let app = app(pool.clone());
    let token = login(&app, "driver", PASSWORD).await;

    let reply = create_vehicle(
        &app,
        &token,
        json!({ "name": "  First  ", "fuel_type": "petrol" }),
    )
    .await;
    reply.assert(StatusCode::CREATED);
    assert_eq!(reply.json["name"], "First");
    assert_eq!(reply.json["currency"], "EUR", "the instance default");
    assert_eq!(reply.json["role"], "owner");
    assert_eq!(reply.json["version"], 1);
    assert_eq!(reply.json["plates"], json!([]));
    assert_eq!(reply.json["tank_capacity_l"], Value::Null);

    sqlx::query("UPDATE instance_settings SET default_currency = 'CHF'")
        .execute(&pool)
        .await
        .unwrap();
    let reply = create_vehicle(
        &app,
        &token,
        json!({ "name": "Second", "fuel_type": "diesel" }),
    )
    .await;
    assert_eq!(reply.json["currency"], "CHF");

    call(Method::PATCH, "/api/v1/me")
        .token(&token)
        .json(&json!({ "default_currency": "JPY" }))
        .send(&app)
        .await
        .assert(StatusCode::OK);
    let reply = create_vehicle(&app, &token, json!({ "name": "Third", "fuel_type": "lpg" })).await;
    assert_eq!(reply.json["currency"], "JPY");
    assert_eq!(reply.json["purchase_full_tank"], false);

    let reply = create_vehicle(
        &app,
        &token,
        json!({
            "name": "Full", "fuel_type": "cng", "currency": "GBP", "tank_capacity_l": "45.50",
            "purchase_date": "2019-05-01", "purchase_odometer_km": "12000.5",
            "purchase_full_tank": true
        }),
    )
    .await;
    reply.assert(StatusCode::CREATED);
    assert_eq!(reply.json["currency"], "GBP");
    assert_eq!(reply.json["fuel_type"], "cng");
    assert_eq!(reply.json["tank_capacity_l"], "45.5");
    assert_eq!(reply.json["purchase_date"], "2019-05-01");
    assert_eq!(reply.json["purchase_odometer_km"], "12000.5");
    assert_eq!(reply.json["purchase_full_tank"], true);
    let id = id_of(&reply);
    let read = get_as(&format!("/api/v1/vehicles/{id}"), &token)
        .send(&app)
        .await;
    read.assert(StatusCode::OK);
    assert_eq!(read.json, reply.json);

    let owner: Uuid = sqlx::query_scalar("SELECT owner_id FROM vehicles WHERE id = $1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(owner, me);
    // The audit log names the vehicle by ID only: admins must not see its contents.
    let detail: Value = sqlx::query_scalar(
        "SELECT detail FROM audit_log WHERE action = 'vehicle_created' AND target_id = $1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(detail, json!({}));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn vehicle_fields_are_checked(pool: PgPool) {
    user(&pool, "driver").await;
    let app = app(pool.clone());
    let token = login(&app, "driver", PASSWORD).await;
    let reply = create_vehicle(
        &app,
        &token,
        json!({
            "name": "   ", "fuel_type": "petrol", "currency": "XXX", "tank_capacity_l": "0",
            "purchase_date": "2019-02-30", "purchase_odometer_km": "1.25"
        }),
    )
    .await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        field_codes(&reply),
        BTreeSet::from([
            ("name".into(), "required".into()),
            ("currency".into(), "unknown_currency".into()),
            ("tank_capacity_l".into(), "out_of_range".into()),
            ("purchase_date".into(), "invalid".into()),
            ("purchase_odometer_km".into(), "too_many_decimals".into()),
        ])
    );
    let reply = create_vehicle(
        &app,
        &token,
        json!({
            "name": "x".repeat(101), "fuel_type": "petrol", "tank_capacity_l": "1000.01",
            "purchase_date": "1885-12-31", "purchase_odometer_km": "-1"
        }),
    )
    .await;
    assert_eq!(
        field_codes(&reply),
        BTreeSet::from([
            ("name".into(), "too_long".into()),
            ("tank_capacity_l".into(), "out_of_range".into()),
            ("purchase_date".into(), "out_of_range".into()),
            ("purchase_odometer_km".into(), "invalid".into()),
        ])
    );
    let reply = create_vehicle(
        &app,
        &token,
        json!({ "name": "A\u{202e}B", "fuel_type": "petrol" }),
    )
    .await;
    assert_eq!(
        field_codes(&reply),
        BTreeSet::from([("name".into(), "invalid".into())])
    );
    // An unknown fuel type or field is refused as a whole.
    for body in [
        json!({ "name": "A", "fuel_type": "electric" }),
        json!({ "name": "A", "fuel_type": "petrol", "vehicle_kind": "spaceship" }),
        json!({ "name": "A", "fuel_type": "petrol", "vehicle_type": "tractor" }),
        json!({ "name": "A", "fuel_type": "petrol", "owner_id": Uuid::now_v7() }),
    ] {
        let reply = create_vehicle(&app, &token, body).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM vehicles")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_edit_needs_the_current_version(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    seed_plate(&pool, vehicle, "ZH 1", 0).await;
    let app = app(pool.clone());
    let token = login(&app, "owner", PASSWORD).await;
    let path = format!("/api/v1/vehicles/{vehicle}");
    let edit = |version: i64, name: &str| {
        json!({
            "version": version, "name": name, "vehicle_kind": "motorbike", "fuel_type": "diesel",
            "currency": "CHF",
            "tank_capacity_l": "50", "purchase_date": null
        })
    };

    let reply = send(&app, "PUT", &path, &token, Some(edit(1, "Golf GTD"))).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["version"], 2);
    assert_eq!(reply.json["name"], "Golf GTD");
    assert_eq!(reply.json["fuel_type"], "diesel");
    assert_eq!(reply.json["tank_capacity_l"], "50");
    assert_eq!(reply.json["plates"][0]["plate"], "ZH 1");

    // An app that does not know the switch leaves it as it is.
    let mut with_switch = edit(2, "Golf GTD");
    with_switch["purchase_full_tank"] = json!(true);
    let reply = send(&app, "PUT", &path, &token, Some(with_switch)).await;
    assert_eq!(reply.json["purchase_full_tank"], true);
    let reply = send(&app, "PUT", &path, &token, Some(edit(3, "Golf"))).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["purchase_full_tank"], true);

    // Someone who read version 1 gets the vehicle as it is now.
    let reply = send(&app, "PUT", &path, &token, Some(edit(1, "Stale"))).await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "version_conflict");
    assert_eq!(reply.json["current"]["version"], 4);
    assert_eq!(reply.json["current"]["name"], "Golf");
    assert_eq!(reply.json["current"]["plates"][0]["plate"], "ZH 1");

    // Nothing changed: no new version, no audit entry.
    let reply = send(&app, "PUT", &path, &token, Some(edit(4, "Golf"))).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["version"], 4);

    let details: Vec<Value> = sqlx::query_scalar(
        "SELECT detail FROM audit_log WHERE action = 'vehicle_updated' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        details,
        [
            json!({ "fields": ["name", "vehicle_kind", "fuel_type", "tank_capacity_l"] }),
            json!({ "fields": ["purchase_full_tank"] }),
            json!({ "fields": ["name"] })
        ]
    );
}

/// Every kind and the coarse type a client of 0.2.0 is shown for it.
const KINDS: [(&str, &str); 15] = [
    ("car", "car"),
    ("compact", "car"),
    ("sedan", "car"),
    ("estate", "car"),
    ("suv", "car"),
    ("convertible", "car"),
    ("minivan", "car"),
    ("pickup", "car"),
    ("van", "van"),
    ("camper", "van"),
    ("truck", "other"),
    ("tractor", "other"),
    ("motorbike", "motorbike"),
    ("moped", "moped"),
    ("other", "other"),
];

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_vehicle_has_a_kind(pool: PgPool) {
    user(&pool, "driver").await;
    let app = app(pool.clone());
    let token = login(&app, "driver", PASSWORD).await;
    let reply = create_vehicle(&app, &token, json!({ "name": "A", "fuel_type": "petrol" })).await;
    reply.assert(StatusCode::CREATED);
    assert_eq!(reply.json["vehicle_kind"], "car", "left out: a car");
    for (kind, coarse) in KINDS {
        let reply = create_vehicle(
            &app,
            &token,
            json!({ "name": kind, "fuel_type": "petrol", "vehicle_kind": kind }),
        )
        .await;
        reply.assert(StatusCode::CREATED);
        let created = &reply.json;
        assert_eq!(created["vehicle_kind"], kind);
        assert_eq!(created["vehicle_type"], coarse, "{kind}");
        let path = format!("/api/v1/vehicles/{}", id_of(&reply));
        let shown = get_as(&path, &token).send(&app).await;
        assert_eq!(shown.json["vehicle_kind"], kind);
        assert_eq!(shown.json["vehicle_type"], coarse, "{kind}");
        // An edit must say it, so nothing resets it unnoticed.
        let edit = json!({ "version": 1, "name": kind, "fuel_type": "petrol", "currency": "EUR" });
        let reply = send(&app, "PUT", &path, &token, Some(edit)).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            field_codes(&reply),
            BTreeSet::from([("vehicle_kind".into(), "required".into())])
        );
    }
    let list = get_as("/api/v1/vehicles", &token).send(&app).await;
    let listed: BTreeSet<_> = list
        .json
        .as_array()
        .unwrap()
        .iter()
        .map(|vehicle| vehicle["vehicle_kind"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(listed.len(), KINDS.len());
}

/// The app of 0.2.0 may still be open or cached on a phone after the update. It
/// sends `vehicle_type` and knows its five values only.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_client_of_0_2_0_keeps_a_kind_it_does_not_know(pool: PgPool) {
    user(&pool, "driver").await;
    let app = app(pool.clone());
    let token = login(&app, "driver", PASSWORD).await;
    for coarse in ["car", "motorbike", "moped", "van", "other"] {
        let body = json!({ "name": coarse, "fuel_type": "petrol", "vehicle_type": coarse });
        let reply = create_vehicle(&app, &token, body).await;
        reply.assert(StatusCode::CREATED);
        assert_eq!(reply.json["vehicle_kind"], coarse);
    }

    let body = json!({ "name": "A", "fuel_type": "petrol", "vehicle_kind": "camper" });
    let reply = create_vehicle(&app, &token, body).await;
    reply.assert(StatusCode::CREATED);
    let path = format!("/api/v1/vehicles/{}", id_of(&reply));
    let currency = reply.json["currency"].clone();
    let old_edit = |version: i64, name: &str, coarse: &str| {
        json!({
            "version": version, "name": name, "vehicle_type": coarse, "fuel_type": "petrol",
            "currency": currency
        })
    };
    // Another field: the type goes back as it was shown, the kind stays.
    let reply = send(&app, "PUT", &path, &token, Some(old_edit(1, "B", "van"))).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["name"], "B");
    assert_eq!(reply.json["vehicle_kind"], "camper");
    // Another type was chosen there: that counts.
    let reply = send(&app, "PUT", &path, &token, Some(old_edit(2, "B", "moped"))).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["vehicle_kind"], "moped");
    // Both fields: the kind counts.
    let mut both = old_edit(3, "B", "moped");
    both["vehicle_kind"] = json!("tractor");
    let reply = send(&app, "PUT", &path, &token, Some(both)).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["vehicle_kind"], "tractor");
    assert_eq!(reply.json["vehicle_type"], "other");

    let details: Vec<Value> = sqlx::query_scalar(
        "SELECT detail FROM audit_log WHERE action = 'vehicle_updated' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        details,
        [
            json!({ "fields": ["name"] }),
            json!({ "fields": ["vehicle_kind"] }),
            json!({ "fields": ["vehicle_kind"] })
        ]
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn another_fuel_can_have_a_name(pool: PgPool) {
    user(&pool, "driver").await;
    let app = app(pool.clone());
    let token = login(&app, "driver", PASSWORD).await;
    let body = |fuel: &str, other: Value| json!({ "name": "A", "fuel_type": fuel, "fuel_type_other": other });
    for (fuel, typed, code) in [
        ("petrol", json!("E85"), "not_allowed"),
        ("other", json!("x".repeat(51)), "too_long"),
        ("other", json!("E\u{200b}85"), "invalid"),
    ] {
        let reply = create_vehicle(&app, &token, body(fuel, typed)).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            field_codes(&reply),
            BTreeSet::from([("fuel_type_other".into(), code.into())])
        );
    }
    for (fuel, typed, stored) in [
        ("other", Value::Null, Value::Null),
        ("other", json!("  "), Value::Null),
        ("petrol", json!(" "), Value::Null),
        (
            "other",
            json!("\u{e4}".repeat(50)),
            json!("\u{e4}".repeat(50)),
        ),
        ("other", json!(" HVO100 "), json!("HVO100")),
    ] {
        let reply = create_vehicle(&app, &token, body(fuel, typed)).await;
        reply.assert(StatusCode::CREATED);
        assert_eq!(reply.json["fuel_type_other"], stored);
    }

    let made = create_vehicle(&app, &token, body("other", json!("E85"))).await;
    let id = id_of(&made);
    let path = format!("/api/v1/vehicles/{id}");
    let edit = |version: i64, fuel: &str, other: Value| {
        json!({
            "version": version, "name": "A", "vehicle_type": "car", "fuel_type": fuel,
            "fuel_type_other": other, "currency": "EUR"
        })
    };
    let reply = send(
        &app,
        "PUT",
        &path,
        &token,
        Some(edit(1, "other", json!("E10"))),
    )
    .await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["fuel_type_other"], "E10");
    let reply = send(
        &app,
        "PUT",
        &path,
        &token,
        Some(edit(1, "other", json!("B7"))),
    )
    .await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.json["current"]["fuel_type_other"], "E10");
    let reply = send(
        &app,
        "PUT",
        &path,
        &token,
        Some(edit(2, "diesel", json!("E10"))),
    )
    .await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    let reply = send(
        &app,
        "PUT",
        &path,
        &token,
        Some(edit(2, "diesel", Value::Null)),
    )
    .await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["fuel_type_other"], Value::Null);
    let details: Vec<Value> = sqlx::query_scalar(
        "SELECT detail FROM audit_log WHERE action = 'vehicle_updated' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        details,
        [
            json!({ "fields": ["fuel_type_other"] }),
            json!({ "fields": ["fuel_type", "fuel_type_other"] })
        ]
    );

    // The database keeps the same rules.
    for change in [
        "fuel_type_other = 'E85'",
        "fuel_type = 'other', fuel_type_other = ''",
        "fuel_type = 'other', fuel_type_other = repeat('x', 51)",
        "vehicle_type = 'tractor'",
        "vehicle_type = NULL",
        "vehicle_kind = 'spaceship'",
        "vehicle_kind = 'car'",
        "vehicle_kind = 'camper'",
        "vehicle_type = 'moped', vehicle_kind = 'estate'",
    ] {
        let refused = sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE vehicles SET {change} WHERE id = $1"
        )))
        .bind(id)
        .execute(&pool)
        .await;
        assert!(refused.is_err(), "{change}");
    }
}

/// With stops it is locked: see `tests/server/fuel_stops.rs`.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_currency_changes_while_the_vehicle_has_no_stops(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    let app = app(pool.clone());
    let token = login(&app, "owner", PASSWORD).await;
    let path = format!("/api/v1/vehicles/{vehicle}");
    let reply = send(
        &app,
        "PUT",
        &path,
        &token,
        Some(json!({ "version": 1, "name": "Golf", "vehicle_type": "car", "fuel_type": "petrol", "currency": "EUR" })),
    )
    .await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["currency"], "EUR");
    let reply = send(
        &app,
        "PUT",
        &path,
        &token,
        Some(json!({ "version": 2, "name": "Golf", "vehicle_type": "car", "fuel_type": "petrol", "currency": "eur" })),
    )
    .await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        field_codes(&reply),
        BTreeSet::from([("currency".into(), "unknown_currency".into())])
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_deleted_vehicle_disappears_for_everyone(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let member = user(&pool, "member").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    seed_member(&pool, vehicle, member, "member").await;
    // An open vehicle invitation (the sharing API comes later) ends with the vehicle.
    sqlx::query(
        "INSERT INTO invitations (token_hash, kind, vehicle_id, role, created_by, expires_at)
         VALUES ($1, 'vehicle', $2, 'member', $3, now() + interval '7 days')",
    )
    .bind(vec![7_u8; 32])
    .bind(vehicle)
    .bind(owner)
    .execute(&pool)
    .await
    .unwrap();
    let app = app(pool.clone());
    let owner_token = login(&app, "owner", PASSWORD).await;
    let member_token = login(&app, "member", PASSWORD).await;
    let path = format!("/api/v1/vehicles/{vehicle}");

    send(&app, "DELETE", &path, &owner_token, None)
        .await
        .assert(StatusCode::NO_CONTENT);
    for token in [&owner_token, &member_token] {
        get_as(&path, token)
            .send(&app)
            .await
            .assert(StatusCode::NOT_FOUND);
        let list = get_as("/api/v1/vehicles", token).send(&app).await;
        assert_eq!(list.json, json!([]));
    }
    send(&app, "DELETE", &path, &owner_token, None)
        .await
        .assert(StatusCode::NOT_FOUND);

    let (deleted, version): (bool, i32) =
        sqlx::query_as("SELECT deleted_at IS NOT NULL, version FROM vehicles WHERE id = $1")
            .bind(vehicle)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(deleted, "soft delete: the row stays until it is purged");
    assert_eq!(version, 2);
    let open: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM invitations WHERE vehicle_id = $1 AND revoked_at IS NULL",
    )
    .bind(vehicle)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(open, 0);
    let detail: Value =
        sqlx::query_scalar("SELECT detail FROM audit_log WHERE action = 'vehicle_deleted'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(detail, json!({ "invitations_revoked": 1 }));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn plates_are_added_changed_ordered_and_removed(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    let app = app(pool.clone());
    let token = login(&app, "owner", PASSWORD).await;
    let plates = format!("/api/v1/vehicles/{vehicle}/plates");

    let first = send(
        &app,
        "POST",
        &plates,
        &token,
        Some(json!({ "plate": " zh  123 ", "note": "Summer" })),
    )
    .await;
    first.assert(StatusCode::CREATED);
    assert_eq!(first.json["plate"], "ZH 123");
    assert_eq!(first.json["note"], "Summer");
    assert_eq!(first.json["position"], 0);
    let second = send(
        &app,
        "POST",
        &plates,
        &token,
        Some(json!({ "plate": "ZH 456", "note": "" })),
    )
    .await;
    assert_eq!(second.json["position"], 1);
    assert_eq!(second.json["note"], Value::Null);
    let third = send(
        &app,
        "POST",
        &plates,
        &token,
        Some(json!({ "plate": "ZH 789" })),
    )
    .await;
    assert_eq!(third.json["position"], 2);

    // The same plate twice is one plate.
    let reply = send(
        &app,
        "POST",
        &plates,
        &token,
        Some(json!({ "plate": "Zh 123" })),
    )
    .await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        field_codes(&reply),
        BTreeSet::from([("plate".into(), "taken".into())])
    );
    for (body, field, code) in [
        (json!({ "plate": "  " }), "plate", "required"),
        (json!({ "plate": "A".repeat(21) }), "plate", "too_long"),
        (json!({ "plate": "A\u{200b}B" }), "plate", "invalid"),
        (
            json!({ "plate": "AB", "note": "n".repeat(101) }),
            "note",
            "too_long",
        ),
    ] {
        let reply = send(&app, "POST", &plates, &token, Some(body)).await;
        assert_eq!(
            field_codes(&reply),
            BTreeSet::from([(field.into(), code.into())])
        );
    }

    // Move the last plate to the top and rename it.
    let third_id = id_of(&third);
    let reply = send(
        &app,
        "PUT",
        &format!("{plates}/{third_id}"),
        &token,
        Some(json!({ "plate": "ZH 790", "position": 0 })),
    )
    .await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["plate"], "ZH 790");
    assert_eq!(reply.json["position"], 0);
    // A rename to another plate of the vehicle is refused.
    let reply = send(
        &app,
        "PUT",
        &format!("{plates}/{third_id}"),
        &token,
        Some(json!({ "plate": "ZH 456" })),
    )
    .await;
    assert_eq!(
        field_codes(&reply),
        BTreeSet::from([("plate".into(), "taken".into())])
    );

    let list = get_as(&plates, &token).send(&app).await;
    let order: Vec<(&str, i64)> = list
        .json
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["plate"].as_str().unwrap(),
                p["position"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(order, [("ZH 790", 0), ("ZH 123", 1), ("ZH 456", 2)]);

    // Removing one closes the gap.
    send(
        &app,
        "DELETE",
        &format!("{plates}/{}", id_of(&first)),
        &token,
        None,
    )
    .await
    .assert(StatusCode::NO_CONTENT);
    let list = get_as(&plates, &token).send(&app).await;
    let order: Vec<(&str, i64)> = list
        .json
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["plate"].as_str().unwrap(),
                p["position"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(order, [("ZH 790", 0), ("ZH 456", 1)]);

    // At most 10 plates.
    for n in 0..8 {
        send(
            &app,
            "POST",
            &plates,
            &token,
            Some(json!({ "plate": format!("P {n}") })),
        )
        .await
        .assert(StatusCode::CREATED);
    }
    let reply = send(
        &app,
        "POST",
        &plates,
        &token,
        Some(json!({ "plate": "ONE MORE" })),
    )
    .await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "too_many_plates");
    assert!(
        audit_actions(&pool)
            .await
            .contains(&"vehicle_updated".to_owned())
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_owner_is_never_a_member_and_cannot_be_deleted(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let other = user(&pool, "other").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    let error = sqlx::query(
        "INSERT INTO vehicle_members (vehicle_id, user_id, role) VALUES ($1, $2, 'member')",
    )
    .bind(vehicle)
    .bind(owner)
    .execute(&pool)
    .await
    .unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().code().as_deref(),
        Some("23514")
    );
    // A transfer to a member must end the membership first.
    seed_member(&pool, vehicle, other, "member").await;
    let error = sqlx::query("UPDATE vehicles SET owner_id = $2 WHERE id = $1")
        .bind(vehicle)
        .bind(other)
        .execute(&pool)
        .await
        .unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().code().as_deref(),
        Some("23514")
    );
    // A user who owns vehicles cannot be deleted (section 7); a member can.
    let error = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap_err();
    // `ON DELETE RESTRICT` answers with restrict_violation.
    assert_eq!(
        error.as_database_error().unwrap().code().as_deref(),
        Some("23001"),
        "{error:?}"
    );
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(other)
        .execute(&pool)
        .await
        .unwrap();
}

async fn me(app: &Router, token: &str) -> Value {
    let reply = get_as("/api/v1/me", token).send(app).await;
    reply.assert(StatusCode::OK);
    reply.json
}

async fn patch_me(app: &Router, token: &str, body: Value) -> Reply {
    call(Method::PATCH, "/api/v1/me")
        .token(token)
        .json(&body)
        .send(app)
        .await
}

/// A user needs no vehicle; the first vehicle becomes the default by itself, a second
/// one does not take its place.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_first_vehicle_becomes_the_default(pool: PgPool) {
    user(&pool, "driver").await;
    let app = app(pool.clone());
    let token = login(&app, "driver", PASSWORD).await;
    let reply = me(&app, &token).await;
    assert_eq!(reply["default_vehicle_id"], Value::Null);
    assert_eq!(reply["default_currency"], Value::Null);
    // What a new vehicle gets then, for the form to prefill.
    let instance: String = sqlx::query_scalar("SELECT default_currency FROM instance_settings")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(reply["instance_currency"], instance.trim());

    let first = id_of(
        &create_vehicle(
            &app,
            &token,
            json!({ "name": "First", "fuel_type": "petrol" }),
        )
        .await,
    );
    assert_eq!(
        me(&app, &token).await["default_vehicle_id"],
        first.to_string()
    );
    create_vehicle(
        &app,
        &token,
        json!({ "name": "Second", "fuel_type": "petrol" }),
    )
    .await;
    assert_eq!(
        me(&app, &token).await["default_vehicle_id"],
        first.to_string()
    );
}

/// Deleting the default vehicle: the only remaining vehicle takes its place, with
/// several none is chosen.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_deleted_default_falls_back_to_the_only_vehicle_left(pool: PgPool) {
    let driver = user(&pool, "driver").await;
    let a = seed_vehicle(&pool, driver, "A").await;
    let b = seed_vehicle(&pool, driver, "B").await;
    let c = seed_vehicle(&pool, driver, "C").await;
    assert_eq!(default_vehicle(&pool, driver).await, Some(a));
    let app = app(pool.clone());
    let token = login(&app, "driver", PASSWORD).await;

    send(
        &app,
        "DELETE",
        &format!("/api/v1/vehicles/{a}"),
        &token,
        None,
    )
    .await
    .assert(StatusCode::NO_CONTENT);
    assert_eq!(
        default_vehicle(&pool, driver).await,
        None,
        "two left: none chosen"
    );
    send(
        &app,
        "DELETE",
        &format!("/api/v1/vehicles/{b}"),
        &token,
        None,
    )
    .await
    .assert(StatusCode::NO_CONTENT);
    assert_eq!(
        default_vehicle(&pool, driver).await,
        Some(c),
        "one left: that one"
    );
    send(
        &app,
        "DELETE",
        &format!("/api/v1/vehicles/{c}"),
        &token,
        None,
    )
    .await
    .assert(StatusCode::NO_CONTENT);
    assert_eq!(
        default_vehicle(&pool, driver).await,
        None,
        "no vehicle at all is fine"
    );
    assert_eq!(me(&app, &token).await["default_vehicle_id"], Value::Null);
}

/// Shared vehicles count like owned ones: an invited user without a vehicle of their
/// own gets the shared one, and loses it with the membership or the vehicle.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn shared_vehicles_take_part_in_the_default(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let guest = user(&pool, "guest").await;
    let shared = seed_vehicle(&pool, owner, "Shared").await;
    let other = seed_vehicle(&pool, owner, "Other").await;

    seed_member(&pool, shared, guest, "read_only").await;
    assert_eq!(default_vehicle(&pool, guest).await, Some(shared));
    remove_member(&pool, shared, guest).await;
    assert_eq!(default_vehicle(&pool, guest).await, None, "left or removed");

    // Two shared vehicles, the default is one of them; the owner deletes it.
    seed_member(&pool, shared, guest, "member").await;
    seed_member(&pool, other, guest, "member").await;
    assert_eq!(default_vehicle(&pool, guest).await, Some(shared));
    let app = app(pool.clone());
    let token = login(&app, "owner", PASSWORD).await;
    send(
        &app,
        "DELETE",
        &format!("/api/v1/vehicles/{shared}"),
        &token,
        None,
    )
    .await
    .assert(StatusCode::NO_CONTENT);
    assert_eq!(default_vehicle(&pool, guest).await, Some(other));

    // A default that is still visible stays when another vehicle comes or goes.
    let own = seed_vehicle(&pool, guest, "Own").await;
    assert_eq!(default_vehicle(&pool, guest).await, Some(other));
    set_default_vehicle(&pool, guest, Some(own)).await;
    remove_member(&pool, other, guest).await;
    assert_eq!(default_vehicle(&pool, guest).await, Some(own));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_default_vehicle_and_currency_are_chosen_with_patch_me(pool: PgPool) {
    let driver = user(&pool, "driver").await;
    let stranger = user(&pool, "stranger").await;
    let mine = seed_vehicle(&pool, driver, "Mine").await;
    let owner = user(&pool, "owner").await;
    let shared = seed_vehicle(&pool, owner, "Shared").await;
    seed_member(&pool, shared, driver, "read_only").await;
    let foreign = seed_vehicle(&pool, stranger, "Foreign").await;
    let gone = seed_vehicle(&pool, driver, "Gone").await;
    sqlx::query("UPDATE vehicles SET deleted_at = now() WHERE id = $1")
        .bind(gone)
        .execute(&pool)
        .await
        .unwrap();
    let app = app(pool.clone());
    let token = login(&app, "driver", PASSWORD).await;
    assert_eq!(default_vehicle(&pool, driver).await, Some(mine));

    let reply = patch_me(&app, &token, json!({ "default_vehicle_id": shared })).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["default_vehicle_id"], shared.to_string());
    assert_eq!(reply.json["display_name"], "driver", "left out: unchanged");

    for vehicle in [foreign, gone, Uuid::now_v7()] {
        let reply = patch_me(&app, &token, json!({ "default_vehicle_id": vehicle })).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            field_codes(&reply),
            BTreeSet::from([("default_vehicle_id".into(), "unknown".into())])
        );
    }
    assert_eq!(default_vehicle(&pool, driver).await, Some(shared));

    // None chosen while two vehicles are visible.
    let reply = patch_me(&app, &token, json!({ "default_vehicle_id": null })).await;
    assert_eq!(reply.json["default_vehicle_id"], Value::Null);
    // With exactly one visible vehicle, "none" is that vehicle.
    remove_member(&pool, shared, driver).await;
    assert_eq!(default_vehicle(&pool, driver).await, Some(mine));
    let reply = patch_me(&app, &token, json!({ "default_vehicle_id": null })).await;
    assert_eq!(reply.json["default_vehicle_id"], mine.to_string());

    // Currency: a known code, else refused; null is the instance default again.
    let reply = patch_me(&app, &token, json!({ "default_currency": "CHF" })).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["default_currency"], "CHF");
    let reply = patch_me(
        &app,
        &token,
        json!({ "default_currency": "chf", "display_name": "\u{202e}" }),
    )
    .await;
    assert_eq!(
        field_codes(&reply),
        BTreeSet::from([
            ("default_currency".into(), "unknown_currency".into()),
            ("display_name".into(), "invalid".into()),
        ])
    );
    let reply = patch_me(&app, &token, json!({})).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["default_currency"], "CHF", "left out: unchanged");
    let reply = patch_me(
        &app,
        &token,
        json!({ "default_currency": null, "display_name": "Driver" }),
    )
    .await;
    assert_eq!(reply.json["default_currency"], Value::Null);
    assert_eq!(reply.json["display_name"], "Driver");
    let reply = patch_me(&app, &token, json!({ "default_vehicle": mine })).await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
}
