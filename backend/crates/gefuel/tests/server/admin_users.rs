//! The admin user list and what admins can do to accounts: disable and
//! enable, make and remove admins (never the last one; under break-glass
//! never the last one with a password), reset a password. Every change needs
//! the step-up and is audited.

use crate::common;

use axum::{
    Router,
    http::{Method, StatusCode},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use common::{NewUser, Reply, app, burst, call, create_user, get_as, login, try_login};

const PASSWORD: &str = "correct horse battery";

async fn create_admin(pool: &PgPool, name: &str) -> Uuid {
    create_user(
        pool,
        name,
        PASSWORD,
        NewUser {
            admin: true,
            ..NewUser::default()
        },
    )
    .await
}

fn disable_call(session: &str, id: Uuid, disabled: bool) -> common::Call {
    call(Method::PUT, &format!("/api/v1/admin/users/{id}/disabled"))
        .token(session)
        .json(&json!({ "disabled": disabled }))
}

fn admin_call(session: &str, id: Uuid, is_admin: bool) -> common::Call {
    call(Method::PUT, &format!("/api/v1/admin/users/{id}/admin"))
        .token(session)
        .json(&json!({ "is_admin": is_admin }))
}

async fn reset_password(app: &Router, session: &str, id: Uuid) -> Reply {
    call(
        Method::POST,
        &format!("/api/v1/admin/users/{id}/password-reset"),
    )
    .token(session)
    .send(app)
    .await
}

async fn users(app: &Router, session: &str) -> Vec<Value> {
    let reply = get_as("/api/v1/admin/users", session).send(app).await;
    reply.assert(StatusCode::OK);
    reply.json["users"].as_array().unwrap().clone()
}

fn find<'a>(list: &'a [Value], username: &str) -> &'a Value {
    list.iter().find(|u| u["username"] == username).unwrap()
}

async fn audit_of(pool: &PgPool, action: &str) -> Vec<(Option<Uuid>, Option<Uuid>, Value)> {
    sqlx::query_as(
        "SELECT actor_user_id, target_id, detail FROM audit_log WHERE action = $1 ORDER BY id",
    )
    .bind(action)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn admins(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM users WHERE is_admin AND disabled_at IS NULL")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn admins_see_every_account_with_its_sign_in_methods(pool: PgPool) {
    let admin = create_admin(&pool, "admin").await;
    let totp = create_user(&pool, "totp", PASSWORD, NewUser::default()).await;
    let sso = create_user(&pool, "sso", PASSWORD, NewUser::default()).await;
    // Single sign-on only, linked, never signed in; and a disabled account.
    sqlx::query("UPDATE users SET password_hash = NULL WHERE id = $1")
        .bind(sso)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO auth_identities (user_id, issuer, subject) VALUES ($1, 'https://id.example.org', 's')")
        .bind(sso)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO totp_credentials (user_id, secret_enc, confirmed_at)
         VALUES ($1, decode(repeat('00', 61), 'hex'), now())",
    )
    .bind(totp)
    .execute(&pool)
    .await
    .unwrap();
    create_user(&pool, "plain", PASSWORD, NewUser::default()).await;
    let off = create_user(&pool, "off", PASSWORD, NewUser::default()).await;
    sqlx::query("UPDATE users SET disabled_at = now() WHERE id = $1")
        .bind(off)
        .execute(&pool)
        .await
        .unwrap();
    let app = app(pool.clone());
    let session = login(&app, "admin", PASSWORD).await;

    let list = users(&app, &session).await;
    let names: Vec<&str> = list
        .iter()
        .map(|u| u["username"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["admin", "off", "plain", "sso", "totp"]);
    let me = find(&list, "admin");
    assert_eq!(me["id"], admin.to_string());
    assert_eq!(me["is_admin"], true);
    assert_eq!(me["has_password"], true);
    assert_eq!(me["totp_enabled"], false);
    assert_eq!(me["single_sign_on"], 0);
    assert!(me["last_active_at"].is_string(), "signed in just now");
    let sso_user = find(&list, "sso");
    assert_eq!(sso_user["has_password"], false);
    assert_eq!(sso_user["single_sign_on"], 1);
    assert_eq!(sso_user["last_active_at"], Value::Null);
    assert_eq!(find(&list, "totp")["totp_enabled"], true);
    assert_eq!(find(&list, "off")["disabled"], true);
    assert_eq!(find(&list, "totp")["disabled"], false);
    // Never secrets.
    let text = serde_json::to_string(&list).unwrap();
    assert!(!text.contains("argon2") && !text.contains("secret"));

    // The last activity outlives the session.
    assert_eq!(find(&list, "plain")["last_active_at"], Value::Null);
    let user_session = login(&app, "plain", PASSWORD).await;
    call(Method::POST, "/api/v1/auth/logout")
        .token(&user_session)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    assert!(find(&users(&app, &session).await, "plain")["last_active_at"].is_string());
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_list_is_paged(pool: PgPool) {
    create_admin(&pool, "admin").await;
    sqlx::query(
        "INSERT INTO users (username, display_name)
         SELECT 'u' || lpad(n::text, 3, '0'), 'User ' || n FROM generate_series(1, 120) n",
    )
    .execute(&pool)
    .await
    .unwrap();
    let app = app(pool);
    let session = login(&app, "admin", PASSWORD).await;
    let first = get_as("/api/v1/admin/users", &session).send(&app).await;
    first.assert(StatusCode::OK);
    assert_eq!(first.json["users"].as_array().unwrap().len(), 100);
    let cursor = first.json["next_cursor"].as_str().unwrap();
    assert_eq!(cursor, "u099");
    let second = get_as(&format!("/api/v1/admin/users?after={cursor}"), &session)
        .send(&app)
        .await;
    second.assert(StatusCode::OK);
    assert_eq!(second.json["users"].as_array().unwrap().len(), 21);
    assert_eq!(second.json["users"][0]["username"], "u100");
    assert!(second.json["next_cursor"].is_null());
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn disabling_ends_the_sessions_and_the_sign_in(pool: PgPool) {
    let admin = create_admin(&pool, "admin").await;
    let user = create_user(&pool, "user", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let session = login(&app, "admin", PASSWORD).await;
    let user_session = login(&app, "user", PASSWORD).await;
    let other_device = login(&app, "user", PASSWORD).await;

    disable_call(&session, user, true)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    for token in [&user_session, &other_device] {
        get_as("/api/v1/me", token)
            .send(&app)
            .await
            .assert(StatusCode::UNAUTHORIZED);
    }
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions WHERE user_id = $1")
        .bind(user)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
    let refused = try_login(&app, "user", PASSWORD, "198.51.100.1").await;
    refused.assert(StatusCode::UNAUTHORIZED);
    assert_eq!(refused.code(), "invalid_credentials");
    assert_eq!(find(&users(&app, &session).await, "user")["disabled"], true);
    // Again: nothing changes, nothing is audited.
    disable_call(&session, user, true)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    assert_eq!(
        audit_of(&pool, "user_disabled").await,
        [(
            Some(admin),
            Some(user),
            json!({ "sessions_ended": 2, "invitations_revoked": 0 })
        )]
    );

    disable_call(&session, user, false)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    try_login(&app, "user", PASSWORD, "198.51.100.2")
        .await
        .assert(StatusCode::OK);
    assert_eq!(
        audit_of(&pool, "user_enabled").await,
        [(Some(admin), Some(user), json!({}))]
    );

    // Not one's own account, not an unknown one.
    let own = disable_call(&session, admin, true).send(&app).await;
    own.assert(StatusCode::CONFLICT);
    assert_eq!(own.code(), "own_account");
    disable_call(&session, Uuid::now_v7(), true)
        .send(&app)
        .await
        .assert(StatusCode::NOT_FOUND);
    call(Method::PUT, &format!("/api/v1/admin/users/{user}/disabled"))
        .token(&session)
        .json(&json!({ "disabled": "yes" }))
        .send(&app)
        .await
        .assert(StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn admins_are_made_and_removed_but_one_always_stays(pool: PgPool) {
    let first = create_admin(&pool, "first").await;
    let user = create_user(&pool, "user", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let session = login(&app, "first", PASSWORD).await;

    // The only admin cannot remove their own role.
    let last = admin_call(&session, first, false).send(&app).await;
    last.assert(StatusCode::CONFLICT);
    assert_eq!(last.code(), "last_admin");

    admin_call(&session, user, true)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    let second = login(&app, "user", PASSWORD).await;
    get_as("/api/v1/admin/users", &second)
        .send(&app)
        .await
        .assert(StatusCode::OK);
    assert_eq!(
        audit_of(&pool, "admin_granted").await,
        [(Some(first), Some(user), json!({}))]
    );

    // Two admins remove each other at the same moment: one of them stays.
    let replies = burst(
        &app,
        vec![
            admin_call(&session, user, false),
            admin_call(&second, first, false),
        ],
    )
    .await;
    // The other one is refused: `last_admin`, or `forbidden` when its session
    // was looked up after the first change.
    assert_eq!(common::count(&replies, StatusCode::NO_CONTENT), 1);
    assert!(
        replies
            .iter()
            .any(|r| ["last_admin", "forbidden"].contains(&r.code())),
        "{:?}",
        replies.iter().map(|r| r.json.clone()).collect::<Vec<_>>()
    );
    assert_eq!(admins(&pool).await, 1);
    assert_eq!(audit_of(&pool, "admin_revoked").await.len(), 1);

    // A disabled account is enabled first.
    let third = create_user(&pool, "third", PASSWORD, NewUser::default()).await;
    sqlx::query("UPDATE users SET disabled_at = now() WHERE id = $1")
        .bind(third)
        .execute(&pool)
        .await
        .unwrap();
    let remaining = if replies[0].status == StatusCode::NO_CONTENT {
        &session
    } else {
        &second
    };
    let disabled = admin_call(remaining, third, true).send(&app).await;
    disabled.assert(StatusCode::CONFLICT);
    assert_eq!(disabled.code(), "user_disabled");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_admin_may_step_down_while_another_remains(pool: PgPool) {
    let first = create_admin(&pool, "first").await;
    create_admin(&pool, "second").await;
    let app = app(pool.clone());
    let session = login(&app, "first", PASSWORD).await;
    admin_call(&session, first, false)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    // The session is no admin's any more.
    get_as("/api/v1/admin/users", &session)
        .send(&app)
        .await
        .assert(StatusCode::FORBIDDEN);
    assert_eq!(admins(&pool).await, 1);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn break_glass_keeps_an_admin_with_a_password(pool: PgPool) {
    let keeper = create_admin(&pool, "keeper").await;
    let sso_admin = create_admin(&pool, "ssoadmin").await;
    let app = app(pool.clone());
    let keeper_session = login(&app, "keeper", PASSWORD).await;
    let sso_session = login(&app, "ssoadmin", PASSWORD).await;
    // The second admin signs in through the provider only; the password form
    // is limited to admins.
    sqlx::query("UPDATE users SET password_hash = NULL WHERE id = $1")
        .bind(sso_admin)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE instance_settings SET password_login = 'break_glass'")
        .execute(&pool)
        .await
        .unwrap();

    for call in [
        admin_call(&sso_session, keeper, false),
        disable_call(&sso_session, keeper, true),
    ] {
        let reply = call.send(&app).await;
        reply.assert(StatusCode::CONFLICT);
        assert_eq!(reply.code(), "no_break_glass_admin");
    }
    // Removing the admin without a password is fine.
    admin_call(&keeper_session, sso_admin, false)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);

    // With password login open to everyone, the rule does not apply.
    admin_call(&keeper_session, sso_admin, true)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    sqlx::query("UPDATE instance_settings SET password_login = 'all'")
        .execute(&pool)
        .await
        .unwrap();
    admin_call(&sso_session, keeper, false)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_password_reset_gives_a_one_time_password(pool: PgPool) {
    let admin = create_admin(&pool, "admin").await;
    let user = create_user(&pool, "user", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let session = login(&app, "admin", PASSWORD).await;
    let user_session = login(&app, "user", PASSWORD).await;
    // Someone guessed: the account is paused for this network.
    for _ in 0..5 {
        try_login(&app, "user", "wrong password typed", "198.51.100.3")
            .await
            .assert(StatusCode::UNAUTHORIZED);
    }
    try_login(&app, "user", PASSWORD, "198.51.100.3")
        .await
        .assert(StatusCode::TOO_MANY_REQUESTS);

    let reply = reset_password(&app, &session, user).await;
    reply.assert(StatusCode::OK);
    let one_time = reply.json["password"].as_str().unwrap().to_owned();
    assert_eq!(one_time.chars().count(), 20);
    get_as("/api/v1/me", &user_session)
        .send(&app)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    try_login(&app, "user", PASSWORD, "198.51.100.4")
        .await
        .assert(StatusCode::UNAUTHORIZED);
    // The pause is lifted, and the new password must be changed.
    let signed_in = try_login(&app, "user", &one_time, "198.51.100.3").await;
    signed_in.assert(StatusCode::OK);
    assert_eq!(signed_in.json["must_change_password"], true);
    assert_eq!(
        audit_of(&pool, "password_reset").await,
        [(
            Some(admin),
            Some(user),
            json!({
                "via": "admin", "sessions_ended": 1, "invitations_revoked": 0,
                "identities_removed": 0,
                "access_keys_revoked": 0
            })
        )]
    );
    let audit: String = sqlx::query_scalar("SELECT string_agg(detail::text, ' ') FROM audit_log")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(!audit.contains(&one_time));

    let own = reset_password(&app, &session, admin).await;
    own.assert(StatusCode::CONFLICT);
    assert_eq!(own.code(), "own_account");
    reset_password(&app, &session, Uuid::now_v7())
        .await
        .assert(StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn every_change_needs_the_step_up(pool: PgPool) {
    create_admin(&pool, "admin").await;
    let user = create_user(&pool, "user", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let session = login(&app, "admin", PASSWORD).await;
    sqlx::query("UPDATE sessions SET authenticated_at = now() - interval '11 minutes'")
        .execute(&pool)
        .await
        .unwrap();
    let calls = || {
        vec![
            admin_call(&session, user, true),
            disable_call(&session, user, true),
            call(
                Method::POST,
                &format!("/api/v1/admin/users/{user}/password-reset"),
            )
            .token(&session),
            call(Method::DELETE, &format!("/api/v1/admin/users/{user}/totp")).token(&session),
            call(Method::PUT, "/api/v1/admin/instance/invite-new-users")
                .token(&session)
                .json(&json!({ "invite_new_users": "everyone" })),
            call(Method::POST, "/api/v1/invitations")
                .token(&session)
                .json(&json!({})),
        ]
    };
    for call in calls() {
        let reply = call.send(&app).await;
        reply.assert(StatusCode::FORBIDDEN);
        assert_eq!(reply.code(), "reauthentication_required");
    }
    // Nothing changed.
    assert_eq!(
        find(&users(&app, &session).await, "user")["is_admin"],
        false
    );
    assert_eq!(
        find(&users(&app, &session).await, "user")["disabled"],
        false
    );

    call(Method::POST, "/api/v1/me/reauthenticate")
        .token(&session)
        .json(&json!({ "password": PASSWORD }))
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    for call in calls() {
        let reply = call.send(&app).await;
        assert!(reply.status.is_success(), "{}", reply.json);
    }
}

/// Creates an invitation as `session` and returns its token.
async fn invite(app: &Router, session: &str) -> String {
    let reply = call(Method::POST, "/api/v1/invitations")
        .token(session)
        .json(&json!({}))
        .send(app)
        .await;
    reply.assert(StatusCode::CREATED);
    let link = reply.json["link"].as_str().unwrap();
    link.split_once('#').unwrap().1.to_owned()
}

/// Whether the invitation page accepts this token.
async fn works(app: &Router, token: &str, ip: &str) -> bool {
    let reply = call(Method::POST, "/api/v1/invitations/check")
        .ip(ip)
        .json(&json!({ "token": token }))
        .send(app)
        .await;
    reply.status == StatusCode::OK
}

async fn reset_totp(app: &Router, session: &str, id: Uuid) -> Reply {
    call(Method::DELETE, &format!("/api/v1/admin/users/{id}/totp"))
        .token(session)
        .send(app)
        .await
}

/// A confirmed TOTP for a user (the stored secret is never read here).
async fn give_totp(pool: &PgPool, id: Uuid) {
    sqlx::query(
        "INSERT INTO totp_credentials (user_id, secret_enc, confirmed_at)
         VALUES ($1, decode(repeat('00', 61), 'hex'), now())",
    )
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn disabling_revokes_invitations_for_good(pool: PgPool) {
    let admin = create_admin(&pool, "admin").await;
    let user = create_user(&pool, "user", PASSWORD, NewUser::default()).await;
    sqlx::query("UPDATE instance_settings SET invite_new_users = 'everyone'")
        .execute(&pool)
        .await
        .unwrap();
    let app = app(pool.clone());
    let session = login(&app, "admin", PASSWORD).await;
    let user_session = login(&app, "user", PASSWORD).await;
    let token = invite(&app, &user_session).await;
    let other = invite(&app, &user_session).await;
    assert!(works(&app, &token, "198.51.100.1").await);

    disable_call(&session, user, true)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    disable_call(&session, user, false)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    // Enabled again, but the invitations stay revoked.
    assert!(!works(&app, &token, "198.51.100.2").await);
    assert!(!works(&app, &other, "198.51.100.3").await);
    assert_eq!(
        audit_of(&pool, "user_disabled").await,
        [(
            Some(admin),
            Some(user),
            json!({ "sessions_ended": 1, "invitations_revoked": 2 })
        )]
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn resets_and_losing_the_role_revoke_invitations(pool: PgPool) {
    create_admin(&pool, "admin").await;
    let user = create_user(&pool, "user", PASSWORD, NewUser::default()).await;
    let helper = create_admin(&pool, "helper").await;
    let app = app(pool.clone());
    let session = login(&app, "admin", PASSWORD).await;

    // A password reset (the account may be in the wrong hands).
    sqlx::query("UPDATE instance_settings SET invite_new_users = 'everyone'")
        .execute(&pool)
        .await
        .unwrap();
    let token = invite(&app, &login(&app, "user", PASSWORD).await).await;
    let reply = reset_password(&app, &session, user).await;
    reply.assert(StatusCode::OK);
    let one_time = reply.json["password"].as_str().unwrap().to_owned();
    assert!(!works(&app, &token, "198.51.100.1").await);
    assert_eq!(
        audit_of(&pool, "password_reset").await[0].2["invitations_revoked"],
        1
    );

    // A TOTP reset.
    sqlx::query("UPDATE users SET must_change_password = false WHERE id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    let token = invite(&app, &login(&app, "user", &one_time).await).await;
    give_totp(&pool, user).await;
    reset_totp(&app, &session, user)
        .await
        .assert(StatusCode::NO_CONTENT);
    assert!(!works(&app, &token, "198.51.100.2").await);
    assert_eq!(
        audit_of(&pool, "totp_reset").await[0].2["invitations_revoked"],
        1
    );

    // Losing the admin role while only admins may invite.
    sqlx::query("UPDATE instance_settings SET invite_new_users = 'admins'")
        .execute(&pool)
        .await
        .unwrap();
    let token = invite(&app, &login(&app, "helper", PASSWORD).await).await;
    admin_call(&session, helper, false)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    admin_call(&session, helper, true)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    assert!(!works(&app, &token, "198.51.100.3").await);
    assert_eq!(
        audit_of(&pool, "admin_revoked").await[0].2,
        json!({ "invitations_revoked": 1 })
    );

    // While everyone may invite, the role is not what lets them invite.
    sqlx::query("UPDATE instance_settings SET invite_new_users = 'everyone'")
        .execute(&pool)
        .await
        .unwrap();
    let token = invite(&app, &login(&app, "helper", PASSWORD).await).await;
    admin_call(&session, helper, false)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    assert!(works(&app, &token, "198.51.100.4").await);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_admin_cannot_take_over_another_admins_account(pool: PgPool) {
    create_admin(&pool, "admin").await;
    let other = create_admin(&pool, "other").await;
    let sso_only = create_user(&pool, "sso", PASSWORD, NewUser::default()).await;
    sqlx::query("UPDATE users SET password_hash = NULL WHERE id = $1")
        .bind(sso_only)
        .execute(&pool)
        .await
        .unwrap();
    give_totp(&pool, other).await;
    let app = app(pool.clone());
    let session = login(&app, "admin", PASSWORD).await;

    for reply in [
        reset_password(&app, &session, other).await,
        reset_totp(&app, &session, other).await,
    ] {
        reply.assert(StatusCode::CONFLICT);
        assert_eq!(reply.code(), "target_is_admin");
    }
    // An account without a password gets none through the API.
    let reply = reset_password(&app, &session, sso_only).await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "single_sign_on_only");
    let no_password: bool =
        sqlx::query_scalar("SELECT password_hash IS NULL FROM users WHERE id = $1")
            .bind(sso_only)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(no_password);

    // Once the role is removed, the reset works (the host CLI is the other way).
    admin_call(&session, other, false)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    reset_totp(&app, &session, other)
        .await
        .assert(StatusCode::NO_CONTENT);
    reset_password(&app, &session, other)
        .await
        .assert(StatusCode::OK);
    assert_eq!(audit_of(&pool, "password_reset").await.len(), 1);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn two_admins_disabling_each_other_leave_one(pool: PgPool) {
    let first = create_admin(&pool, "first").await;
    let second = create_admin(&pool, "second").await;
    let app = app(pool.clone());
    let first_session = login(&app, "first", PASSWORD).await;
    let second_session = login(&app, "second", PASSWORD).await;
    let replies = burst(
        &app,
        vec![
            disable_call(&first_session, second, true),
            disable_call(&second_session, first, true),
        ],
    )
    .await;
    // One wins. The other is refused: its admin is disabled by then, checked
    // again under the lock (`forbidden`), or its session is gone already
    // (`unauthorized`); never both through.
    assert_eq!(
        common::count(&replies, StatusCode::NO_CONTENT),
        1,
        "{:?}",
        replies.iter().map(|r| r.json.clone()).collect::<Vec<_>>()
    );
    let refused = replies
        .iter()
        .find(|r| r.status != StatusCode::NO_CONTENT)
        .unwrap();
    assert!(
        ["forbidden", "unauthorized", "last_admin"].contains(&refused.code()),
        "{}",
        refused.json
    );
    assert_eq!(admins(&pool).await, 1);
    assert_eq!(audit_of(&pool, "user_disabled").await.len(), 1);
}
