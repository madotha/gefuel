//! First run (architecture, section 6 "First run"): the `admin` user, the
//! generated or configured initial password, the forced password change and
//! the setup wizard's endpoints.

use crate::common;

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use gefuel::{
    auth::password::Hasher,
    first_run::{self, Outcome},
    secret::Secret,
};
use serde_json::{Value, json};
use sqlx::PgPool;

use common::{
    CLIENT, NewUser, app, audit_actions, call, create_user, get, get_as, login, try_login,
};

const ENV_PASSWORD: &str = "the initial passphrase from env";
const NEW_PASSWORD: &str = "my own new long passphrase";

async fn start(pool: &PgPool, initial: Option<&str>) -> Outcome {
    let initial = initial.map(|p| Secret::new(p.to_owned()));
    first_run::ensure_admin(pool, &Hasher::default(), initial.as_ref())
        .await
        .unwrap()
}

/// A start that generated a password; returns it.
async fn start_generating(pool: &PgPool) -> String {
    match start(pool, None).await {
        Outcome::Generated { password, .. } => password.expose().clone(),
        other => panic!("expected a generated password, got {other:?}"),
    }
}

/// Moves the generation time back, as if the last start was a while ago.
async fn age_generated_password(pool: &PgPool) {
    sqlx::query(
        "UPDATE users SET initial_password_generated_at = initial_password_generated_at - interval '2 minutes'
         WHERE initial_password_generated_at IS NOT NULL",
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn users(pool: &PgPool) -> Vec<(String, bool, bool)> {
    sqlx::query_as("SELECT username, is_admin, must_change_password FROM users ORDER BY username")
        .fetch_all(pool)
        .await
        .unwrap()
}

// ------------------------------------------------------------- admin creation

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_fresh_start_creates_exactly_one_admin_with_a_generated_password(pool: PgPool) {
    let password = start_generating(&pool).await;
    assert_eq!(password.chars().count(), 20);
    assert_eq!(users(&pool).await, [("admin".to_owned(), true, true)]);
    let detail: Value =
        sqlx::query_scalar("SELECT detail FROM audit_log WHERE action = 'first_run_admin_created'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(detail, json!({"password": "generated"}));
    assert!(!detail.to_string().contains(&password));

    let reply = try_login(&app(pool.clone()), "admin", &password, CLIENT).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["must_change_password"], true);
    assert_eq!(reply.json["is_admin"], true);
    assert_eq!(reply.json["setup_pending"], true);

    // Users exist now: later starts create nobody.
    assert!(matches!(start(&pool, None).await, Outcome::Nothing));
    assert!(matches!(
        start(&pool, Some(ENV_PASSWORD)).await,
        Outcome::Nothing
    ));
    assert_eq!(users(&pool).await.len(), 1);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn initial_admin_password_from_the_environment_is_used_and_never_replaced(pool: PgPool) {
    assert!(matches!(
        start(&pool, Some(ENV_PASSWORD)).await,
        Outcome::CreatedFromEnv
    ));
    assert_eq!(users(&pool).await, [("admin".to_owned(), true, true)]);
    let generated_at: Option<time::OffsetDateTime> =
        sqlx::query_scalar("SELECT initial_password_generated_at FROM users")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(generated_at.is_none(), "not a generated password");
    // Not replaced at a restart, used or not.
    assert!(matches!(start(&pool, None).await, Outcome::Nothing));
    let reply = try_login(&app(pool.clone()), "admin", ENV_PASSWORD, CLIENT).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["must_change_password"], true);
    let detail: Value =
        sqlx::query_scalar("SELECT detail FROM audit_log WHERE action = 'first_run_admin_created'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(detail, json!({"password": "environment"}));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_generated_password_is_replaced_at_every_start_until_it_is_used(pool: PgPool) {
    let first = start_generating(&pool).await;
    // Another start at the same moment (a second replica) keeps it.
    assert!(matches!(
        start(&pool, None).await,
        Outcome::RecentlyGenerated
    ));

    age_generated_password(&pool).await;
    let second = match start(&pool, None).await {
        Outcome::Generated { password, replaced } => {
            assert!(replaced);
            password.expose().clone()
        }
        other => panic!("expected a new password, got {other:?}"),
    };
    assert_ne!(first, second);
    assert_eq!(users(&pool).await.len(), 1);
    let app = app(pool.clone());
    try_login(&app, "admin", &first, CLIENT)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    // Used now: later starts leave it alone.
    try_login(&app, "admin", &second, CLIENT)
        .await
        .assert(StatusCode::OK);
    age_generated_password(&pool).await;
    assert!(matches!(start(&pool, None).await, Outcome::Nothing));
    login(&app, "admin", &second).await;
    assert!(
        audit_actions(&pool)
            .await
            .contains(&"first_run_password_replaced".to_owned())
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_unused_generated_password_gives_way_to_a_configured_one(pool: PgPool) {
    let generated = start_generating(&pool).await;
    age_generated_password(&pool).await;
    assert!(matches!(
        start(&pool, Some(ENV_PASSWORD)).await,
        Outcome::ReplacedFromEnv
    ));
    let app = app(pool.clone());
    try_login(&app, "admin", &generated, CLIENT)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    login(&app, "admin", ENV_PASSWORD).await;
    age_generated_password(&pool).await;
    assert!(matches!(start(&pool, None).await, Outcome::Nothing));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn concurrent_starts_create_exactly_one_admin(pool: PgPool) {
    let hasher = Arc::new(Hasher::default());
    let mut starts = tokio::task::JoinSet::new();
    for _ in 0..6 {
        let pool = pool.clone();
        let hasher = Arc::clone(&hasher);
        starts.spawn(async move { first_run::ensure_admin(&pool, &hasher, None).await });
    }
    let outcomes: Vec<Outcome> = starts
        .join_all()
        .await
        .into_iter()
        .map(Result::unwrap)
        .collect();
    let created = outcomes
        .iter()
        .filter(|o| {
            matches!(
                o,
                Outcome::Generated {
                    replaced: false,
                    ..
                }
            )
        })
        .count();
    let waited = outcomes
        .iter()
        .filter(|o| matches!(o, Outcome::RecentlyGenerated))
        .count();
    assert_eq!((created, waited), (1, 5), "{outcomes:?}");
    assert_eq!(users(&pool).await.len(), 1);
    let created_entries = audit_actions(&pool)
        .await
        .iter()
        .filter(|a| *a == "first_run_admin_created")
        .count();
    assert_eq!(created_entries, 1);
}

// ---------------------------------------------------- forced password change

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_first_admin_can_only_change_the_password_until_it_did(pool: PgPool) {
    let password = start_generating(&pool).await;
    let app = app(pool.clone());
    let token = login(&app, "admin", &password).await;

    for (method, path) in [
        (Method::GET, "/api/v1/me"),
        (Method::GET, "/api/v1/admin/instance"),
        (Method::PUT, "/api/v1/admin/instance"),
        (Method::POST, "/api/v1/admin/setup/complete"),
        (Method::GET, "/api/v1/me/sessions"),
    ] {
        let reply = call(method.clone(), path)
            .token(&token)
            .json(&json!({}))
            .send(&app)
            .await;
        reply.assert(StatusCode::FORBIDDEN);
        assert_eq!(reply.code(), "password_change_required", "{method} {path}");
    }

    let reply = call(Method::POST, "/api/v1/me/password")
        .token(&token)
        .json(&json!({"current_password": password, "new_password": NEW_PASSWORD}))
        .send(&app)
        .await;
    reply.assert(StatusCode::NO_CONTENT);
    let renewed = reply.token().unwrap();
    get_as("/api/v1/me", &token)
        .send(&app)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    let me = get_as("/api/v1/me", &renewed).send(&app).await;
    me.assert(StatusCode::OK);
    assert_eq!(me.json["must_change_password"], false);
    assert_eq!(me.json["setup_pending"], true);
    get_as("/api/v1/admin/instance", &renewed)
        .send(&app)
        .await
        .assert(StatusCode::OK);
}

fn change_password(token: &str, current: &str, new: &str, username: Option<&str>) -> common::Call {
    let mut body = json!({"current_password": current, "new_password": new});
    if let Some(name) = username {
        body["new_username"] = json!(name);
    }
    call(Method::POST, "/api/v1/me/password")
        .token(token)
        .json(&body)
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_admin_may_pick_another_username_with_the_new_password(pool: PgPool) {
    let password = start_generating(&pool).await;
    create_user(&pool, "taken", NEW_PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "admin", &password).await;

    for (name, new, field, code) in [
        ("not valid!", NEW_PASSWORD, "new_username", "invalid"),
        ("Taken", NEW_PASSWORD, "new_username", "taken"),
        ("Max.Muster", "max.muster", "new_password", "too_short"),
        (
            "a-passphrase-name",
            "a-passphrase-name",
            "new_password",
            "same_as_username",
        ),
    ] {
        let reply = change_password(&token, &password, new, Some(name))
            .send(&app)
            .await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.json["errors"],
            json!([{"field": field, "code": code}]),
            "{name}"
        );
    }

    let reply = change_password(&token, &password, NEW_PASSWORD, Some(" Max.Muster "))
        .send(&app)
        .await;
    reply.assert(StatusCode::NO_CONTENT);
    let me = get_as("/api/v1/me", &reply.token().unwrap())
        .send(&app)
        .await;
    assert_eq!(me.json["username"], "max.muster");
    assert_eq!(me.json["is_admin"], true);
    try_login(&app, "admin", NEW_PASSWORD, CLIENT)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    login(&app, "MAX.muster", NEW_PASSWORD).await;
    let detail: Value =
        sqlx::query_scalar("SELECT detail FROM audit_log WHERE action = 'username_changed'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(detail, json!({"from": "admin", "to": "max.muster"}));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn other_users_cannot_change_their_username(pool: PgPool) {
    create_user(&pool, "alice", NEW_PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "alice", NEW_PASSWORD).await;
    let reply = change_password(&token, NEW_PASSWORD, "another long passphrase", Some("bob"))
        .send(&app)
        .await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        reply.json["errors"],
        json!([{"field": "new_username", "code": "not_allowed"}])
    );
    // An empty or unchanged name is no change.
    change_password(&token, NEW_PASSWORD, "another long passphrase", Some(""))
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
}

// ------------------------------------------------------------------- wizard

/// The admin after the forced change; returns the session token.
async fn finished_password_step(pool: &PgPool, app: &axum::Router) -> String {
    let password = start_generating(pool).await;
    let token = login(app, "admin", &password).await;
    let reply = change_password(&token, &password, NEW_PASSWORD, None)
        .send(app)
        .await;
    reply.assert(StatusCode::NO_CONTENT);
    reply.token().unwrap()
}

fn settings(name: &str, language: &str, currency: &str) -> Value {
    json!({"instance_name": name, "default_language": language, "default_currency": currency})
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_wizard_endpoints_are_for_admins_only(pool: PgPool) {
    create_user(&pool, "alice", NEW_PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let alice = login(&app, "alice", NEW_PASSWORD).await;
    for (method, path) in [
        (Method::GET, "/api/v1/admin/instance"),
        (Method::PUT, "/api/v1/admin/instance"),
        (Method::POST, "/api/v1/admin/setup/complete"),
    ] {
        let body = settings("Mine", "de", "CHF");
        let as_alice = call(method.clone(), path)
            .token(&alice)
            .json(&body)
            .send(&app)
            .await;
        as_alice.assert(StatusCode::FORBIDDEN);
        assert_eq!(as_alice.code(), "forbidden");
        call(method.clone(), path)
            .json(&body)
            .send(&app)
            .await
            .assert(StatusCode::UNAUTHORIZED);
    }
    let me = get_as("/api/v1/me", &alice).send(&app).await;
    assert_eq!(
        me.json["setup_pending"], false,
        "only admins see the wizard"
    );
    let stored: Option<time::OffsetDateTime> =
        sqlx::query_scalar("SELECT setup_completed_at FROM instance_settings")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(stored.is_none());
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn instance_settings_are_validated(pool: PgPool) {
    let app = app(pool.clone());
    let token = finished_password_step(&pool, &app).await;
    let put = |body: Value| {
        call(Method::PUT, "/api/v1/admin/instance")
            .token(&token)
            .json(&body)
    };

    let reply = put(settings("  ", "fr", "chf")).send(&app).await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        reply.json["errors"],
        json!([
            {"field": "instance_name", "code": "required"},
            {"field": "default_language", "code": "unsupported"},
            {"field": "default_currency", "code": "unknown_currency"},
        ]),
        "every problem at once"
    );
    for (body, field, code) in [
        (
            settings(&"x".repeat(101), "de", "CHF"),
            "instance_name",
            "too_long",
        ),
        (
            settings("Tab\there", "de", "CHF"),
            "instance_name",
            "invalid",
        ),
        (settings("Ok", "", "CHF"), "default_language", "unsupported"),
        (
            settings("Ok", "de", "XXX"),
            "default_currency",
            "unknown_currency",
        ),
        (
            settings("Ok", "de", "CHFF"),
            "default_currency",
            "unknown_currency",
        ),
    ] {
        let reply = put(body).send(&app).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.json["errors"],
            json!([{"field": field, "code": code}])
        );
    }
    // Unknown fields and missing fields are refused too.
    put(json!({"instance_name": "Ok", "default_language": "de"}))
        .send(&app)
        .await
        .assert(StatusCode::UNPROCESSABLE_ENTITY);
    let mut extra = settings("Ok", "de", "CHF");
    extra["password_login"] = json!("break_glass");
    put(extra)
        .send(&app)
        .await
        .assert(StatusCode::UNPROCESSABLE_ENTITY);

    let name = "x".repeat(100);
    let reply = put(settings(&format!(" {name} "), "de", "CHF"))
        .send(&app)
        .await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["instance_name"], name.as_str());
    assert!(
        !audit_actions(&pool)
            .await
            .contains(&"setup_completed".to_owned())
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_whole_wizard_ends_with_setup_completed_at(pool: PgPool) {
    let app = app(pool.clone());
    let token = finished_password_step(&pool, &app).await;

    let before = get_as("/api/v1/admin/instance", &token).send(&app).await;
    before.assert(StatusCode::OK);
    assert_eq!(before.json["setup_completed_at"], Value::Null);
    assert_eq!(before.json["password_login"], "all");

    let reply = call(Method::PUT, "/api/v1/admin/instance")
        .token(&token)
        .json(&settings("Familie Muster", "de", "CHF"))
        .send(&app)
        .await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["instance_name"], "Familie Muster");
    assert_eq!(reply.json["default_language"], "de");
    assert_eq!(reply.json["default_currency"], "CHF");
    assert_eq!(reply.json["setup_completed_at"], Value::Null);
    let public = get(&app, "/api/v1/instance").await;
    assert_eq!(public.json["instance_name"], "Familie Muster");
    assert_eq!(public.json["default_language"], "de");

    // Steps 3 to 5 (TOTP, single sign-on, first vehicle) have no endpoints yet.
    let done = call(Method::POST, "/api/v1/admin/setup/complete")
        .token(&token)
        .send(&app)
        .await;
    done.assert(StatusCode::OK);
    let completed_at = done.json["setup_completed_at"].as_str().unwrap().to_owned();
    let me = get_as("/api/v1/me", &token).send(&app).await;
    assert_eq!(me.json["setup_pending"], false);

    // Again: nothing changes.
    let again = call(Method::POST, "/api/v1/admin/setup/complete")
        .token(&token)
        .send(&app)
        .await;
    again.assert(StatusCode::OK);
    assert_eq!(again.json["setup_completed_at"], completed_at.as_str());

    let actions = audit_actions(&pool).await;
    for action in [
        "first_run_admin_created",
        "login_succeeded",
        "password_changed",
        "instance_settings_changed",
        "setup_completed",
    ] {
        assert!(
            actions.contains(&action.to_owned()),
            "{action}: {actions:?}"
        );
    }
    assert_eq!(
        actions.iter().filter(|a| *a == "setup_completed").count(),
        1
    );
    let detail: Value = sqlx::query_scalar(
        "SELECT detail FROM audit_log WHERE action = 'instance_settings_changed'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        detail,
        json!({"instance_name": "Familie Muster", "default_language": "de", "default_currency": "CHF"})
    );
}

/// "What's new": new accounts start with the running release, everyone else with nothing, and
/// what was seen never goes back.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_seen_news_only_move_forward(pool: PgPool) {
    let running = gefuel::version::running();
    start(&pool, Some("an initial passphrase")).await;
    let seen: Option<String> = sqlx::query_scalar("SELECT news_seen FROM users")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(seen.as_deref(), Some(running), "the first admin");
    let invited = gefuel::db::users::create(&pool, "invited", "Invited", None)
        .await
        .unwrap();
    let seen: Option<String> = sqlx::query_scalar("SELECT news_seen FROM users WHERE id = $1")
        .bind(invited)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(seen.as_deref(), Some(running), "a new account");

    // An account from before: nothing seen yet.
    create_user(&pool, "driver", "correct horse battery", NewUser::default()).await;
    let app = app(pool);
    let token = login(&app, "driver", "correct horse battery").await;
    let me = get_as("/api/v1/me", &token).send(&app).await;
    assert_eq!(me.json["news_seen"], Value::Null);
    // Told only here: the public files of the web app name no version.
    assert_eq!(me.json["news_releases"], json!(gefuel::version::NEWS));
    let patch = |body: Value| {
        call(Method::PATCH, "/api/v1/me")
            .token(&token)
            .json(&body)
            .send(&app)
    };
    // Compared as numbers: 0.5.10 is newer than 0.5.9; an older device takes nothing back.
    for (sent, stored) in [
        ("0.5.9", "0.5.9"),
        ("0.5.10", "0.5.10"),
        ("0.5.9", "0.5.10"),
        (running, running),
        ("0.5.10", running),
    ] {
        let reply = patch(json!({ "news_seen": sent })).await;
        reply.assert(StatusCode::OK);
        assert_eq!(reply.json["news_seen"], stored, "sent {sent}");
    }
    let reply = patch(json!({ "color_mode": "dark" })).await;
    assert_eq!(reply.json["news_seen"], running, "left out: unchanged");
    for (sent, code) in [
        ("99999.0.0", "out_of_range"),
        ("0.6", "invalid"),
        ("0.6.0-dev", "invalid"),
        ("", "invalid"),
    ] {
        let reply = patch(json!({ "news_seen": sent })).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.json["errors"],
            json!([{ "field": "news_seen", "code": code }]),
            "{sent}"
        );
    }
}

/// The hint to install the app: closed for good and for this account only, the first time counts.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_install_hint_closes_once_and_for_good(pool: PgPool) {
    create_user(&pool, "driver", "correct horse battery", NewUser::default()).await;
    create_user(&pool, "other", "correct horse battery", NewUser::default()).await;
    let app = app(pool);
    let token = login(&app, "driver", "correct horse battery").await;
    let me = get_as("/api/v1/me", &token).send(&app).await;
    assert_eq!(me.json["install_hint_closed_at"], Value::Null);
    let created = me.json["created_at"].as_str().unwrap();
    assert!(created.contains('T'), "an RFC 3339 time: {created}");

    let patch = |body: Value| {
        call(Method::PATCH, "/api/v1/me")
            .token(&token)
            .json(&body)
            .send(&app)
    };
    let refused = patch(json!({ "install_hint_closed": false })).await;
    refused.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        refused.json["errors"],
        json!([{ "field": "install_hint_closed", "code": "invalid" }])
    );
    let other_field = patch(json!({ "color_mode": "dark" })).await;
    assert_eq!(other_field.json["install_hint_closed_at"], Value::Null);

    let closed = patch(json!({ "install_hint_closed": true })).await;
    closed.assert(StatusCode::OK);
    let at = closed.json["install_hint_closed_at"].clone();
    assert!(at.is_string());
    let again = patch(json!({ "install_hint_closed": true })).await;
    assert_eq!(again.json["install_hint_closed_at"], at);
    let me = get_as("/api/v1/me", &token).send(&app).await;
    assert_eq!(me.json["install_hint_closed_at"], at);

    let token = login(&app, "other", "correct horse battery").await;
    let me = get_as("/api/v1/me", &token).send(&app).await;
    assert_eq!(me.json["install_hint_closed_at"], Value::Null);
}

/// Where the fields of the form stand: a choice of this account, one field at a time.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_fields_of_the_form_are_the_users_choice(pool: PgPool) {
    create_user(&pool, "driver", "correct horse battery", NewUser::default()).await;
    create_user(&pool, "other", "correct horse battery", NewUser::default()).await;
    let app = app(pool);
    let token = login(&app, "driver", "correct horse battery").await;
    let me = get_as("/api/v1/me", &token).send(&app).await;
    assert_eq!(me.json["form_fields"], json!({ "fuel_stop": {} }));

    let patch = |places: Value| {
        call(Method::PATCH, "/api/v1/me")
            .token(&token)
            .json(&json!({ "form_fields": { "fuel_stop": places } }))
            .send(&app)
    };
    patch(json!({ "trip_a": "form", "from_the_future": "form" }))
        .await
        .assert(StatusCode::OK);
    let both = patch(json!({ "note": "hidden" })).await;
    let chosen = json!({ "fuel_stop": { "trip_a": "form", "note": "hidden" } });
    assert_eq!(both.json["form_fields"], chosen);

    // Refused as a whole, with every other field of the request.
    let refused = call(Method::PATCH, "/api/v1/me")
        .token(&token)
        .json(&json!({
            "color_mode": "dark",
            "form_fields": { "fuel_stop": { "trip_a": "more", "date": "hidden" } }
        }))
        .send(&app)
        .await;
    refused.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        refused.json["errors"],
        json!([{ "field": "form_fields", "code": "invalid" }])
    );
    let me = get_as("/api/v1/me", &token).send(&app).await;
    assert_eq!(me.json["form_fields"], chosen);
    assert_ne!(me.json["color_mode"], "dark");

    let standard = patch(Value::Null).await;
    assert_eq!(standard.json["form_fields"], json!({ "fuel_stop": {} }));
    patch(json!({ "trip_b": "more" })).await;
    let token = login(&app, "other", "correct horse battery").await;
    let me = get_as("/api/v1/me", &token).send(&app).await;
    assert_eq!(me.json["form_fields"], json!({ "fuel_stop": {} }));
}

/// The tiles of the overview: a choice of this account, always the whole list.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_tiles_of_the_overview_are_the_users_choice(pool: PgPool) {
    create_user(&pool, "driver", "correct horse battery", NewUser::default()).await;
    create_user(&pool, "other", "correct horse battery", NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "driver", "correct horse battery").await;
    let board = |token: String| {
        let app = &app;
        async move {
            let me = get_as("/api/v1/me", &token).send(app).await;
            me.assert(StatusCode::OK);
            me.json["board"].clone()
        }
    };
    let patch = |body: Value| {
        call(Method::PATCH, "/api/v1/me/board")
            .token(&token)
            .json(&body)
            .send(&app)
    };
    let standard = json!({ "tiles": null });
    assert_eq!(board(token.clone()).await, standard);

    // An empty list is a choice, not the standard.
    for tiles in [
        json!(["price", "cost_per_km", "consumption"]),
        json!([]),
        json!(["year_compare", "fuel_month"]),
    ] {
        let chosen = json!({ "tiles": tiles });
        let reply = patch(chosen.clone()).await;
        reply.assert(StatusCode::OK);
        assert_eq!(reply.json["board"], chosen);
        assert_eq!(board(token.clone()).await, chosen);
    }
    let chosen = json!({ "tiles": ["year_compare", "fuel_month"] });

    // Refused as a whole.
    for (tiles, field, code) in [
        (json!(["price", "from_the_future"]), "tiles", "unknown"),
        (json!(["price", "price"]), "tiles", "duplicate"),
        (json!(vec!["price"; 17]), "tiles", "too_many"),
        (json!("price"), "body", "invalid"),
        (json!([1]), "body", "invalid"),
    ] {
        let refused = patch(json!({ "tiles": tiles })).await;
        refused.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            refused.json["errors"],
            json!([{ "field": field, "code": code }]),
            "{tiles}"
        );
    }
    patch(json!({ "user_id": null }))
        .await
        .assert(StatusCode::UNPROCESSABLE_ENTITY);
    // Left out: as it is.
    assert_eq!(patch(json!({})).await.json["board"], chosen);
    assert_eq!(board(token.clone()).await, chosen);

    // Nobody else's, and nobody's without a session.
    let other = login(&app, "other", "correct horse battery").await;
    assert_eq!(board(other).await, standard);
    call(Method::PATCH, "/api/v1/me/board")
        .json(&json!({ "tiles": [] }))
        .send(&app)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    assert_eq!(board(token.clone()).await, chosen);

    // What a newer release stored: the tiles this one knows.
    sqlx::query("UPDATE users SET board = $1::text::jsonb WHERE username = 'driver'")
        .bind(r#"{"tiles":["from_the_future","price"]}"#)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(board(token.clone()).await, json!({ "tiles": ["price"] }));

    let back = patch(standard.clone()).await;
    back.assert(StatusCode::OK);
    assert_eq!(back.json["board"], standard);
    let stored: String =
        sqlx::query_scalar("SELECT board::text FROM users WHERE username = 'driver'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(stored, "{}");
}

/// The columns of the history: a choice of this account, always the whole list.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_columns_of_the_history_are_the_users_choice(pool: PgPool) {
    create_user(&pool, "driver", "correct horse battery", NewUser::default()).await;
    create_user(&pool, "other", "correct horse battery", NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "driver", "correct horse battery").await;
    let patch = |body: Value| {
        call(Method::PATCH, "/api/v1/me")
            .token(&token)
            .json(&body)
            .send(&app)
    };
    let me = get_as("/api/v1/me", &token).send(&app).await;
    assert_eq!(me.json["history_columns"], Value::Null);

    // An empty list is a choice, not the standard.
    for columns in [json!([]), json!(["paid", "note", "pump_price"])] {
        let reply = patch(json!({ "history_columns": columns })).await;
        reply.assert(StatusCode::OK);
        assert_eq!(reply.json["history_columns"], columns);
    }
    let chosen = json!(["paid", "note", "pump_price"]);
    for (columns, code) in [
        (json!(["paid", "from_the_future"]), "unknown"),
        (json!(["paid", "paid"]), "duplicate"),
        (json!(vec!["paid"; 25]), "too_many"),
    ] {
        // Refused as a whole, with what else was sent.
        let refused = patch(json!({ "history_columns": columns, "costs_hidden": true })).await;
        refused.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            refused.json["errors"],
            json!([{ "field": "history_columns", "code": code }])
        );
    }
    // Left out: as it is; and nobody else's.
    let me = patch(json!({})).await;
    assert_eq!(me.json["history_columns"], chosen);
    assert_eq!(me.json["costs_hidden"], false);
    let other = login(&app, "other", "correct horse battery").await;
    let me = get_as("/api/v1/me", &other).send(&app).await;
    assert_eq!(me.json["history_columns"], Value::Null);

    let back = patch(json!({ "history_columns": null })).await;
    assert_eq!(back.json["history_columns"], Value::Null);
}
