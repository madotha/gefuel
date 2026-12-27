//! Invitations to the instance (architecture, section 7 "Invitations"): who
//! may create them, the public invitation page (check, accept), single use,
//! expiry, revocation, and that the token never reaches a log or the audit
//! log (the log capture is in `tests/invitation_logs.rs`). Sign-up through
//! the identity provider is in `tests/server/oidc.rs`.

use crate::common;

use axum::{
    Router,
    http::{Method, StatusCode},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use common::{
    NewUser, PUBLIC_URL, Reply, app, audit_actions, burst, call, create_user, get_as, login,
};

const PASSWORD: &str = "correct horse battery";
const NEW_PASSWORD: &str = "a fresh long passphrase";

async fn create_admin(pool: &PgPool) -> Uuid {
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

fn invite_call(session: &str, note: Option<&str>) -> common::Call {
    call(Method::POST, "/api/v1/invitations")
        .token(session)
        .json(&json!({ "note": note }))
}

async fn invite(app: &Router, session: &str, note: Option<&str>) -> Reply {
    invite_call(session, note).send(app).await
}

/// The token of a created invitation, from its link (`.../invite#<token>`).
fn token_of(reply: &Reply) -> String {
    reply.assert(StatusCode::CREATED);
    let link = reply.json["link"].as_str().unwrap();
    let (base, token) = link.split_once('#').unwrap();
    assert_eq!(base, format!("{PUBLIC_URL}/invite"));
    assert_eq!(token.len(), 43, "32 random bytes, base64url");
    token.to_owned()
}

/// Invites as `session` and returns the token.
async fn new_token(app: &Router, session: &str) -> String {
    token_of(&invite(app, session, None).await)
}

async fn check(app: &Router, token: &str, ip: &str) -> Reply {
    call(Method::POST, "/api/v1/invitations/check")
        .ip(ip)
        .json(&json!({ "token": token }))
        .send(app)
        .await
}

fn accept_call(token: &str, username: &str, password: &str, ip: &str) -> common::Call {
    call(Method::POST, "/api/v1/invitations/accept")
        .ip(ip)
        .json(&json!({ "token": token, "username": username, "password": password }))
}

async fn accept(app: &Router, token: &str, username: &str, ip: &str) -> Reply {
    accept_call(token, username, NEW_PASSWORD, ip)
        .send(app)
        .await
}

async fn list(app: &Router, session: &str) -> Vec<Value> {
    let reply = get_as("/api/v1/invitations", session).send(app).await;
    reply.assert(StatusCode::OK);
    reply.json.as_array().unwrap().clone()
}

/// Makes the step-up of every session older than 10 minutes.
async fn age_step_up(pool: &PgPool) {
    sqlx::query("UPDATE sessions SET authenticated_at = now() - interval '11 minutes'")
        .execute(pool)
        .await
        .unwrap();
}

async fn set_invite_new_users(app: &Router, admin: &str, value: &str) {
    call(Method::PUT, "/api/v1/admin/instance/invite-new-users")
        .token(admin)
        .json(&json!({ "invite_new_users": value }))
        .send(app)
        .await
        .assert(StatusCode::OK);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_admin_invites_and_the_person_signs_up_with_a_password(pool: PgPool) {
    let admin_id = create_admin(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin", PASSWORD).await;

    let created = invite(&app, &admin, Some("  for Sam ")).await;
    let token = token_of(&created);
    assert_eq!(created.json["note"], "for Sam");
    let id = created.json["id"].as_str().unwrap().to_owned();
    // Only the hash is stored.
    let stored: Vec<u8> = sqlx::query_scalar("SELECT token_hash FROM invitations")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stored, Sha256::digest(token.as_bytes()).to_vec());

    let open = list(&app, &admin).await;
    assert_eq!(open.len(), 1);
    assert_eq!(open[0]["id"], id.as_str());
    assert_eq!(open[0]["note"], "for Sam");
    assert_eq!(open[0]["created_by_username"], "admin");
    assert!(open[0].get("link").is_none(), "the link is shown once only");

    // The invitation page, signed out.
    let preview = check(&app, &token, "198.51.100.1").await;
    preview.assert(StatusCode::OK);
    assert_eq!(preview.json["invited_by"], "admin");
    assert!(preview.json["expires_at"].is_string());

    let reply = call(Method::POST, "/api/v1/invitations/accept")
        .ip("198.51.100.1")
        .json(&json!({
            "token": token,
            "username": " Sam ",
            "display_name": "Sam K.",
            "password": NEW_PASSWORD,
        }))
        .send(&app)
        .await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["username"], "sam");
    assert_eq!(reply.json["display_name"], "Sam K.");
    assert_eq!(reply.json["is_admin"], false);
    assert_eq!(reply.json["must_change_password"], false);
    assert_eq!(reply.json["can_invite"], false);
    let session = reply.token().unwrap();
    get_as("/api/v1/me", &session)
        .send(&app)
        .await
        .assert(StatusCode::OK);
    let sam: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE username = 'sam'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (accepted_by, accepted): (Option<Uuid>, bool) = sqlx::query_as(
        "SELECT accepted_by, accepted_at IS NOT NULL FROM invitations WHERE id = $1::uuid",
    )
    .bind(&id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(accepted_by, Some(sam));
    assert!(accepted);
    assert_eq!(list(&app, &admin).await, Vec::<Value>::new());

    // The new account signs in like any other.
    login(&app, "sam", NEW_PASSWORD).await;

    let actions = audit_actions(&pool).await;
    for action in [
        "invitation_created",
        "invitation_accepted",
        "login_succeeded",
    ] {
        assert!(actions.iter().any(|a| a == action), "{action}: {actions:?}");
    }
    let (actor, detail): (Option<Uuid>, Value) = sqlx::query_as(
        "SELECT actor_user_id, detail FROM audit_log WHERE action = 'invitation_accepted'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(actor, Some(sam));
    assert_eq!(
        detail,
        json!({ "via": "password", "invited_by": admin_id.to_string() })
    );
    // Used: the link works no more.
    let again = check(&app, &token, "198.51.100.2").await;
    again.assert(StatusCode::NOT_FOUND);
    assert_eq!(again.code(), "invitation_invalid");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn used_expired_revoked_and_made_up_tokens_get_one_answer(pool: PgPool) {
    create_admin(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin", PASSWORD).await;

    let used = new_token(&app, &admin).await;
    accept(&app, &used, "first", "198.51.100.1")
        .await
        .assert(StatusCode::OK);

    let revoked = invite(&app, &admin, None).await;
    let revoked_id = revoked.json["id"].as_str().unwrap().to_owned();
    let revoked = token_of(&revoked);
    call(Method::DELETE, &format!("/api/v1/invitations/{revoked_id}"))
        .token(&admin)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    // Revoked once; again, it is not found.
    call(Method::DELETE, &format!("/api/v1/invitations/{revoked_id}"))
        .token(&admin)
        .send(&app)
        .await
        .assert(StatusCode::NOT_FOUND);

    let expired = new_token(&app, &admin).await;
    let expired_hash = Sha256::digest(expired.as_bytes()).to_vec();
    // Valid for seven days.
    let minutes: i64 = sqlx::query_scalar(
        "SELECT round(extract(epoch FROM expires_at - created_at) / 60)::int8 FROM invitations
         WHERE token_hash = $1",
    )
    .bind(&expired_hash)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(minutes, 7 * 24 * 60);
    sqlx::query(
        "UPDATE invitations SET expires_at = now() - interval '1 second'
         WHERE token_hash = $1",
    )
    .bind(&expired_hash)
    .execute(&pool)
    .await
    .unwrap();

    let made_up = "A".repeat(43);
    let malformed = "not a token";
    let mut bodies = Vec::new();
    for (n, token) in [
        used.as_str(),
        revoked.as_str(),
        expired.as_str(),
        made_up.as_str(),
        malformed,
    ]
    .into_iter()
    .enumerate()
    {
        let ip = format!("198.51.100.{}", 10 + n);
        let checked = check(&app, token, &ip).await;
        checked.assert(StatusCode::NOT_FOUND);
        assert_eq!(checked.code(), "invitation_invalid", "{token}");
        let accepted = accept(&app, token, &format!("user{n}"), &ip).await;
        accepted.assert(StatusCode::NOT_FOUND);
        assert!(accepted.token().is_none());
        bodies.push(checked.json.clone());
        bodies.push(accepted.json.clone());
    }
    assert!(
        bodies.windows(2).all(|pair| pair[0] == pair[1]),
        "{bodies:?}"
    );
    // No account came of it.
    let users: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(users, 2);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn refusals_are_audited_at_most_once_a_minute_per_network(pool: PgPool) {
    let app = app(pool.clone());
    for _ in 0..3 {
        check(&app, &"B".repeat(43), "198.51.100.7")
            .await
            .assert(StatusCode::NOT_FOUND);
    }
    check(&app, &"B".repeat(43), "198.51.100.8")
        .await
        .assert(StatusCode::NOT_FOUND);
    let refused = audit_actions(&pool)
        .await
        .into_iter()
        .filter(|a| a == "invitation_refused")
        .count();
    assert_eq!(refused, 2);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_public_routes_are_strictly_rate_limited(pool: PgPool) {
    let app = app(pool.clone());
    for _ in 0..10 {
        check(&app, &"C".repeat(43), "198.51.100.9")
            .await
            .assert(StatusCode::NOT_FOUND);
    }
    let limited = check(&app, &"C".repeat(43), "198.51.100.9").await;
    limited.assert(StatusCode::TOO_MANY_REQUESTS);
    assert!(limited.headers.contains_key("retry-after"));
    accept(&app, &"C".repeat(43), "someone", "198.51.100.9")
        .await
        .assert(StatusCode::TOO_MANY_REQUESTS);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn two_accepts_at_once_make_one_account(pool: PgPool) {
    create_admin(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin", PASSWORD).await;
    let token = new_token(&app, &admin).await;
    let replies = burst(
        &app,
        vec![
            accept_call(&token, "one", NEW_PASSWORD, "198.51.100.1"),
            accept_call(&token, "two", NEW_PASSWORD, "198.51.100.2"),
        ],
    )
    .await;
    assert_eq!(common::count(&replies, StatusCode::OK), 1);
    assert_eq!(common::count(&replies, StatusCode::NOT_FOUND), 1);
    let users: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(users, 2);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_new_account_follows_the_rules_and_the_invitation_waits(pool: PgPool) {
    create_admin(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin", PASSWORD).await;
    let token = new_token(&app, &admin).await;
    let ip = "198.51.100.3";

    create_user(&pool, "kim", PASSWORD, NewUser::default()).await;
    let taken = accept(&app, &token, "KIM", ip).await;
    taken.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        taken.json["errors"],
        json!([{ "field": "username", "code": "taken" }])
    );
    // Official-sounding names are kept back (also when nobody has them).
    for name in ["ADMIN", "support", "gefuel"] {
        let reserved = accept(&app, &token, name, ip).await;
        reserved.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reserved.json["errors"],
            json!([{ "field": "username", "code": "reserved" }])
        );
    }
    let invalid = call(Method::POST, "/api/v1/invitations/accept")
        .ip(ip)
        .json(
            &json!({ "token": token, "username": "a b", "display_name": "x".repeat(101),
                       "password": NEW_PASSWORD }),
        )
        .send(&app)
        .await;
    invalid.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        invalid.json["errors"],
        json!([
            { "field": "username", "code": "invalid" },
            { "field": "display_name", "code": "too_long" }
        ])
    );
    let short = accept_call(&token, "sam", "short", ip).send(&app).await;
    short.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        short.json["errors"],
        json!([{ "field": "password", "code": "too_short" }])
    );
    let same = accept_call(&token, "samantha.long", "samantha.long", ip)
        .send(&app)
        .await;
    same.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        same.json["errors"],
        json!([{ "field": "password", "code": "same_as_username" }])
    );
    // Unknown fields are refused.
    call(Method::POST, "/api/v1/invitations/accept")
        .ip(ip)
        .json(
            &json!({ "token": token, "username": "sam", "password": NEW_PASSWORD,
                       "is_admin": true }),
        )
        .send(&app)
        .await
        .assert(StatusCode::UNPROCESSABLE_ENTITY);
    // Still open after all that.
    accept(&app, &token, "sam", ip).await.assert(StatusCode::OK);
    let is_admin: bool = sqlx::query_scalar("SELECT is_admin FROM users WHERE username = 'sam'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(!is_admin);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn accepting_ends_the_session_the_browser_had(pool: PgPool) {
    create_admin(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin", PASSWORD).await;
    let token = new_token(&app, &admin).await;
    // The admin opens the link in their own browser and signs up someone else.
    let reply = call(Method::POST, "/api/v1/invitations/accept")
        .token(&admin)
        .json(&json!({ "token": token, "username": "sam", "password": NEW_PASSWORD }))
        .send(&app)
        .await;
    reply.assert(StatusCode::OK);
    get_as("/api/v1/me", &admin)
        .send(&app)
        .await
        .assert(StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn only_admins_invite_unless_everyone_may(pool: PgPool) {
    create_admin(&pool).await;
    create_user(&pool, "user", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin", PASSWORD).await;
    let user = login(&app, "user", PASSWORD).await;

    // Default: admins only.
    let me = get_as("/api/v1/me", &user).send(&app).await;
    assert_eq!(me.json["can_invite"], false);
    let refused = invite(&app, &user, None).await;
    refused.assert(StatusCode::FORBIDDEN);
    assert_eq!(refused.code(), "forbidden");
    let admin_token = new_token(&app, &admin).await;
    assert_eq!(list(&app, &user).await, Vec::<Value>::new());
    // Only admins change the setting.
    call(Method::PUT, "/api/v1/admin/instance/invite-new-users")
        .token(&user)
        .json(&json!({ "invite_new_users": "everyone" }))
        .send(&app)
        .await
        .assert(StatusCode::FORBIDDEN);

    set_invite_new_users(&app, &admin, "everyone").await;
    let me = get_as("/api/v1/me", &user).send(&app).await;
    assert_eq!(me.json["can_invite"], true);
    let created = invite(&app, &user, Some("for a friend")).await;
    let user_invitation = created.json["id"].as_str().unwrap().to_owned();
    let user_token = token_of(&created);
    // Users see their own, admins all.
    let own = list(&app, &user).await;
    assert_eq!(own.len(), 1);
    assert_eq!(own[0]["created_by_username"], "user");
    assert_eq!(list(&app, &admin).await.len(), 2);
    // A user cannot revoke someone else's invitation; admins can.
    let admin_invitation = list(&app, &admin)
        .await
        .into_iter()
        .find(|i| i["created_by_username"] == "admin")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    call(
        Method::DELETE,
        &format!("/api/v1/invitations/{admin_invitation}"),
    )
    .token(&user)
    .send(&app)
    .await
    .assert(StatusCode::NOT_FOUND);
    check(&app, &admin_token, "198.51.100.4")
        .await
        .assert(StatusCode::OK);
    check(&app, &user_token, "198.51.100.4")
        .await
        .assert(StatusCode::OK);

    // Back to admins only: the user's open invitation stops working.
    set_invite_new_users(&app, &admin, "admins").await;
    let gone = check(&app, &user_token, "198.51.100.5").await;
    gone.assert(StatusCode::NOT_FOUND);
    assert_eq!(gone.code(), "invitation_invalid");
    assert_eq!(list(&app, &user).await, Vec::<Value>::new());
    invite(&app, &user, None)
        .await
        .assert(StatusCode::FORBIDDEN);
    check(&app, &admin_token, "198.51.100.5")
        .await
        .assert(StatusCode::OK);
    // Not listed any more, but not used either: an admin can still revoke it.
    call(
        Method::DELETE,
        &format!("/api/v1/invitations/{user_invitation}"),
    )
    .token(&admin)
    .send(&app)
    .await
    .assert(StatusCode::NO_CONTENT);
    let settings_changes: Vec<Value> = sqlx::query_scalar(
        "SELECT detail FROM audit_log WHERE action = 'instance_settings_changed' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        settings_changes,
        [
            json!({ "invite_new_users": "everyone" }),
            json!({ "invite_new_users": "admins" })
        ]
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_disabled_inviters_invitations_stop_working(pool: PgPool) {
    create_admin(&pool).await;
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
    let app = app(pool.clone());
    let admin = login(&app, "admin", PASSWORD).await;
    let session = login(&app, "other", PASSWORD).await;
    let token = new_token(&app, &session).await;
    call(
        Method::PUT,
        &format!("/api/v1/admin/users/{other}/disabled"),
    )
    .token(&admin)
    .json(&json!({ "disabled": true }))
    .send(&app)
    .await
    .assert(StatusCode::NO_CONTENT);
    check(&app, &token, "198.51.100.6")
        .await
        .assert(StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn creating_needs_the_step_up_and_has_a_limit(pool: PgPool) {
    create_admin(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "admin", PASSWORD).await;
    age_step_up(&pool).await;
    let refused = invite(&app, &admin, None).await;
    refused.assert(StatusCode::FORBIDDEN);
    assert_eq!(refused.code(), "reauthentication_required");
    call(Method::POST, "/api/v1/me/reauthenticate")
        .token(&admin)
        .json(&json!({ "password": PASSWORD }))
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    let too_long = invite(&app, &admin, Some(&"n".repeat(101))).await;
    too_long.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        too_long.json["errors"],
        json!([{ "field": "note", "code": "too_long" }])
    );

    let mut first = None;
    for _ in 0..20 {
        let reply = invite(&app, &admin, None).await;
        reply.assert(StatusCode::CREATED);
        first.get_or_insert(reply.json["id"].as_str().unwrap().to_owned());
    }
    let full = invite(&app, &admin, None).await;
    full.assert(StatusCode::CONFLICT);
    assert_eq!(full.code(), "too_many_open_invitations");
    call(
        Method::DELETE,
        &format!("/api/v1/invitations/{}", first.unwrap()),
    )
    .token(&admin)
    .send(&app)
    .await
    .assert(StatusCode::NO_CONTENT);
    invite(&app, &admin, None).await.assert(StatusCode::CREATED);
}
