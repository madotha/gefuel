//! Sharing a vehicle (architecture, section 7): from the list of accounts and
//! by link, the two settings that allow it, members and roles, leaving,
//! transfer, and when open invitations end. Who may call which route is in the access matrix
//! of `tests/server/vehicles.rs`.

use crate::common;

use std::sync::atomic::{AtomicU32, Ordering};

use axum::{
    Router,
    http::{Method, StatusCode},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use common::{Call, NewUser, Reply, app, burst, call, count, create_user, get_as, login};

const PASSWORD: &str = "correct horse battery";
const NEW_PASSWORD: &str = "a fresh long passphrase";

/// Another client address for every call: the limit per network has its own test.
fn next_ip() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("198.51.{}.{}", 100 + n / 250, 1 + n % 250)
}

async fn user(pool: &PgPool, name: &str) -> Uuid {
    create_user(pool, name, PASSWORD, NewUser::default()).await
}

async fn admin(pool: &PgPool) -> Uuid {
    create_user(
        pool,
        "admin",
        PASSWORD,
        NewUser {
            admin: true,
            ..NewUser::default()
        },
    )
    .await
}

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

/// The role as the database has it now.
async fn role_of(pool: &PgPool, vehicle: Uuid, user: Uuid) -> Option<String> {
    sqlx::query_scalar("SELECT role FROM vehicle_access WHERE vehicle_id = $1 AND user_id = $2")
        .bind(vehicle)
        .bind(user)
        .fetch_optional(pool)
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

async fn set_default_vehicle(pool: &PgPool, user: Uuid, vehicle: Uuid) {
    sqlx::query("UPDATE users SET default_vehicle_id = $2 WHERE id = $1")
        .bind(user)
        .bind(vehicle)
        .execute(pool)
        .await
        .unwrap();
}

async fn everyone_may_invite(pool: &PgPool, everyone: bool) {
    sqlx::query("UPDATE instance_settings SET invite_new_users = $1")
        .bind(if everyone { "everyone" } else { "admins" })
        .execute(pool)
        .await
        .unwrap();
}

/// (actor, target ID, detail) of every entry of an action, oldest first.
async fn audited(pool: &PgPool, action: &str) -> Vec<(Option<Uuid>, Option<Uuid>, Value)> {
    sqlx::query_as(
        "SELECT actor_user_id, target_id, detail FROM audit_log WHERE action = $1 ORDER BY id",
    )
    .bind(action)
    .fetch_all(pool)
    .await
    .unwrap()
}

fn below(vehicle: Uuid, path: &str) -> String {
    format!("/api/v1/vehicles/{vehicle}/{path}")
}

fn invite_call(vehicle: Uuid, session: &str, role: &str) -> Call {
    call(Method::POST, &below(vehicle, "invitations"))
        .token(session)
        .json(&json!({ "role": role }))
}

fn token_of(reply: &Reply) -> String {
    reply.assert(StatusCode::CREATED);
    let link = reply.json["link"].as_str().unwrap();
    link.split_once("/invite#").unwrap().1.to_owned()
}

/// A new invitation as `session`; returns the token.
async fn invite(app: &Router, vehicle: Uuid, session: &str, role: &str) -> String {
    token_of(&invite_call(vehicle, session, role).send(app).await)
}

fn join_call(session: &str, token: &str) -> Call {
    call(Method::POST, "/api/v1/invitations/join")
        .ip(&next_ip())
        .token(session)
        .json(&json!({ "token": token }))
}

async fn join(app: &Router, session: &str, token: &str) -> Reply {
    join_call(session, token).send(app).await
}

async fn check(app: &Router, token: &str) -> Reply {
    call(Method::POST, "/api/v1/invitations/check")
        .ip(&next_ip())
        .json(&json!({ "token": token }))
        .send(app)
        .await
}

fn sign_up_call(token: &str, username: &str) -> Call {
    call(Method::POST, "/api/v1/invitations/accept")
        .ip(&next_ip())
        .json(&json!({ "token": token, "username": username, "password": NEW_PASSWORD }))
}

fn remove_call(vehicle: Uuid, session: &str, member: Uuid) -> Call {
    call(
        Method::DELETE,
        &below(vehicle, &format!("members/{member}")),
    )
    .token(session)
}

fn role_call(vehicle: Uuid, session: &str, member: Uuid, role: &str) -> Call {
    call(Method::PUT, &below(vehicle, &format!("members/{member}")))
        .token(session)
        .json(&json!({ "role": role }))
}

fn leave_call(vehicle: Uuid, session: &str) -> Call {
    call(Method::POST, &below(vehicle, "leave")).token(session)
}

fn transfer_call(vehicle: Uuid, session: &str, to: Uuid) -> Call {
    call(Method::POST, &below(vehicle, "transfer"))
        .token(session)
        .json(&json!({ "user_id": to }))
}

fn delete_call(vehicle: Uuid, session: &str) -> Call {
    call(Method::DELETE, &format!("/api/v1/vehicles/{vehicle}")).token(session)
}

fn stop_call(vehicle: Uuid, session: &str) -> Call {
    call(Method::POST, &below(vehicle, "fuel-stops"))
        .token(session)
        .json(&json!({
            "occurred_at": "2026-03-09T08:00:00+01:00", "odometer_km": "10500",
            "volume_l": "40", "price_entry": "total", "pump_total": "80"
        }))
}

#[track_caller]
fn refused(reply: &Reply, status: StatusCode, code: &str) {
    reply.assert(status);
    assert_eq!(reply.code(), code);
}

/// The one answer for every token that leads nowhere, from every route.
async fn is_void(app: &Router, session: &str, token: &str) {
    refused(
        &check(app, token).await,
        StatusCode::NOT_FOUND,
        "invitation_invalid",
    );
    refused(
        &join(app, session, token).await,
        StatusCode::NOT_FOUND,
        "invitation_invalid",
    );
    refused(
        &sign_up_call(token, "newcomer").send(app).await,
        StatusCode::NOT_FOUND,
        "invitation_invalid",
    );
}

// --- Inviting ----------------------------------------------------------------

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_owner_invites_and_someone_with_an_account_joins(pool: PgPool) {
    let owner = user(&pool, "Owner").await;
    let sam = user(&pool, "Sam").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    let app = app(pool.clone());
    let owner_session = login(&app, "owner", PASSWORD).await;
    let sam_session = login(&app, "sam", PASSWORD).await;

    // An ordinary user: `invite_new_users` is only about new accounts.
    let created = call(Method::POST, &below(vehicle, "invitations"))
        .token(&owner_session)
        .json(&json!({ "role": "member", "note": " for Sam " }))
        .send(&app)
        .await;
    let token = token_of(&created);
    assert_eq!(created.json["role"], "member");
    assert_eq!(created.json["note"], "for Sam");
    let invitation: Uuid = created.json["id"].as_str().unwrap().parse().unwrap();

    let list = get_as(&below(vehicle, "invitations"), &owner_session)
        .send(&app)
        .await;
    list.assert(StatusCode::OK);
    assert_eq!(list.json.as_array().unwrap().len(), 1);
    assert_eq!(list.json[0]["id"], json!(invitation));
    assert_eq!(list.json[0]["note"], "for Sam");
    assert_eq!(list.json[0]["role"], "member");
    assert!(list.json[0].get("link").is_none(), "shown once only");

    // Before accepting: the name, the inviter, the role, nothing more.
    let preview = check(&app, &token).await;
    preview.assert(StatusCode::OK);
    let mut shown = preview.json.clone();
    assert!(
        shown
            .as_object_mut()
            .unwrap()
            .remove("expires_at")
            .is_some()
    );
    assert_eq!(
        shown,
        json!({
            "kind": "vehicle", "vehicle_name": "Golf", "invited_by": "Owner", "role": "member"
        })
    );
    get_as(&format!("/api/v1/vehicles/{vehicle}"), &sam_session)
        .send(&app)
        .await
        .assert(StatusCode::NOT_FOUND);

    let joined = join(&app, &sam_session, &token).await;
    joined.assert(StatusCode::OK);
    assert_eq!(
        joined.json,
        json!({ "vehicle_id": vehicle, "role": "member" })
    );
    assert_eq!(
        role_of(&pool, vehicle, sam).await.as_deref(),
        Some("member")
    );
    // The only vehicle Sam sees is the default one.
    assert_eq!(default_vehicle(&pool, sam).await, Some(vehicle));
    stop_call(vehicle, &sam_session)
        .send(&app)
        .await
        .assert(StatusCode::CREATED);

    // The answer got lost: the same request again changes nothing.
    let again = join(&app, &sam_session, &token).await;
    again.assert(StatusCode::OK);
    assert_eq!(again.json, joined.json);

    let members = get_as(&below(vehicle, "members"), &owner_session)
        .send(&app)
        .await;
    members.assert(StatusCode::OK);
    assert_eq!(members.json.as_array().unwrap().len(), 1);
    assert_eq!(members.json[0]["user_id"], json!(sam));
    assert_eq!(members.json[0]["display_name"], "Sam");
    assert_eq!(members.json[0]["role"], "member");
    // Everyone with access sees the same list; never a username.
    let seen = get_as(&below(vehicle, "members"), &sam_session)
        .send(&app)
        .await;
    assert_eq!(seen.json, members.json);
    assert_eq!(members.json[0].as_object().unwrap().len(), 3);
    let list = get_as(&below(vehicle, "invitations"), &owner_session)
        .send(&app)
        .await;
    assert_eq!(list.json, json!([]));

    // IDs and roles only: admins read the audit log.
    assert_eq!(
        audited(&pool, "invitation_created").await,
        [(
            Some(owner),
            Some(invitation),
            json!({ "vehicle_id": vehicle, "role": "member" })
        )]
    );
    assert_eq!(
        audited(&pool, "invitation_accepted").await,
        [(
            Some(sam),
            Some(invitation),
            json!({
                "via": "signed_in", "invited_by": owner, "vehicle_id": vehicle, "role": "member"
            })
        )]
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn inviting_needs_the_step_up_a_valid_role_and_has_a_limit(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    let app = app(pool.clone());
    let session = login(&app, "owner", PASSWORD).await;

    for role in ["owner", "admin", ""] {
        let reply = invite_call(vehicle, &session, role).send(&app).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let reply = call(Method::POST, &below(vehicle, "invitations"))
        .token(&session)
        .json(&json!({ "role": "member", "note": "n".repeat(101) }))
        .send(&app)
        .await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        reply.json["errors"],
        json!([{ "field": "note", "code": "too_long" }])
    );

    // The limit is per user, over both kinds and all vehicles.
    everyone_may_invite(&pool, true).await;
    let other = seed_vehicle(&pool, owner, "Polo").await;
    call(Method::POST, "/api/v1/invitations")
        .token(&session)
        .json(&json!({}))
        .send(&app)
        .await
        .assert(StatusCode::CREATED);
    for n in 0..19 {
        let vehicle = if n % 2 == 0 { vehicle } else { other };
        invite(&app, vehicle, &session, "member").await;
    }
    refused(
        &invite_call(vehicle, &session, "member").send(&app).await,
        StatusCode::CONFLICT,
        "too_many_open_invitations",
    );

    sqlx::query("UPDATE sessions SET authenticated_at = now() - interval '11 minutes'")
        .execute(&pool)
        .await
        .unwrap();
    refused(
        &invite_call(vehicle, &session, "member").send(&app).await,
        StatusCode::FORBIDDEN,
        "reauthentication_required",
    );
}

/// Vehicle invitations are the owner's business: they are in nobody's list of
/// invitations to the instance, and an admin cannot reach them there.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn admins_do_not_see_vehicle_invitations(pool: PgPool) {
    admin(&pool).await;
    let owner = user(&pool, "owner").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    let app = app(pool.clone());
    let owner_session = login(&app, "owner", PASSWORD).await;
    let admin_session = login(&app, "admin", PASSWORD).await;
    let created = invite_call(vehicle, &owner_session, "member")
        .send(&app)
        .await;
    let token = token_of(&created);
    for session in [&owner_session, &admin_session] {
        let list = get_as("/api/v1/invitations", session).send(&app).await;
        assert_eq!(list.json, json!([]));
        call(
            Method::DELETE,
            &format!(
                "/api/v1/invitations/{}",
                created.json["id"].as_str().unwrap()
            ),
        )
        .token(session)
        .send(&app)
        .await
        .assert(StatusCode::NOT_FOUND);
    }
    check(&app, &token).await.assert(StatusCode::OK);
}

// --- Accepting: every case has its answer --------------------------------------

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn those_who_have_a_role_keep_it_and_the_invitation_stays_open(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let member = user(&pool, "member").await;
    let reader = user(&pool, "reader").await;
    let sam = user(&pool, "sam").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    seed_member(&pool, vehicle, member, "member").await;
    seed_member(&pool, vehicle, reader, "read_only").await;
    let app = app(pool.clone());
    let owner_session = login(&app, "owner", PASSWORD).await;
    let token = invite(&app, vehicle, &owner_session, "member").await;

    refused(
        &join(&app, &owner_session, &token).await,
        StatusCode::CONFLICT,
        "own_vehicle",
    );
    // The same role, and another one: a link never changes a role.
    for (name, id, role) in [
        ("member", member, "member"),
        ("reader", reader, "read_only"),
    ] {
        let session = login(&app, name, PASSWORD).await;
        refused(
            &join(&app, &session, &token).await,
            StatusCode::CONFLICT,
            "already_member",
        );
        assert_eq!(role_of(&pool, vehicle, id).await.as_deref(), Some(role));
    }
    let session = login(&app, "sam", PASSWORD).await;
    join(&app, &session, &token).await.assert(StatusCode::OK);
    assert_eq!(
        role_of(&pool, vehicle, sam).await.as_deref(),
        Some("member")
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_invitation_to_the_instance_is_nothing_to_join(pool: PgPool) {
    admin(&pool).await;
    user(&pool, "sam").await;
    let app = app(pool.clone());
    let admin_session = login(&app, "admin", PASSWORD).await;
    let session = login(&app, "sam", PASSWORD).await;
    let created = call(Method::POST, "/api/v1/invitations")
        .token(&admin_session)
        .json(&json!({}))
        .send(&app)
        .await;
    let token = token_of(&created);
    let preview = check(&app, &token).await;
    assert_eq!(preview.json["kind"], "instance");
    assert_eq!(preview.json["vehicle_name"], Value::Null);
    assert_eq!(preview.json["role"], Value::Null);
    refused(
        &join(&app, &session, &token).await,
        StatusCode::CONFLICT,
        "instance_invitation",
    );
    sign_up_call(&token, "newcomer")
        .send(&app)
        .await
        .assert(StatusCode::OK);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn used_expired_revoked_and_made_up_tokens_get_one_answer(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    user(&pool, "sam").await;
    let first = user(&pool, "first").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    everyone_may_invite(&pool, true).await;
    let app = app(pool.clone());
    let owner_session = login(&app, "owner", PASSWORD).await;
    let sam = login(&app, "sam", PASSWORD).await;
    let first_session = login(&app, "first", PASSWORD).await;

    is_void(&app, &sam, "nonsense").await;
    is_void(&app, &sam, &"A".repeat(43)).await;

    let used = invite(&app, vehicle, &owner_session, "member").await;
    join(&app, &first_session, &used)
        .await
        .assert(StatusCode::OK);
    is_void(&app, &sam, &used).await;
    // Removed: the used link does not bring them back.
    remove_call(vehicle, &owner_session, first)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    is_void(&app, &first_session, &used).await;
    assert_eq!(role_of(&pool, vehicle, first).await, None);

    let expired = invite(&app, vehicle, &owner_session, "member").await;
    sqlx::query("UPDATE invitations SET expires_at = now() WHERE accepted_at IS NULL")
        .execute(&pool)
        .await
        .unwrap();
    is_void(&app, &sam, &expired).await;

    let created = invite_call(vehicle, &owner_session, "member")
        .send(&app)
        .await;
    let id: Uuid = created.json["id"].as_str().unwrap().parse().unwrap();
    let revoke = || {
        call(
            Method::DELETE,
            &below(vehicle, &format!("invitations/{id}")),
        )
        .token(&owner_session)
    };
    revoke().send(&app).await.assert(StatusCode::NO_CONTENT);
    is_void(&app, &sam, &token_of(&created)).await;
    revoke().send(&app).await.assert(StatusCode::NOT_FOUND);
    assert_eq!(
        audited(&pool, "invitation_revoked").await,
        [(
            Some(owner),
            Some(id),
            json!({ "created_by": owner, "vehicle_id": vehicle })
        )]
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn joining_is_strictly_rate_limited(pool: PgPool) {
    user(&pool, "sam").await;
    let app = app(pool);
    let session = login(&app, "sam", PASSWORD).await;
    let calls = (0..11)
        .map(|_| join_call(&session, &"A".repeat(43)).ip("203.0.113.9"))
        .collect();
    let replies = burst(&app, calls).await;
    assert_eq!(count(&replies, StatusCode::TOO_MANY_REQUESTS), 1);
    assert_eq!(count(&replies, StatusCode::NOT_FOUND), 10);
}

// --- An account comes first ------------------------------------------------------

/// A link to a vehicle never makes an account: not for an admin's link, and
/// not while everyone may invite new people.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_vehicle_link_never_makes_an_account(pool: PgPool) {
    let admin_id = admin(&pool).await;
    let owner = user(&pool, "owner").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    let of_admin = seed_vehicle(&pool, admin_id, "Bus").await;
    let app = app(pool.clone());
    let owner_session = login(&app, "owner", PASSWORD).await;
    let admin_session = login(&app, "admin", PASSWORD).await;
    let token = invite(&app, vehicle, &owner_session, "member").await;
    let token_of_admin = invite(&app, of_admin, &admin_session, "member").await;
    for everyone in [false, true] {
        everyone_may_invite(&pool, everyone).await;
        for token in [&token, &token_of_admin] {
            refused(
                &sign_up_call(token, "newcomer").send(&app).await,
                StatusCode::NOT_FOUND,
                "invitation_invalid",
            );
            check(&app, token).await.assert(StatusCode::OK);
        }
    }

    // First the account, then the vehicle.
    let created = call(Method::POST, "/api/v1/invitations")
        .token(&admin_session)
        .json(&json!({}))
        .send(&app)
        .await;
    let reply = sign_up_call(&token_of(&created), "newcomer")
        .send(&app)
        .await;
    reply.assert(StatusCode::OK);
    let session = reply.token().unwrap();
    join(&app, &session, &token).await.assert(StatusCode::OK);
}

/// Losing the admin role ends invitations to the instance (while only admins
/// may invite), not the links to one's own vehicles.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn losing_the_admin_role_keeps_the_links_to_ones_vehicles(pool: PgPool) {
    admin(&pool).await;
    let other = create_user(
        &pool,
        "other",
        PASSWORD,
        NewUser {
            admin: true,
            ..NewUser::default()
        },
    )
    .await;
    let vehicle = seed_vehicle(&pool, other, "Golf").await;
    let app = app(pool.clone());
    let admin_session = login(&app, "admin", PASSWORD).await;
    let session = login(&app, "other", PASSWORD).await;
    let to_vehicle = invite(&app, vehicle, &session, "member").await;
    let created = call(Method::POST, "/api/v1/invitations")
        .token(&session)
        .json(&json!({}))
        .send(&app)
        .await;
    let to_instance = token_of(&created);
    call(Method::PUT, &format!("/api/v1/admin/users/{other}/admin"))
        .token(&admin_session)
        .json(&json!({ "is_admin": false }))
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    check(&app, &to_vehicle).await.assert(StatusCode::OK);
    check(&app, &to_instance)
        .await
        .assert(StatusCode::NOT_FOUND);
}

// --- From the list -----------------------------------------------------------------

async fn allow(pool: &PgPool, from_list: bool, by_link: bool) {
    sqlx::query("UPDATE instance_settings SET share_from_list = $1, share_by_link = $2")
        .bind(from_list)
        .bind(by_link)
        .execute(pool)
        .await
        .unwrap();
}

/// What an admin sends: the settings as they are, with these two.
fn settings_call(admin: &str, from_list: Option<bool>, by_link: Option<bool>) -> Call {
    let mut body = json!({
        "instance_name": "Gefuel", "default_language": "de", "default_currency": "CHF"
    });
    if let Some(on) = from_list {
        body["share_from_list"] = json!(on);
    }
    if let Some(on) = by_link {
        body["share_by_link"] = json!(on);
    }
    call(Method::PUT, "/api/v1/admin/instance")
        .token(admin)
        .json(&body)
}

fn add_call(vehicle: Uuid, session: &str, user: Uuid, role: &str) -> Call {
    call(Method::POST, &below(vehicle, "members"))
        .token(session)
        .json(&json!({ "user_id": user, "role": role }))
}

fn search_call(vehicle: Uuid, session: &str, query: &str) -> Call {
    get_as(
        &below(vehicle, &format!("member-candidates{query}")),
        session,
    )
}

/// The display names a search finds.
async fn found(app: &Router, vehicle: Uuid, session: &str, query: &str) -> Vec<String> {
    let reply = search_call(vehicle, session, query).send(app).await;
    reply.assert(StatusCode::OK);
    reply.json["users"]
        .as_array()
        .unwrap()
        .iter()
        .map(|user| user["display_name"].as_str().unwrap().to_owned())
        .collect()
}

async fn rename(pool: &PgPool, user: Uuid, display_name: &str) {
    sqlx::query("UPDATE users SET display_name = $2 WHERE id = $1")
        .bind(user)
        .bind(display_name)
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_owner_adds_someone_from_the_list(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let sam = user(&pool, "Sam").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    allow(&pool, true, false).await;
    let app = app(pool.clone());
    let session = login(&app, "owner", PASSWORD).await;
    let sam_session = login(&app, "sam", PASSWORD).await;

    let list = search_call(vehicle, &session, "").send(&app).await;
    list.assert(StatusCode::OK);
    assert_eq!(
        list.json,
        json!({
            "users": [{ "user_id": sam, "display_name": "Sam", "username": null }],
            "more": false
        }),
        "the ID and the display name, nothing else"
    );
    let added = add_call(vehicle, &session, sam, "read_only")
        .send(&app)
        .await;
    added.assert(StatusCode::CREATED);
    assert_eq!(
        added.json,
        json!({ "user_id": sam, "display_name": "Sam", "role": "read_only" })
    );
    // At once, without accepting; it is the default vehicle now, too.
    get_as(&format!("/api/v1/vehicles/{vehicle}"), &sam_session)
        .send(&app)
        .await
        .assert(StatusCode::OK);
    assert_eq!(default_vehicle(&pool, sam).await, Some(vehicle));
    assert_eq!(
        found(&app, vehicle, &session, "").await,
        Vec::<String>::new()
    );
    assert_eq!(
        audited(&pool, "vehicle_member_added").await,
        [(
            Some(owner),
            Some(vehicle),
            json!({ "user_id": sam, "role": "read_only" })
        )]
    );
    leave_call(vehicle, &sam_session)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    assert_eq!(found(&app, vehicle, &session, "").await, ["Sam"]);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn adding_has_an_answer_for_everyone_else(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let member = user(&pool, "member").await;
    let disabled = user(&pool, "disabled").await;
    let sam = user(&pool, "sam").await;
    sqlx::query("UPDATE users SET disabled_at = now() WHERE id = $1")
        .bind(disabled)
        .execute(&pool)
        .await
        .unwrap();
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    seed_member(&pool, vehicle, member, "read_only").await;
    allow(&pool, true, true).await;
    let app = app(pool.clone());
    let session = login(&app, "owner", PASSWORD).await;

    refused(
        &add_call(vehicle, &session, owner, "member")
            .send(&app)
            .await,
        StatusCode::CONFLICT,
        "own_vehicle",
    );
    refused(
        &add_call(vehicle, &session, member, "member")
            .send(&app)
            .await,
        StatusCode::CONFLICT,
        "already_member",
    );
    assert_eq!(
        role_of(&pool, vehicle, member).await.as_deref(),
        Some("read_only")
    );
    // Whether an account is disabled or not there is not told.
    for id in [disabled, Uuid::now_v7()] {
        let reply = add_call(vehicle, &session, id, "member").send(&app).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.json["errors"],
            json!([{ "field": "user_id", "code": "unknown" }])
        );
    }
    add_call(vehicle, &session, sam, "owner")
        .send(&app)
        .await
        .assert(StatusCode::UNPROCESSABLE_ENTITY);
    sqlx::query("UPDATE sessions SET authenticated_at = now() - interval '11 minutes'")
        .execute(&pool)
        .await
        .unwrap();
    refused(
        &add_call(vehicle, &session, sam, "member").send(&app).await,
        StatusCode::FORBIDDEN,
        "reauthentication_required",
    );
    assert_eq!(role_of(&pool, vehicle, sam).await, None);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_search_ignores_case_and_accents_and_tells_namesakes_apart(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    for (username, name) in [
        ("zoe", "Zoë Müller"),
        ("adele", "ÁDÈLE"),
        ("percent", "100% Kim_"),
        ("sam1", "Sam"),
        ("sam2", "SAM"),
        ("gone", "Zoë Gone"),
        ("rosa", "Rosa"),
        ("rosa2", "Rosa"),
        ("member", "Zoë Member"),
    ] {
        let id = user(&pool, username).await;
        rename(&pool, id, name).await;
        match username {
            "gone" | "rosa2" => {
                sqlx::query("UPDATE users SET disabled_at = now() WHERE id = $1")
                    .bind(id)
                    .execute(&pool)
                    .await
                    .unwrap();
            }
            "member" => seed_member(&pool, vehicle, id, "member").await,
            _ => {}
        }
    }
    allow(&pool, true, true).await;
    let app = app(pool.clone());
    let session = login(&app, "owner", PASSWORD).await;
    for (query, names) in [
        ("?search=zoe", vec!["Zoë Müller"]),
        ("?search=ZO%C3%8B%20MU", vec!["Zoë Müller"]),
        ("?search=ade", vec!["ÁDÈLE"]),
        // Text, not a pattern.
        ("?search=%25", vec!["100% Kim_"]),
        ("?search=_", vec!["100% Kim_"]),
        // Usernames are not searched.
        ("?search=sam2", vec![]),
        ("?search=owner", vec![]),
        (
            "?search=%20",
            vec!["100% Kim_", "ÁDÈLE", "Rosa", "Sam", "SAM", "Zoë Müller"],
        ),
    ] {
        assert_eq!(
            found(&app, vehicle, &session, query).await,
            names,
            "{query}"
        );
    }
    // Only the two who look the same; a disabled namesake is not given away.
    let all = search_call(vehicle, &session, "").send(&app).await;
    let shown: Vec<&Value> = all.json["users"]
        .as_array()
        .unwrap()
        .iter()
        .map(|user| &user["username"])
        .filter(|username| !username.is_null())
        .collect();
    assert_eq!(shown, ["sam1", "sam2"]);

    for (query, code) in [
        (format!("?search={}", "a".repeat(101)), "too_long"),
        ("?search=a%00b".to_owned(), "invalid"),
        ("?other=1".to_owned(), "invalid"),
    ] {
        let reply = search_call(vehicle, &session, &query).send(&app).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.json["errors"][0]["code"], code, "{query}");
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_search_returns_fifty_and_is_rate_limited(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    sqlx::query(
        "INSERT INTO users (username, display_name)
         SELECT 'person' || n, 'Person ' || n FROM generate_series(1, 51) n",
    )
    .execute(&pool)
    .await
    .unwrap();
    allow(&pool, true, true).await;
    let app = app(pool.clone());
    let session = login(&app, "owner", PASSWORD).await;
    let reply = search_call(vehicle, &session, "").send(&app).await;
    assert_eq!(reply.json["users"].as_array().unwrap().len(), 50);
    assert_eq!(reply.json["more"], true);
    for _ in 0..59 {
        search_call(vehicle, &session, "?search=x")
            .send(&app)
            .await
            .assert(StatusCode::OK);
    }
    search_call(vehicle, &session, "")
        .send(&app)
        .await
        .assert(StatusCode::TOO_MANY_REQUESTS);
}

// --- The two settings ----------------------------------------------------------------

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn each_way_of_sharing_works_only_while_it_is_on(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let member = user(&pool, "member").await;
    let sam = user(&pool, "sam").await;
    let app = app(pool.clone());
    let session = login(&app, "owner", PASSWORD).await;
    // As installed: links on, the list off.
    let me = get_as("/api/v1/me", &session).send(&app).await;
    assert_eq!(me.json["share_from_list"], false);
    assert_eq!(me.json["share_by_link"], true);
    let public = common::get(&app, "/api/v1/instance").await;
    assert!(public.json.get("share_from_list").is_none());

    for (from_list, by_link) in [(false, false), (false, true), (true, false), (true, true)] {
        allow(&pool, from_list, by_link).await;
        let vehicle = seed_vehicle(&pool, owner, "Golf").await;
        seed_member(&pool, vehicle, member, "member").await;
        let me = get_as("/api/v1/me", &session).send(&app).await;
        assert_eq!(me.json["share_from_list"], from_list);
        assert_eq!(me.json["share_by_link"], by_link);

        let search = search_call(vehicle, &session, "?search=sam")
            .send(&app)
            .await;
        if from_list {
            search.assert(StatusCode::OK);
            add_call(vehicle, &session, sam, "member")
                .send(&app)
                .await
                .assert(StatusCode::CREATED);
        } else {
            refused(&search, StatusCode::FORBIDDEN, "sharing_from_list_off");
            // The same answer for everyone: nothing tells who has an account.
            for id in [sam, member, owner, Uuid::now_v7()] {
                refused(
                    &add_call(vehicle, &session, id, "member").send(&app).await,
                    StatusCode::FORBIDDEN,
                    "sharing_from_list_off",
                );
            }
        }
        let link = invite_call(vehicle, &session, "member").send(&app).await;
        if by_link {
            link.assert(StatusCode::CREATED);
        } else {
            refused(&link, StatusCode::FORBIDDEN, "sharing_by_link_off");
        }
        // Who has access keeps it, and the owner still manages it.
        assert_eq!(
            role_of(&pool, vehicle, member).await.as_deref(),
            Some("member")
        );
        role_call(vehicle, &session, member, "read_only")
            .send(&app)
            .await
            .assert(StatusCode::OK);
        transfer_call(vehicle, &session, member)
            .send(&app)
            .await
            .assert(StatusCode::OK);
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_admin_switches_the_ways_and_links_end_for_good(pool: PgPool) {
    let admin_id = admin(&pool).await;
    let owner = user(&pool, "owner").await;
    user(&pool, "sam").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    let app = app(pool.clone());
    let admin_session = login(&app, "admin", PASSWORD).await;
    let session = login(&app, "owner", PASSWORD).await;
    let sam = login(&app, "sam", PASSWORD).await;
    let to_vehicle = invite(&app, vehicle, &session, "member").await;
    let created = call(Method::POST, "/api/v1/invitations")
        .token(&admin_session)
        .json(&json!({}))
        .send(&app)
        .await;
    let to_instance = token_of(&created);

    settings_call(&session, Some(true), None)
        .send(&app)
        .await
        .assert(StatusCode::FORBIDDEN);
    // Left out: stays.
    let saved = settings_call(&admin_session, None, None).send(&app).await;
    saved.assert(StatusCode::OK);
    assert_eq!(saved.json["share_from_list"], false);
    assert_eq!(saved.json["share_by_link"], true);
    check(&app, &to_vehicle).await.assert(StatusCode::OK);

    let saved = settings_call(&admin_session, Some(true), Some(false))
        .send(&app)
        .await;
    saved.assert(StatusCode::OK);
    let read = get_as("/api/v1/admin/instance", &admin_session)
        .send(&app)
        .await;
    assert_eq!(read.json, saved.json);
    assert_eq!(read.json["share_from_list"], true);
    assert_eq!(read.json["share_by_link"], false);
    is_void(&app, &sam, &to_vehicle).await;
    check(&app, &to_instance).await.assert(StatusCode::OK);
    let entries = audited(&pool, "instance_settings_changed").await;
    let (actor, _, detail) = entries.last().unwrap();
    assert_eq!(*actor, Some(admin_id));
    assert_eq!(detail["share_from_list"], true);
    assert_eq!(detail["share_by_link"], false);
    assert_eq!(detail["invitations_revoked"], 1);
    assert!(
        entries[0].2.get("share_by_link").is_none(),
        "nothing changed there"
    );

    // On again: what ended stays ended.
    settings_call(&admin_session, None, Some(true))
        .send(&app)
        .await
        .assert(StatusCode::OK);
    is_void(&app, &sam, &to_vehicle).await;

    // A change needs the step-up; the other settings do not.
    sqlx::query("UPDATE sessions SET authenticated_at = now() - interval '11 minutes'")
        .execute(&pool)
        .await
        .unwrap();
    for (from_list, by_link) in [(Some(false), None), (None, Some(false))] {
        refused(
            &settings_call(&admin_session, from_list, by_link)
                .send(&app)
                .await,
            StatusCode::FORBIDDEN,
            "reauthentication_required",
        );
    }
    settings_call(&admin_session, Some(true), Some(true))
        .send(&app)
        .await
        .assert(StatusCode::OK);
}

/// Even with a link that was not revoked, the condition itself holds.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_link_is_void_while_links_are_off(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    user(&pool, "sam").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    let app = app(pool.clone());
    let session = login(&app, "owner", PASSWORD).await;
    let sam = login(&app, "sam", PASSWORD).await;
    let token = invite(&app, vehicle, &session, "member").await;
    allow(&pool, false, false).await;
    is_void(&app, &sam, &token).await;
}

// --- When open invitations end ------------------------------------------------------

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn invitations_end_with_the_vehicle_and_with_its_owner(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let member = user(&pool, "member").await;
    user(&pool, "sam").await;
    everyone_may_invite(&pool, true).await;
    let app = app(pool.clone());
    let owner_session = login(&app, "owner", PASSWORD).await;
    let member_session = login(&app, "member", PASSWORD).await;
    let sam = login(&app, "sam", PASSWORD).await;

    let deleted = seed_vehicle(&pool, owner, "Golf").await;
    let kept = seed_vehicle(&pool, owner, "Polo").await;
    let to_deleted = invite(&app, deleted, &owner_session, "member").await;
    let to_kept = invite(&app, kept, &owner_session, "member").await;
    delete_call(deleted, &owner_session)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    is_void(&app, &sam, &to_deleted).await;

    // There and back again: what ended stays ended.
    seed_member(&pool, kept, member, "member").await;
    transfer_call(kept, &owner_session, member)
        .send(&app)
        .await
        .assert(StatusCode::OK);
    is_void(&app, &sam, &to_kept).await;
    transfer_call(kept, &member_session, owner)
        .send(&app)
        .await
        .assert(StatusCode::OK);
    is_void(&app, &sam, &to_kept).await;
    let open = get_as(&below(kept, "invitations"), &owner_session)
        .send(&app)
        .await;
    assert_eq!(open.json, json!([]));
}

/// Even without the revocation (a vehicle deleted or handed over by other
/// means) the condition itself holds.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_invitation_is_checked_against_the_vehicle_as_it_is(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let other = user(&pool, "other").await;
    user(&pool, "sam").await;
    let app = app(pool.clone());
    let owner_session = login(&app, "owner", PASSWORD).await;
    let sam = login(&app, "sam", PASSWORD).await;
    for change in [
        "UPDATE vehicles SET deleted_at = now() WHERE id = $1 AND $2::uuid IS NOT NULL",
        "UPDATE vehicles SET owner_id = $2 WHERE id = $1",
    ] {
        let vehicle = seed_vehicle(&pool, owner, "Golf").await;
        let token = invite(&app, vehicle, &owner_session, "member").await;
        sqlx::query(change)
            .bind(vehicle)
            .bind(other)
            .execute(&pool)
            .await
            .unwrap();
        is_void(&app, &sam, &token).await;
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_disabled_owners_invitations_end_for_good(pool: PgPool) {
    admin(&pool).await;
    let owner = user(&pool, "owner").await;
    let member = user(&pool, "member").await;
    user(&pool, "sam").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    seed_member(&pool, vehicle, member, "member").await;
    let app = app(pool.clone());
    let admin_session = login(&app, "admin", PASSWORD).await;
    let owner_session = login(&app, "owner", PASSWORD).await;
    let member_session = login(&app, "member", PASSWORD).await;
    let sam = login(&app, "sam", PASSWORD).await;
    let token = invite(&app, vehicle, &owner_session, "member").await;
    let disable = |user: Uuid, disabled: bool| {
        call(Method::PUT, &format!("/api/v1/admin/users/{user}/disabled"))
            .token(&admin_session)
            .json(&json!({ "disabled": disabled }))
    };
    disable(owner, true)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    is_void(&app, &sam, &token).await;
    // The vehicle and its members stay.
    stop_call(vehicle, &member_session)
        .send(&app)
        .await
        .assert(StatusCode::CREATED);
    disable(owner, false)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    is_void(&app, &sam, &token).await;

    // A disabled member keeps the place, but never becomes the owner.
    disable(member, true)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    let owner_session = login(&app, "owner", PASSWORD).await;
    refused(
        &transfer_call(vehicle, &owner_session, member)
            .send(&app)
            .await,
        StatusCode::CONFLICT,
        "user_disabled",
    );
    assert_eq!(
        role_of(&pool, vehicle, member).await.as_deref(),
        Some("member")
    );
}

// --- Members --------------------------------------------------------------------------

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn roles_change_and_members_go(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let sam = user(&pool, "sam").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    seed_member(&pool, vehicle, sam, "member").await;
    let app = app(pool.clone());
    let owner_session = login(&app, "owner", PASSWORD).await;
    let session = login(&app, "sam", PASSWORD).await;
    stop_call(vehicle, &session)
        .send(&app)
        .await
        .assert(StatusCode::CREATED);

    let reply = role_call(vehicle, &owner_session, sam, "read_only")
        .send(&app)
        .await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["role"], "read_only");
    refused(
        &stop_call(vehicle, &session).send(&app).await,
        StatusCode::FORBIDDEN,
        "forbidden",
    );
    // The same again: nothing changes, nothing is recorded.
    role_call(vehicle, &owner_session, sam, "read_only")
        .send(&app)
        .await
        .assert(StatusCode::OK);
    role_call(vehicle, &owner_session, sam, "owner")
        .send(&app)
        .await
        .assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        audited(&pool, "vehicle_member_role_changed").await,
        [(
            Some(owner),
            Some(vehicle),
            json!({ "user_id": sam, "from": "member", "to": "read_only" })
        )]
    );

    // The owner is no member, and a stranger neither.
    let stranger = user(&pool, "stranger").await;
    for id in [owner, stranger, Uuid::now_v7()] {
        role_call(vehicle, &owner_session, id, "member")
            .send(&app)
            .await
            .assert(StatusCode::NOT_FOUND);
        remove_call(vehicle, &owner_session, id)
            .send(&app)
            .await
            .assert(StatusCode::NOT_FOUND);
    }

    remove_call(vehicle, &owner_session, sam)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    get_as(&format!("/api/v1/vehicles/{vehicle}"), &session)
        .send(&app)
        .await
        .assert(StatusCode::NOT_FOUND);
    assert_eq!(default_vehicle(&pool, sam).await, None);
    let stops = get_as(&below(vehicle, "fuel-stops"), &owner_session)
        .send(&app)
        .await;
    assert_eq!(
        stops.json["stops"].as_array().unwrap().len(),
        1,
        "their stops stay"
    );
    assert_eq!(
        audited(&pool, "vehicle_member_removed").await,
        [(
            Some(owner),
            Some(vehicle),
            json!({ "user_id": sam, "role": "read_only" })
        )]
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn members_leave_and_the_default_vehicle_follows(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let sam = user(&pool, "sam").await;
    let own = seed_vehicle(&pool, sam, "Polo").await;
    let shared = seed_vehicle(&pool, owner, "Golf").await;
    seed_member(&pool, shared, sam, "read_only").await;
    set_default_vehicle(&pool, sam, shared).await;
    let app = app(pool.clone());
    let session = login(&app, "sam", PASSWORD).await;
    leave_call(shared, &session)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    assert_eq!(default_vehicle(&pool, sam).await, Some(own));
    leave_call(shared, &session)
        .send(&app)
        .await
        .assert(StatusCode::NOT_FOUND);
    refused(
        &leave_call(own, &session).send(&app).await,
        StatusCode::CONFLICT,
        "owner_cannot_leave",
    );
    assert_eq!(
        audited(&pool, "vehicle_left").await,
        [(Some(sam), Some(shared), json!({ "role": "read_only" }))]
    );
}

// --- Transfer --------------------------------------------------------------------------

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_transfer_swaps_the_roles_and_keeps_the_default_vehicles(pool: PgPool) {
    let owner = user(&pool, "Owner").await;
    let sam = user(&pool, "Sam").await;
    let kim = user(&pool, "Kim").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    for id in [sam, kim] {
        seed_member(&pool, vehicle, id, "member").await;
    }
    // Everyone sees three vehicles, so a default that got lost would stay lost.
    for id in [owner, sam, kim] {
        seed_vehicle(&pool, id, "Second").await;
        seed_vehicle(&pool, id, "Third").await;
        set_default_vehicle(&pool, id, vehicle).await;
    }
    let app = app(pool.clone());
    let owner_session = login(&app, "owner", PASSWORD).await;
    let sam_session = login(&app, "sam", PASSWORD).await;
    invite(&app, vehicle, &owner_session, "member").await;

    let reply = transfer_call(vehicle, &owner_session, sam).send(&app).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["role"], "member");
    assert_eq!(reply.json["owner_display_name"], "Sam");
    for (id, role) in [(owner, "member"), (sam, "owner"), (kim, "member")] {
        assert_eq!(role_of(&pool, vehicle, id).await.as_deref(), Some(role));
        assert_eq!(default_vehicle(&pool, id).await, Some(vehicle), "{role}");
    }
    assert_eq!(
        audited(&pool, "vehicle_transferred").await,
        [(
            Some(owner),
            Some(vehicle),
            json!({ "to": sam, "old_owner_role": "member", "invitations_revoked": 1 })
        )]
    );

    // The new owner decides now; the old one can leave.
    refused(
        &transfer_call(vehicle, &owner_session, kim).send(&app).await,
        StatusCode::FORBIDDEN,
        "forbidden",
    );
    role_call(vehicle, &sam_session, owner, "read_only")
        .send(&app)
        .await
        .assert(StatusCode::OK);
    leave_call(vehicle, &owner_session)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    assert_eq!(default_vehicle(&pool, owner).await, None, "two are left");
}

/// Defaults that point elsewhere, or nowhere, are not touched either.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_transfer_leaves_other_defaults_alone(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let sam = user(&pool, "sam").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    let second = seed_vehicle(&pool, owner, "Polo").await;
    set_default_vehicle(&pool, owner, second).await;
    let own = seed_vehicle(&pool, sam, "Bus").await;
    seed_member(&pool, vehicle, sam, "member").await;
    set_default_vehicle(&pool, sam, own).await;
    let app = app(pool.clone());
    let session = login(&app, "owner", PASSWORD).await;
    transfer_call(vehicle, &session, sam)
        .send(&app)
        .await
        .assert(StatusCode::OK);
    assert_eq!(default_vehicle(&pool, owner).await, Some(second));
    assert_eq!(default_vehicle(&pool, sam).await, Some(own));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_transfer_goes_to_members_only_and_needs_the_step_up(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let sam = user(&pool, "sam").await;
    let stranger = user(&pool, "stranger").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    seed_member(&pool, vehicle, sam, "read_only").await;
    let app = app(pool.clone());
    let session = login(&app, "owner", PASSWORD).await;
    // The same answer for a stranger, nobody and the owner themselves.
    for id in [stranger, Uuid::now_v7(), owner] {
        let reply = transfer_call(vehicle, &session, id).send(&app).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.json["errors"],
            json!([{ "field": "user_id", "code": "not_a_member" }])
        );
    }
    sqlx::query("UPDATE sessions SET authenticated_at = now() - interval '11 minutes'")
        .execute(&pool)
        .await
        .unwrap();
    refused(
        &transfer_call(vehicle, &session, sam).send(&app).await,
        StatusCode::FORBIDDEN,
        "reauthentication_required",
    );
    assert_eq!(
        role_of(&pool, vehicle, owner).await.as_deref(),
        Some("owner")
    );
}

/// Who owns a vehicle cannot be deleted; a transfer moves that to the new owner.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn only_the_present_owner_cannot_be_deleted(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let sam = user(&pool, "sam").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    seed_member(&pool, vehicle, sam, "member").await;
    let app = app(pool.clone());
    let session = login(&app, "owner", PASSWORD).await;
    let delete = async |id: Uuid| {
        sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(id)
            .execute(&pool)
            .await
            .is_ok()
    };
    assert!(!delete(owner).await);
    transfer_call(vehicle, &session, sam)
        .send(&app)
        .await
        .assert(StatusCode::OK);
    assert!(!delete(sam).await);
    assert!(delete(owner).await);
    assert_eq!(role_of(&pool, vehicle, sam).await.as_deref(), Some("owner"));
}

// --- At the same time ---------------------------------------------------------------------

/// Waits until PostgreSQL reports a statement of this database waiting for a lock.
pub(super) async fn until_blocked(pool: &PgPool) {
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
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("the request never waited for the lock");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn two_people_with_one_link_make_one_member(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let mut people = Vec::new();
    let app = app(pool.clone());
    let owner_session = login(&app, "owner", PASSWORD).await;
    for name in ["sam", "kim", "rosa"] {
        let id = user(&pool, name).await;
        people.push((id, login(&app, name, PASSWORD).await));
    }
    for _ in 0..5 {
        let vehicle = seed_vehicle(&pool, owner, "Golf").await;
        let token = invite(&app, vehicle, &owner_session, "member").await;
        let replies = burst(
            &app,
            vec![
                join_call(&people[0].1, &token),
                join_call(&people[1].1, &token),
                join_call(&people[2].1, &token),
            ],
        )
        .await;
        assert_eq!(count(&replies, StatusCode::OK), 1);
        assert_eq!(count(&replies, StatusCode::NOT_FOUND), 2);
        let members: i64 =
            sqlx::query_scalar("SELECT count(*) FROM vehicle_members WHERE vehicle_id = $1")
                .bind(vehicle)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(members, 1);
    }
}

/// A double tap: both requests succeed, one membership, one audit entry.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn one_person_joining_twice_at_once_joins_once(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    user(&pool, "sam").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    let app = app(pool.clone());
    let owner_session = login(&app, "owner", PASSWORD).await;
    let sam = login(&app, "sam", PASSWORD).await;
    let token = invite(&app, vehicle, &owner_session, "member").await;
    let replies = burst(&app, (0..4).map(|_| join_call(&sam, &token)).collect()).await;
    assert_eq!(count(&replies, StatusCode::OK), 4);
    assert_eq!(audited(&pool, "invitation_accepted").await.len(), 1);
}

/// Two owners join each other's vehicle at once: the locks have one order.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn crossing_invitations_do_not_block_each_other(pool: PgPool) {
    let sam = user(&pool, "sam").await;
    let kim = user(&pool, "kim").await;
    let app = app(pool.clone());
    let sam_session = login(&app, "sam", PASSWORD).await;
    let kim_session = login(&app, "kim", PASSWORD).await;
    for _ in 0..5 {
        let of_sam = seed_vehicle(&pool, sam, "Golf").await;
        let of_kim = seed_vehicle(&pool, kim, "Polo").await;
        let to_sam = invite(&app, of_sam, &sam_session, "member").await;
        let to_kim = invite(&app, of_kim, &kim_session, "member").await;
        let replies = burst(
            &app,
            vec![
                join_call(&kim_session, &to_sam),
                join_call(&sam_session, &to_kim),
            ],
        )
        .await;
        assert_eq!(count(&replies, StatusCode::OK), 2);
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_transfer_and_the_removal_of_the_new_owner_exclude_each_other(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let sam = user(&pool, "sam").await;
    let app = app(pool.clone());
    let session = login(&app, "owner", PASSWORD).await;
    for _ in 0..8 {
        let vehicle = seed_vehicle(&pool, owner, "Golf").await;
        seed_member(&pool, vehicle, sam, "member").await;
        let replies = burst(
            &app,
            vec![
                transfer_call(vehicle, &session, sam),
                remove_call(vehicle, &session, sam),
            ],
        )
        .await;
        let (transferred, removed) = (replies[0].status, replies[1].status);
        let roles = (
            role_of(&pool, vehicle, owner).await,
            role_of(&pool, vehicle, sam).await,
        );
        if transferred == StatusCode::OK {
            // The old owner may be refused at the door or under the lock.
            assert!(
                [StatusCode::FORBIDDEN, StatusCode::NOT_FOUND].contains(&removed),
                "{removed}"
            );
            assert_eq!(roles, (Some("member".into()), Some("owner".into())));
        } else {
            assert_eq!(transferred, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(removed, StatusCode::NO_CONTENT);
            assert_eq!(roles, (Some("owner".into()), None));
        }
    }
}

/// The member's write waits for the owner's change and must then see it: a
/// check from before the wait would let the stop through.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_write_that_waited_for_a_role_change_is_refused(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let sam = user(&pool, "sam").await;
    let app = app(pool.clone());
    let session = login(&app, "sam", PASSWORD).await;
    for (change, status) in [
        (
            "UPDATE vehicle_members SET role = 'read_only' WHERE vehicle_id = $1",
            StatusCode::FORBIDDEN,
        ),
        (
            "DELETE FROM vehicle_members WHERE vehicle_id = $1",
            StatusCode::NOT_FOUND,
        ),
    ] {
        let vehicle = seed_vehicle(&pool, owner, "Golf").await;
        seed_member(&pool, vehicle, sam, "member").await;
        // What the owner's request does: lock the vehicle, change, commit.
        let mut change_tx = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM vehicles WHERE id = $1 FOR UPDATE")
            .bind(vehicle)
            .execute(&mut *change_tx)
            .await
            .unwrap();
        let write = {
            let (app, request) = (app.clone(), stop_call(vehicle, &session));
            tokio::spawn(async move { request.send(&app).await })
        };
        until_blocked(&pool).await;
        sqlx::query(change)
            .bind(vehicle)
            .execute(&mut *change_tx)
            .await
            .unwrap();
        change_tx.commit().await.unwrap();
        write.await.unwrap().assert(status);
        let stops: i64 = sqlx::query_scalar("SELECT count(*) FROM fuel_stops")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(stops, 0);
    }
}

/// The other way round: the owner's change waits for the member's running
/// write, which still counts.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_role_change_waits_for_a_running_write(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let sam = user(&pool, "sam").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    seed_member(&pool, vehicle, sam, "member").await;
    let app = app(pool.clone());
    let owner_session = login(&app, "owner", PASSWORD).await;
    let mut write_tx = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM vehicles WHERE id = $1 FOR UPDATE")
        .bind(vehicle)
        .execute(&mut *write_tx)
        .await
        .unwrap();
    let change = {
        let (app, request) = (
            app.clone(),
            role_call(vehicle, &owner_session, sam, "read_only"),
        );
        tokio::spawn(async move { request.send(&app).await })
    };
    until_blocked(&pool).await;
    assert_eq!(
        role_of(&pool, vehicle, sam).await.as_deref(),
        Some("member")
    );
    write_tx.commit().await.unwrap();
    change.await.unwrap().assert(StatusCode::OK);
    assert_eq!(
        role_of(&pool, vehicle, sam).await.as_deref(),
        Some("read_only")
    );
}

/// Joining while the owner deletes or hands over the vehicle: either the new
/// member was quicker, or the link is void. Never a member of a deleted
/// vehicle through a link that ended, never an error.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn joining_and_ending_the_invitation_exclude_each_other(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let member = user(&pool, "member").await;
    let sam = user(&pool, "sam").await;
    let app = app(pool.clone());
    let owner_session = login(&app, "owner", PASSWORD).await;
    let session = login(&app, "sam", PASSWORD).await;
    for round in 0..8 {
        let vehicle = seed_vehicle(&pool, owner, "Golf").await;
        seed_member(&pool, vehicle, member, "member").await;
        let token = invite(&app, vehicle, &owner_session, "member").await;
        let end = if round % 2 == 0 {
            delete_call(vehicle, &owner_session)
        } else {
            transfer_call(vehicle, &owner_session, member)
        };
        let replies = burst(&app, vec![join_call(&session, &token), end]).await;
        assert!(replies[1].status.is_success(), "{}", replies[1].json);
        let joined: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM vehicle_members WHERE vehicle_id = $1 AND user_id = $2)",
        )
        .bind(vehicle)
        .bind(sam)
        .fetch_one(&pool)
        .await
        .unwrap();
        let expected = if joined {
            StatusCode::OK
        } else {
            StatusCode::NOT_FOUND
        };
        replies[0].assert(expected);
    }
}

/// A request that waited while an admin switched its way of sharing off is
/// refused: it checks the setting again when it has the lock.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_request_that_waited_for_switching_off_is_refused(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let sam = user(&pool, "sam").await;
    let vehicle = seed_vehicle(&pool, owner, "Golf").await;
    let app = app(pool.clone());
    let session = login(&app, "owner", PASSWORD).await;
    let sam_session = login(&app, "sam", PASSWORD).await;
    allow(&pool, true, true).await;
    let token = invite(&app, vehicle, &session, "member").await;
    for (request, status, code) in [
        (
            add_call(vehicle, &session, sam, "member"),
            StatusCode::FORBIDDEN,
            "sharing_from_list_off",
        ),
        (
            invite_call(vehicle, &session, "member"),
            StatusCode::FORBIDDEN,
            "sharing_by_link_off",
        ),
        (
            join_call(&sam_session, &token),
            StatusCode::NOT_FOUND,
            "invitation_invalid",
        ),
    ] {
        allow(&pool, true, true).await;
        let mut off = pool.begin().await.unwrap();
        sqlx::query("UPDATE instance_settings SET share_from_list = false, share_by_link = false")
            .execute(&mut *off)
            .await
            .unwrap();
        let waiting = {
            let app = app.clone();
            tokio::spawn(async move { request.send(&app).await })
        };
        until_blocked(&pool).await;
        off.commit().await.unwrap();
        refused(&waiting.await.unwrap(), status, code);
    }
    assert_eq!(role_of(&pool, vehicle, sam).await, None);
}

/// Making, using and ending links at once: afterwards no link is open.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn switching_links_off_leaves_no_open_link(pool: PgPool) {
    admin(&pool).await;
    let owner = user(&pool, "owner").await;
    user(&pool, "sam").await;
    let app = app(pool.clone());
    let admin_session = login(&app, "admin", PASSWORD).await;
    let session = login(&app, "owner", PASSWORD).await;
    let sam = login(&app, "sam", PASSWORD).await;
    for _ in 0..5 {
        allow(&pool, false, true).await;
        let vehicle = seed_vehicle(&pool, owner, "Golf").await;
        let second = seed_vehicle(&pool, owner, "Polo").await;
        let token = invite(&app, vehicle, &session, "member").await;
        invite(&app, second, &session, "member").await;
        let replies = burst(
            &app,
            vec![
                settings_call(&admin_session, None, Some(false)),
                invite_call(vehicle, &session, "member"),
                join_call(&sam, &token),
                delete_call(second, &session),
            ],
        )
        .await;
        replies[0].assert(StatusCode::OK);
        assert!([StatusCode::CREATED, StatusCode::FORBIDDEN].contains(&replies[1].status));
        assert!([StatusCode::OK, StatusCode::NOT_FOUND].contains(&replies[2].status));
        replies[3].assert(StatusCode::NO_CONTENT);
        let open: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM invitations WHERE accepted_at IS NULL AND revoked_at IS NULL",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(open, 0);
    }
}

/// The same person added twice at once, and added while joining with a link.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn adding_at_the_same_time_makes_one_member(pool: PgPool) {
    let owner = user(&pool, "owner").await;
    let sam = user(&pool, "sam").await;
    allow(&pool, true, true).await;
    let app = app(pool.clone());
    let session = login(&app, "owner", PASSWORD).await;
    let sam_session = login(&app, "sam", PASSWORD).await;
    for _ in 0..5 {
        let vehicle = seed_vehicle(&pool, owner, "Golf").await;
        let token = invite(&app, vehicle, &session, "member").await;
        let replies = burst(
            &app,
            vec![
                add_call(vehicle, &session, sam, "member"),
                add_call(vehicle, &session, sam, "read_only"),
                join_call(&sam_session, &token),
            ],
        )
        .await;
        let done = replies.iter().filter(|r| r.status.is_success()).count();
        assert_eq!(done, 1);
        for reply in replies.iter().filter(|r| !r.status.is_success()) {
            refused(reply, StatusCode::CONFLICT, "already_member");
        }
    }
}
