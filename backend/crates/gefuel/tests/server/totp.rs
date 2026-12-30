//! TOTP as second factor (architecture, section 6 "TOTP"): set-up with step-up
//! and confirmation, recovery codes, the login step, replay, pauses, switching
//! off, admin and operator resets. Against a real PostgreSQL.

use crate::common;

use axum::{
    Router,
    http::{Method, StatusCode},
};
use gefuel::{
    admin_cli,
    auth::totp::{code_for_step, now_unix, step_of},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use common::{
    CLIENT, COOKIE, NewUser, Reply, app, app_with, audit_actions, burst, call, config_with, count,
    create_user, get_as, login, try_login,
};

const PASSWORD: &str = "correct horse battery";

fn now_step() -> u64 {
    step_of(now_unix())
}

fn post(path: &str, token: &str, body: &Value) -> common::Call {
    call(Method::POST, path).token(token).json(body)
}

/// What an enrolment left the test: the secret (as the app holds it), the
/// recovery codes as shown, and the step whose code confirmed it.
struct Enrolled {
    secret: Vec<u8>,
    recovery_codes: Vec<String>,
    step: u64,
}

impl Enrolled {
    fn code(&self, step: u64) -> String {
        code_for_step(&self.secret, step)
    }
}

/// Starts the set-up and returns its answer.
async fn setup(app: &Router, token: &str) -> Reply {
    call(Method::POST, "/api/v1/me/totp/setup")
        .token(token)
        .send(app)
        .await
}

fn secret_of(reply: &Reply) -> Vec<u8> {
    let base32 = reply.json["secret"].as_str().unwrap();
    totp_rs::Secret::try_from_base32(base32)
        .unwrap()
        .as_bytes()
        .to_vec()
}

/// Sets TOTP up for the session's user.
async fn enrol(app: &Router, token: &str) -> Enrolled {
    let reply = setup(app, token).await;
    reply.assert(StatusCode::OK);
    let secret = secret_of(&reply);
    let step = now_step();
    let reply = post(
        "/api/v1/me/totp/confirm",
        token,
        &json!({ "code": code_for_step(&secret, step) }),
    )
    .send(app)
    .await;
    reply.assert(StatusCode::OK);
    let recovery_codes = reply.json["recovery_codes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|code| code.as_str().unwrap().to_owned())
        .collect();
    Enrolled {
        secret,
        recovery_codes,
        step,
    }
}

/// The password step of a login with TOTP: returns the waiting session's token.
async fn password_step(app: &Router, username: &str) -> String {
    password_step_from(app, username, CLIENT).await
}

/// The same from another client address (each network may make 10 password
/// and code checks a minute).
async fn password_step_from(app: &Router, username: &str, ip: &str) -> String {
    let reply = try_login(app, username, PASSWORD, ip).await;
    reply.assert(StatusCode::ACCEPTED);
    assert_eq!(reply.json, json!({ "second_factor": "totp" }));
    reply.token().unwrap()
}

async fn totp_step(app: &Router, pending: &str, code: &str) -> Reply {
    post("/api/v1/auth/totp", pending, &json!({ "code": code }))
        .send(app)
        .await
}

/// A code that is wrong now (and for the neighbouring steps).
fn wrong_code(enrolled: &Enrolled) -> &'static str {
    let now = now_step();
    let near: Vec<String> = (now - 1..=now + 1)
        .map(|step| enrolled.code(step))
        .collect();
    ["111111", "222222", "333333", "444444"]
        .into_iter()
        .find(|code| !near.iter().any(|near| near == code))
        .unwrap()
}

/// The number of wrong codes counted for the user's authenticator.
async fn failed_codes(pool: &PgPool, user: Uuid) -> i32 {
    sqlx::query_scalar("SELECT failed_codes FROM totp_credentials WHERE user_id = $1")
        .bind(user)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// The user's sessions (active and waiting).
async fn sessions_of(pool: &PgPool, user: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM sessions WHERE user_id = $1")
        .bind(user)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn status(app: &Router, token: &str) -> Value {
    let reply = get_as("/api/v1/me/totp", token).send(app).await;
    reply.assert(StatusCode::OK);
    reply.json
}

/// A user with TOTP on, signed out again.
async fn user_with_totp(pool: &PgPool, app: &Router, name: &str) -> (Uuid, Enrolled) {
    let id = create_user(pool, name, PASSWORD, NewUser::default()).await;
    let token = login(app, name, PASSWORD).await;
    let enrolled = enrol(app, &token).await;
    call(Method::POST, "/api/v1/auth/logout")
        .token(&token)
        .send(app)
        .await
        .assert(StatusCode::NO_CONTENT);
    (id, enrolled)
}

// ------------------------------------------------------------------ set-up

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn setting_up_needs_the_password_typed_within_ten_minutes(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "alice", PASSWORD).await;
    sqlx::query("UPDATE sessions SET authenticated_at = now() - interval '10 minutes 1 second'")
        .execute(&pool)
        .await
        .unwrap();
    let reply = setup(&app, &token).await;
    reply.assert(StatusCode::FORBIDDEN);
    assert_eq!(reply.code(), "reauthentication_required");
    post(
        "/api/v1/me/totp/confirm",
        &token,
        &json!({ "code": "123456" }),
    )
    .send(&app)
    .await
    .assert(StatusCode::FORBIDDEN);

    // A wrong password does not help and is counted like one at a password change.
    let reply = post(
        "/api/v1/me/reauthenticate",
        &token,
        &json!({ "password": "not my password" }),
    )
    .send(&app)
    .await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        reply.json["errors"],
        json!([{"field": "password", "code": "incorrect"}])
    );
    setup(&app, &token).await.assert(StatusCode::FORBIDDEN);

    post(
        "/api/v1/me/reauthenticate",
        &token,
        &json!({ "password": PASSWORD }),
    )
    .send(&app)
    .await
    .assert(StatusCode::NO_CONTENT);
    setup(&app, &token).await.assert(StatusCode::OK);
    let actions = audit_actions(&pool).await;
    assert!(actions.contains(&"password_check_failed".to_owned()));
    assert!(actions.contains(&"reauthenticated".to_owned()));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn set_up_shows_the_secret_once_and_confirms_with_a_code(pool: PgPool) {
    let id = create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    sqlx::query("UPDATE instance_settings SET instance_name = 'The Smiths'")
        .execute(&pool)
        .await
        .unwrap();
    let app = app(pool.clone());
    let token = login(&app, "alice", PASSWORD).await;
    assert_eq!(
        status(&app, &token).await,
        json!({"enabled": false, "recovery_codes_left": 0})
    );

    let reply = setup(&app, &token).await;
    reply.assert(StatusCode::OK);
    let base32 = reply.json["secret"].as_str().unwrap().to_owned();
    assert_eq!(base32.len(), 32, "160 bits in base 32");
    let uri = reply.json["otpauth_uri"].as_str().unwrap();
    assert_eq!(
        uri,
        format!(
            "otpauth://totp/The%20Smiths:alice?secret={base32}&issuer=The%20Smiths\
             &algorithm=SHA1&digits=6&period=30"
        )
    );
    let rows = reply.json["qr_rows"].as_array().unwrap();
    assert!(rows.len() >= 21);
    assert!(
        rows.iter()
            .all(|row| row.as_str().unwrap().len() == rows.len())
    );
    let secret = secret_of(&reply);
    assert_eq!(secret.len(), 20);

    // Stored encrypted only.
    let stored: Vec<u8> =
        sqlx::query_scalar("SELECT secret_enc FROM totp_credentials WHERE user_id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!stored.windows(secret.len()).any(|w| w == secret.as_slice()));
    assert!(!String::from_utf8_lossy(&stored).contains(&base32));

    // Not on until confirmed: the login still needs only the password.
    assert!(!status(&app, &token).await["enabled"].as_bool().unwrap());
    try_login(&app, "alice", PASSWORD, "192.0.2.50")
        .await
        .assert(StatusCode::OK);

    // A new set-up replaces an unconfirmed one: the first secret is void.
    let reply = setup(&app, &token).await;
    let second = secret_of(&reply);
    assert_ne!(second, secret);
    let step = now_step();
    let reply = post(
        "/api/v1/me/totp/confirm",
        &token,
        &json!({ "code": code_for_step(&secret, step) }),
    )
    .send(&app)
    .await;
    if code_for_step(&secret, step) != code_for_step(&second, step) {
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.json["errors"],
            json!([{"field": "code", "code": "incorrect"}])
        );
    }
    for wrong in ["", "12345", "abcdef", "1234567"] {
        post("/api/v1/me/totp/confirm", &token, &json!({ "code": wrong }))
            .send(&app)
            .await
            .assert(StatusCode::UNPROCESSABLE_ENTITY);
    }

    let reply = post(
        "/api/v1/me/totp/confirm",
        &token,
        &json!({ "code": code_for_step(&second, step) }),
    )
    .send(&app)
    .await;
    reply.assert(StatusCode::OK);
    let codes: Vec<&str> = reply.json["recovery_codes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap())
        .collect();
    assert_eq!(codes.len(), 10);
    for code in &codes {
        assert_eq!(code.len(), 14, "{code}");
        assert_eq!(code.matches('-').count(), 2, "{code}");
    }
    assert_eq!(
        status(&app, &token).await,
        json!({"enabled": true, "recovery_codes_left": 10})
    );
    // Only hashes are stored.
    let dump: String = sqlx::query_scalar(
        "SELECT string_agg(encode(code_hash, 'escape'), ' ') FROM totp_recovery_codes",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    for code in &codes {
        assert!(!dump.contains(&code.replace('-', "")));
    }

    // On is on: no second set-up, no second confirmation.
    let reply = setup(&app, &token).await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "totp_already_enabled");
    let reply = post(
        "/api/v1/me/totp/confirm",
        &token,
        &json!({ "code": code_for_step(&second, step + 1) }),
    )
    .send(&app)
    .await;
    reply.assert(StatusCode::CONFLICT);
    assert!(
        audit_actions(&pool)
            .await
            .contains(&"totp_enabled".to_owned())
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn confirming_without_a_set_up_is_a_conflict(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool);
    let token = login(&app, "alice", PASSWORD).await;
    let reply = post(
        "/api/v1/me/totp/confirm",
        &token,
        &json!({ "code": "123456" }),
    )
    .send(&app)
    .await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "totp_not_started");
}

// ------------------------------------------------------------------- login

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn login_with_totp_waits_for_the_code_and_then_rotates_the_session(pool: PgPool) {
    let app = app(pool.clone());
    let (_, enrolled) = user_with_totp(&pool, &app, "alice").await;

    let reply = try_login(&app, "alice", PASSWORD, CLIENT).await;
    reply.assert(StatusCode::ACCEPTED);
    let pending = reply.token().unwrap();
    // The waiting session's cookie lives 5 minutes.
    assert_eq!(
        reply.set_cookie().unwrap(),
        format!("{COOKIE}={pending}; Path=/; Max-Age=300; HttpOnly; SameSite=Lax; Secure")
    );
    // A wrong password still gets the plain answer.
    try_login(&app, "alice", "not the password", CLIENT)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    let pending = password_step(&app, "alice").await;

    // The waiting session acts for nobody; its cookie stays.
    let reply = get_as("/api/v1/me", &pending).send(&app).await;
    reply.assert(StatusCode::UNAUTHORIZED);
    assert_eq!(reply.set_cookie(), None);

    let wrong = wrong_code(&enrolled);
    let reply = totp_step(&app, &pending, wrong).await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        reply.json["errors"],
        json!([{"field": "code", "code": "incorrect"}])
    );

    let reply = totp_step(&app, &pending, &enrolled.code(enrolled.step + 1)).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["username"], "alice");
    // The wrong code is reported to the user once.
    assert_eq!(reply.json["failed_code_attempts"], 1);
    let token = reply.token().unwrap();
    assert_ne!(token, pending, "a new session ID after the second factor");
    assert_eq!(
        reply.set_cookie().unwrap(),
        format!("{COOKIE}={token}; Path=/; Max-Age=15552000; HttpOnly; SameSite=Lax; Secure")
    );
    get_as("/api/v1/me", &token)
        .send(&app)
        .await
        .assert(StatusCode::OK);
    // The waiting session is gone.
    get_as("/api/v1/me", &pending)
        .send(&app)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    let left: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM sessions WHERE token_hash = sha256(convert_to($1, 'UTF8'))",
    )
    .bind(&pending)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left, 0);

    let actions = audit_actions(&pool).await;
    let tail: Vec<&str> = actions
        .iter()
        .rev()
        .take(3)
        .rev()
        .map(String::as_str)
        .collect();
    assert_eq!(
        tail,
        ["login_totp_required", "totp_failed", "login_succeeded"]
    );
    let detail: Value = sqlx::query_scalar(
        "SELECT detail FROM audit_log WHERE action = 'login_succeeded' ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        detail,
        json!({
            "method": "password",
            "second_factor": "totp",
            "recovery_codes_left": 10,
            "failed_code_attempts": 1,
        })
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn strangers_cannot_stand_between_the_password_and_the_code(pool: PgPool) {
    let app = app(pool.clone());
    let (_, enrolled) = user_with_totp(&pool, &app, "alice").await;
    let pending = password_step(&app, "alice").await;
    let strangers = (0..60)
        .map(|n| common::login_call(&format!("nobody{n}"), "x", &format!("192.0.2.{n}")))
        .collect();
    let refused = common::burst(&app, strangers).await;
    assert!(common::count(&refused, StatusCode::TOO_MANY_REQUESTS) > 0);
    // From a network nobody knows.
    post(
        "/api/v1/auth/totp",
        &pending,
        &json!({ "code": enrolled.code(now_step() + 1) }),
    )
    .ip("203.0.113.9")
    .send(&app)
    .await
    .assert(StatusCode::OK);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_used_code_cannot_be_used_again(pool: PgPool) {
    let app = app(pool.clone());
    let (_, enrolled) = user_with_totp(&pool, &app, "alice").await;

    // The code that confirmed the set-up: used.
    let pending = password_step(&app, "alice").await;
    totp_step(&app, &pending, &enrolled.code(enrolled.step))
        .await
        .assert(StatusCode::UNPROCESSABLE_ENTITY);
    let next = enrolled.code(enrolled.step + 1);
    totp_step(&app, &pending, &next)
        .await
        .assert(StatusCode::OK);

    // The same code again, from another login: refused, and so is an older step.
    let pending = password_step(&app, "alice").await;
    totp_step(&app, &pending, &next)
        .await
        .assert(StatusCode::UNPROCESSABLE_ENTITY);
    if enrolled.code(enrolled.step) != next {
        totp_step(&app, &pending, &enrolled.code(enrolled.step))
            .await
            .assert(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let used: i64 = sqlx::query_scalar("SELECT last_used_step FROM totp_credentials")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(u64::try_from(used).unwrap(), enrolled.step + 1);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn one_code_sent_twice_at_once_signs_in_only_once(pool: PgPool) {
    let app = app(pool.clone());
    let (_, enrolled) = user_with_totp(&pool, &app, "alice").await;
    let first = password_step(&app, "alice").await;
    let second = password_step(&app, "alice").await;
    let code = enrolled.code(enrolled.step + 1);
    let replies = burst(
        &app,
        vec![
            post("/api/v1/auth/totp", &first, &json!({ "code": code })),
            post("/api/v1/auth/totp", &second, &json!({ "code": code })),
        ],
    )
    .await;
    assert_eq!(count(&replies, StatusCode::OK), 1);
    assert_eq!(count(&replies, StatusCode::UNPROCESSABLE_ENTITY), 1);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_recovery_code_works_once_in_place_of_a_code(pool: PgPool) {
    let app = app(pool.clone());
    let (_, enrolled) = user_with_totp(&pool, &app, "alice").await;
    let recovery = &enrolled.recovery_codes[3];

    // Typed sloppily: upper case, without hyphens, with spaces.
    let typed = format!(" {} ", recovery.replace('-', "").to_uppercase());
    let pending = password_step(&app, "alice").await;
    let reply = totp_step(&app, &pending, &typed).await;
    reply.assert(StatusCode::OK);
    let token = reply.token().unwrap();
    assert_eq!(
        status(&app, &token).await,
        json!({"enabled": true, "recovery_codes_left": 9})
    );

    let pending = password_step(&app, "alice").await;
    totp_step(&app, &pending, recovery)
        .await
        .assert(StatusCode::UNPROCESSABLE_ENTITY);
    // Another user's code shape that is not one of hers: refused.
    totp_step(&app, &pending, "abcd-efgh-jk10")
        .await
        .assert(StatusCode::UNPROCESSABLE_ENTITY);
    totp_step(&app, &pending, &enrolled.recovery_codes[4])
        .await
        .assert(StatusCode::OK);
    let detail: Value = sqlx::query_scalar(
        "SELECT detail FROM audit_log WHERE action = 'login_succeeded' ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(detail["second_factor"], "recovery_code");
    assert_eq!(detail["recovery_codes_left"], 8);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_waiting_session_ends_after_five_minutes(pool: PgPool) {
    let app = app(pool.clone());
    let (_, enrolled) = user_with_totp(&pool, &app, "alice").await;
    let pending = password_step(&app, "alice").await;
    sqlx::query("UPDATE sessions SET created_at = now() - interval '5 minutes 1 second'")
        .execute(&pool)
        .await
        .unwrap();
    let reply = totp_step(&app, &pending, &enrolled.code(enrolled.step + 1)).await;
    reply.assert(StatusCode::UNAUTHORIZED);
    // The cookie no longer leads anywhere: removed.
    assert_eq!(reply.token().as_deref(), Some(""));
    // The code was not used up by the refused attempt.
    let pending = password_step(&app, "alice").await;
    totp_step(&app, &pending, &enrolled.code(enrolled.step + 1))
        .await
        .assert(StatusCode::OK);
    // A new login cleaned up the expired waiting session.
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_code_step_needs_a_waiting_session(pool: PgPool) {
    let app = app(pool.clone());
    let (_, enrolled) = user_with_totp(&pool, &app, "alice").await;
    let code = enrolled.code(enrolled.step + 1);
    // No cookie at all.
    call(Method::POST, "/api/v1/auth/totp")
        .json(&json!({ "code": code }))
        .send(&app)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    // A signed-in session is not a waiting one.
    create_user(&pool, "bob", PASSWORD, NewUser::default()).await;
    let bob = login(&app, "bob", PASSWORD).await;
    totp_step(&app, &bob, &code)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    // A waiting session can do nothing but the code step.
    let pending = password_step(&app, "alice").await;
    for (method, path) in [
        (Method::GET, "/api/v1/me"),
        (Method::GET, "/api/v1/me/totp"),
        (Method::POST, "/api/v1/me/totp/setup"),
        (Method::POST, "/api/v1/me/totp/recovery-codes"),
        (Method::GET, "/api/v1/me/sessions"),
    ] {
        let mut request = call(method.clone(), path).token(&pending);
        if method == Method::POST {
            request = request.json(&json!({}));
        }
        request.send(&app).await.assert(StatusCode::UNAUTHORIZED);
    }
    totp_step(&app, &pending, &code)
        .await
        .assert(StatusCode::OK);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_new_login_ends_the_waiting_session_of_this_browser(pool: PgPool) {
    let app = app(pool.clone());
    let (_, enrolled) = user_with_totp(&pool, &app, "alice").await;
    let pending = password_step(&app, "alice").await;
    let reply = call(Method::POST, "/api/v1/auth/login")
        .token(&pending)
        .json(&common::credentials("alice", PASSWORD))
        .send(&app)
        .await;
    reply.assert(StatusCode::ACCEPTED);
    totp_step(&app, &pending, &enrolled.code(enrolled.step + 1))
        .await
        .assert(StatusCode::UNAUTHORIZED);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn wrong_codes_pause_the_code_step_like_wrong_passwords(pool: PgPool) {
    let app = app(pool.clone());
    let (_, enrolled) = user_with_totp(&pool, &app, "alice").await;
    let wrong = wrong_code(&enrolled);
    // Two wrong codes per password step (a third would end it); the password
    // steps from elsewhere, the codes all from CLIENT.
    for ip in ["192.0.2.71", "192.0.2.72"] {
        let pending = password_step_from(&app, "alice", ip).await;
        for _ in 0..2 {
            totp_step(&app, &pending, wrong)
                .await
                .assert(StatusCode::UNPROCESSABLE_ENTITY);
        }
    }
    let pending = password_step_from(&app, "alice", "192.0.2.73").await;
    totp_step(&app, &pending, wrong)
        .await
        .assert(StatusCode::UNPROCESSABLE_ENTITY);
    // Paused: even the right code is refused now.
    let reply = totp_step(&app, &pending, &enrolled.code(enrolled.step + 1)).await;
    reply.assert(StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(reply.code(), "too_many_requests");
    // The password itself is not paused (its own key): the password step works.
    password_step(&app, "alice").await;
    let actions = audit_actions(&pool).await;
    assert_eq!(actions.iter().filter(|a| *a == "totp_failed").count(), 5);
    assert!(actions.contains(&"login_paused".to_owned()));
    assert!(actions.contains(&"auth_refused_paused".to_owned()));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_code_step_is_rate_limited_per_network(pool: PgPool) {
    let app = app(pool);
    let calls = (0..11)
        .map(|_| {
            call(Method::POST, "/api/v1/auth/totp")
                .ip("203.0.113.40")
                .json(&json!({ "code": "123456" }))
        })
        .collect();
    let replies = burst(&app, calls).await;
    assert_eq!(count(&replies, StatusCode::UNAUTHORIZED), 10);
    assert_eq!(count(&replies, StatusCode::TOO_MANY_REQUESTS), 1);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn with_another_secret_key_only_a_reset_helps(pool: PgPool) {
    let app = app(pool.clone());
    let (_, enrolled) = user_with_totp(&pool, &app, "alice").await;
    // Base64 of `gefuel-OTHER-test-key-not-real!!`.
    let other = app_with(
        config_with(&[("SECRET_KEY", "Z2VmdWVsLU9USEVSLXRlc3Qta2V5LW5vdC1yZWFsISE=")]), // repo-check: allow (test key)
        pool.clone(),
    );
    let pending = password_step(&other, "alice").await;
    totp_step(&other, &pending, &enrolled.code(enrolled.step + 1))
        .await
        .assert(StatusCode::UNPROCESSABLE_ENTITY);
    // Recovery codes are hashed under a key derived from SECRET_KEY too.
    totp_step(&other, &pending, &enrolled.recovery_codes[0])
        .await
        .assert(StatusCode::UNPROCESSABLE_ENTITY);
    admin_cli::reset_totp(&pool, "alice").await.unwrap();
    try_login(&other, "alice", PASSWORD, CLIENT)
        .await
        .assert(StatusCode::OK);
}

// ------------------------------------------------------------- switching off

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn switching_off_needs_the_password_and_a_code(pool: PgPool) {
    let id = create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "alice", PASSWORD).await;
    let reply = post(
        "/api/v1/me/totp/disable",
        &token,
        &json!({ "password": PASSWORD, "code": "123456" }),
    )
    .send(&app)
    .await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "totp_not_enabled");

    let enrolled = enrol(&app, &token).await;
    let code = enrolled.code(enrolled.step + 1);
    let disable = |password: &str, code: &str| {
        post(
            "/api/v1/me/totp/disable",
            &token,
            &json!({ "password": password, "code": code }),
        )
    };

    let reply = disable("not the password", &code).send(&app).await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        reply.json["errors"],
        json!([{"field": "password", "code": "incorrect"}])
    );
    let reply = disable(PASSWORD, &enrolled.code(enrolled.step))
        .send(&app)
        .await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        reply.json["errors"],
        json!([{"field": "code", "code": "incorrect"}])
    );
    // The right password with a wrong code: the password counts as right (and
    // clears the earlier wrong one, "in a row"), the code as wrong.
    let failures = |prefix: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM login_failures
                 WHERE username_hash = sha256(convert_to($1 || $2::text, 'UTF8'))",
            )
            .bind(prefix)
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    assert_eq!(failures("user:").await, 0);
    assert_eq!(failures("totp:").await, 1);

    disable(PASSWORD, &code)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    assert_eq!(
        status(&app, &token).await,
        json!({"enabled": false, "recovery_codes_left": 0})
    );
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM totp_recovery_codes")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
    // The password alone signs in again.
    try_login(&app, "alice", PASSWORD, "192.0.2.60")
        .await
        .assert(StatusCode::OK);
    assert!(
        audit_actions(&pool)
            .await
            .contains(&"totp_disabled".to_owned())
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_recovery_code_can_switch_totp_off(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "alice", PASSWORD).await;
    let enrolled = enrol(&app, &token).await;
    post(
        "/api/v1/me/totp/disable",
        &token,
        &json!({ "password": PASSWORD, "code": enrolled.recovery_codes[9] }),
    )
    .send(&app)
    .await
    .assert(StatusCode::NO_CONTENT);
}

// ------------------------------------------------------------------ resets

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_admin_can_reset_another_users_totp(pool: PgPool) {
    let app = app(pool.clone());
    let admin_id = create_user(
        &pool,
        "root",
        PASSWORD,
        NewUser {
            admin: true,
            ..NewUser::default()
        },
    )
    .await;
    let (bob, bob_totp) = user_with_totp(&pool, &app, "bob").await;
    let carol = create_user(&pool, "carol", PASSWORD, NewUser::default()).await;
    let admin = login(&app, "root", PASSWORD).await;
    let reset = |id: Uuid, token: &str| {
        call(Method::DELETE, &format!("/api/v1/admin/users/{id}/totp")).token(token)
    };

    // Not for non-admins.
    let carol_token = login(&app, "carol", PASSWORD).await;
    reset(bob, &carol_token)
        .send(&app)
        .await
        .assert(StatusCode::FORBIDDEN);
    // Not for one's own account, not for nobody.
    let reply = reset(admin_id, &admin).send(&app).await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "own_account");
    reset(Uuid::now_v7(), &admin)
        .send(&app)
        .await
        .assert(StatusCode::NOT_FOUND);
    let bob_pending = password_step(&app, "bob").await;
    let reply = totp_step(&app, &bob_pending, &bob_totp.code(bob_totp.step + 1)).await;
    reply.assert(StatusCode::OK);
    let bob_session = reply.token().unwrap();
    password_step(&app, "bob").await;
    assert_eq!(sessions_of(&pool, bob).await, 2);

    // Only with the password typed within the last 10 minutes.
    sqlx::query(
        "UPDATE sessions SET authenticated_at = now() - interval '11 minutes' WHERE user_id = $1",
    )
    .bind(admin_id)
    .execute(&pool)
    .await
    .unwrap();
    let reply = reset(bob, &admin).send(&app).await;
    reply.assert(StatusCode::FORBIDDEN);
    assert_eq!(reply.code(), "reauthentication_required");
    post(
        "/api/v1/me/reauthenticate",
        &admin,
        &json!({ "password": PASSWORD }),
    )
    .send(&app)
    .await
    .assert(StatusCode::NO_CONTENT);

    reset(bob, &admin)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    // All of Bob's sessions ended (whoever has his phone may have one).
    assert_eq!(sessions_of(&pool, bob).await, 0);
    get_as("/api/v1/me", &bob_session)
        .send(&app)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    try_login(&app, "bob", PASSWORD, CLIENT)
        .await
        .assert(StatusCode::OK);
    // Nothing to remove: still fine, not audited again.
    reset(carol, &admin)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    let entries: Vec<(Option<Uuid>, Option<Uuid>, Value)> = sqlx::query_as(
        "SELECT actor_user_id, target_id, detail FROM audit_log WHERE action = 'totp_reset'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        entries,
        [(
            Some(admin_id),
            Some(bob),
            json!({ "via": "admin", "sessions_ended": 2, "invitations_revoked": 0 })
        )]
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_operator_can_reset_totp_from_the_command_line(pool: PgPool) {
    let app = app(pool.clone());
    let (bob, enrolled) = user_with_totp(&pool, &app, "bob").await;
    let pending = password_step(&app, "bob").await;
    let session = totp_step(&app, &pending, &enrolled.code(enrolled.step + 1))
        .await
        .token()
        .unwrap();
    password_step(&app, "bob").await;
    assert_eq!(
        admin_cli::reset_totp(&pool, "Bob").await.unwrap(),
        ("bob".to_owned(), true)
    );
    assert_eq!(sessions_of(&pool, bob).await, 0);
    get_as("/api/v1/me", &session)
        .send(&app)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    try_login(&app, "bob", PASSWORD, CLIENT)
        .await
        .assert(StatusCode::OK);
    let (target, detail): (Option<Uuid>, Value) =
        sqlx::query_as("SELECT target_id, detail FROM audit_log WHERE action = 'totp_reset'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        (target, detail),
        (
            Some(bob),
            json!({ "via": "cli", "sessions_ended": 2, "invitations_revoked": 0 })
        )
    );
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM totp_recovery_codes")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_audit_log_holds_no_recovery_codes(pool: PgPool) {
    let app = app(pool.clone());
    let (_, enrolled) = user_with_totp(&pool, &app, "alice").await;
    let pending = password_step(&app, "alice").await;
    let code = enrolled.code(enrolled.step + 1);
    totp_step(&app, &pending, &code)
        .await
        .assert(StatusCode::OK);
    let dump: String = sqlx::query_scalar("SELECT string_agg(a::text, ' ') FROM audit_log a")
        .fetch_one(&pool)
        .await
        .unwrap();
    for recovery in &enrolled.recovery_codes {
        assert!(!dump.contains(recovery.as_str()));
    }
}

// ------------------------------------------------- brute force on the codes

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_third_wrong_code_ends_the_password_step(pool: PgPool) {
    let app = app(pool.clone());
    let (alice, enrolled) = user_with_totp(&pool, &app, "alice").await;
    let wrong = wrong_code(&enrolled);
    let pending = password_step(&app, "alice").await;
    for _ in 0..2 {
        let reply = totp_step(&app, &pending, wrong).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.set_cookie(), None);
    }
    let reply = totp_step(&app, &pending, wrong).await;
    reply.assert(StatusCode::UNAUTHORIZED);
    assert_eq!(reply.code(), "totp_attempts_used_up");
    // The cookie is removed and the session is gone: the password is needed again.
    assert_eq!(reply.token().as_deref(), Some(""));
    assert_eq!(sessions_of(&pool, alice).await, 0);
    let reply = totp_step(&app, &pending, &enrolled.code(enrolled.step + 1)).await;
    reply.assert(StatusCode::UNAUTHORIZED);
    assert_eq!(reply.code(), "unauthorized");
    assert_eq!(failed_codes(&pool, alice).await, 3);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn known_networks_are_not_exempt_from_the_code_pause(pool: PgPool) {
    let app = app(pool.clone());
    // Alice logged in from CLIENT: a known network.
    let (alice, enrolled) = user_with_totp(&pool, &app, "alice").await;
    // 20 wrong codes within the hour, from 20 other networks.
    sqlx::query(
        "INSERT INTO login_failures (username_hash, client_network)
         SELECT sha256(convert_to('totp:' || $1::text, 'UTF8')), ('198.51.100.' || g)::inet
         FROM generate_series(1, 20) g",
    )
    .bind(alice)
    .execute(&pool)
    .await
    .unwrap();
    // The password still works from the known network (its own key)...
    let pending = password_step(&app, "alice").await;
    // ...but the code step is paused there too, even for the right code.
    let reply = totp_step(&app, &pending, &enrolled.code(enrolled.step + 1)).await;
    reply.assert(StatusCode::TOO_MANY_REQUESTS);
    let detail: Value = sqlx::query_scalar(
        "SELECT detail FROM audit_log WHERE action = 'auth_refused_paused' ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(detail, json!({ "kind": "totp", "scope": "account" }));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn after_100_wrong_codes_only_a_recovery_code_or_a_reset_helps(pool: PgPool) {
    let app = app(pool.clone());
    let (alice, enrolled) = user_with_totp(&pool, &app, "alice").await;
    let wrong = wrong_code(&enrolled);
    // 99 wrong codes over time (the pauses and the day-long failure records
    // are not what counts here).
    sqlx::query("UPDATE totp_credentials SET failed_codes = 99 WHERE user_id = $1")
        .bind(alice)
        .execute(&pool)
        .await
        .unwrap();
    let pending = password_step(&app, "alice").await;
    totp_step(&app, &pending, wrong)
        .await
        .assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(failed_codes(&pool, alice).await, 100);
    assert!(
        audit_actions(&pool)
            .await
            .contains(&"totp_locked".to_owned())
    );
    // The 100th: even the right TOTP code is refused, not checked, not counted.
    let reply = totp_step(&app, &pending, &enrolled.code(enrolled.step + 1)).await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        reply.json["errors"],
        json!([{"field": "code", "code": "locked"}])
    );
    assert_eq!(failed_codes(&pool, alice).await, 100);
    // The count does not expire with the failure records.
    sqlx::query("DELETE FROM login_failures")
        .execute(&pool)
        .await
        .unwrap();
    let pending = password_step(&app, "alice").await;
    totp_step(&app, &pending, &enrolled.code(enrolled.step + 1))
        .await
        .assert(StatusCode::UNPROCESSABLE_ENTITY);
    // A recovery code signs in, reports the count and unlocks TOTP codes.
    let reply = totp_step(&app, &pending, &enrolled.recovery_codes[0]).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["failed_code_attempts"], 100);
    assert_eq!(failed_codes(&pool, alice).await, 0);
    let pending = password_step(&app, "alice").await;
    let reply = totp_step(&app, &pending, &enrolled.code(enrolled.step + 1)).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["failed_code_attempts"], 0);

    // Locked again; the operator's reset unlocks it too (TOTP is then off).
    sqlx::query("UPDATE totp_credentials SET failed_codes = 100 WHERE user_id = $1")
        .bind(alice)
        .execute(&pool)
        .await
        .unwrap();
    admin_cli::reset_totp(&pool, "alice").await.unwrap();
    // (Another network: this one has used up its 10 requests a minute.)
    try_login(&app, "alice", PASSWORD, "192.0.2.70")
        .await
        .assert(StatusCode::OK);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_waiting_session_can_be_ended_with_logout(pool: PgPool) {
    let app = app(pool.clone());
    let (alice, enrolled) = user_with_totp(&pool, &app, "alice").await;
    let pending = password_step(&app, "alice").await;
    let reply = call(Method::POST, "/api/v1/auth/logout")
        .token(&pending)
        .send(&app)
        .await;
    reply.assert(StatusCode::NO_CONTENT);
    assert_eq!(reply.token().as_deref(), Some(""));
    assert_eq!(sessions_of(&pool, alice).await, 0);
    totp_step(&app, &pending, &enrolled.code(enrolled.step + 1))
        .await
        .assert(StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn totp_removed_while_waiting_means_sign_in_again(pool: PgPool) {
    let app = app(pool.clone());
    let (alice, enrolled) = user_with_totp(&pool, &app, "alice").await;
    let pending = password_step(&app, "alice").await;
    sqlx::query("DELETE FROM totp_credentials WHERE user_id = $1")
        .bind(alice)
        .execute(&pool)
        .await
        .unwrap();
    let reply = totp_step(&app, &pending, &enrolled.code(enrolled.step + 1)).await;
    reply.assert(StatusCode::UNAUTHORIZED);
    assert_eq!(reply.code(), "totp_reset");
    assert_eq!(reply.token().as_deref(), Some(""));
    assert_eq!(sessions_of(&pool, alice).await, 0);
    // Not counted as a wrong code.
    assert!(
        !audit_actions(&pool)
            .await
            .contains(&"totp_failed".to_owned())
    );
    let failures: i64 = sqlx::query_scalar("SELECT count(*) FROM login_failures")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(failures, 0);
}

// ------------------------------------------- other sessions after a change

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn switching_totp_on_or_off_ends_the_other_sessions(pool: PgPool) {
    let alice = create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let phone = login(&app, "alice", PASSWORD).await;
    let laptop = login(&app, "alice", PASSWORD).await;
    let enrolled = enrol(&app, &phone).await;
    get_as("/api/v1/me", &phone)
        .send(&app)
        .await
        .assert(StatusCode::OK);
    get_as("/api/v1/me", &laptop)
        .send(&app)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    assert_eq!(sessions_of(&pool, alice).await, 1);
    let detail: Value = sqlx::query_scalar(
        "SELECT detail FROM audit_log WHERE action = 'totp_enabled' ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(detail, json!({ "sessions_ended": 1 }));

    // Another device signs in with the code, and a third waits for its code.
    let pending = password_step(&app, "alice").await;
    let laptop = totp_step(&app, &pending, &enrolled.code(enrolled.step + 1))
        .await
        .token()
        .unwrap();
    password_step(&app, "alice").await;
    assert_eq!(sessions_of(&pool, alice).await, 3);
    post(
        "/api/v1/me/totp/disable",
        &phone,
        &json!({ "password": PASSWORD, "code": enrolled.recovery_codes[0] }),
    )
    .send(&app)
    .await
    .assert(StatusCode::NO_CONTENT);
    get_as("/api/v1/me", &laptop)
        .send(&app)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    get_as("/api/v1/me", &phone)
        .send(&app)
        .await
        .assert(StatusCode::OK);
    assert_eq!(sessions_of(&pool, alice).await, 1);
}

// -------------------------------------------------- new recovery codes

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn new_recovery_codes_need_step_up_and_a_code(pool: PgPool) {
    let alice = create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "alice", PASSWORD).await;
    let renew = |code: &str| {
        post(
            "/api/v1/me/totp/recovery-codes",
            &token,
            &json!({ "code": code }),
        )
    };

    // Without TOTP: nothing to renew.
    let reply = renew("123456").send(&app).await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "totp_not_enabled");

    let enrolled = enrol(&app, &token).await;
    let wrong = wrong_code(&enrolled);
    let reply = renew(wrong).send(&app).await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        reply.json["errors"],
        json!([{"field": "code", "code": "incorrect"}])
    );
    assert_eq!(failed_codes(&pool, alice).await, 1);

    // Step-up first.
    sqlx::query("UPDATE sessions SET authenticated_at = now() - interval '11 minutes'")
        .execute(&pool)
        .await
        .unwrap();
    let reply = renew(&enrolled.code(enrolled.step + 1)).send(&app).await;
    reply.assert(StatusCode::FORBIDDEN);
    assert_eq!(reply.code(), "reauthentication_required");
    post(
        "/api/v1/me/reauthenticate",
        &token,
        &json!({ "password": PASSWORD }),
    )
    .send(&app)
    .await
    .assert(StatusCode::NO_CONTENT);

    let reply = renew(&enrolled.code(enrolled.step + 1)).send(&app).await;
    reply.assert(StatusCode::OK);
    let fresh: Vec<String> = reply.json["recovery_codes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|code| code.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(fresh.len(), 10);
    assert!(
        fresh
            .iter()
            .all(|code| !enrolled.recovery_codes.contains(code))
    );
    assert_eq!(
        status(&app, &token).await,
        json!({"enabled": true, "recovery_codes_left": 10})
    );
    assert_eq!(failed_codes(&pool, alice).await, 0);
    assert!(
        audit_actions(&pool)
            .await
            .contains(&"totp_recovery_codes_renewed".to_owned())
    );

    // The old codes are void, the new ones work.
    let pending = password_step(&app, "alice").await;
    totp_step(&app, &pending, &enrolled.recovery_codes[1])
        .await
        .assert(StatusCode::UNPROCESSABLE_ENTITY);
    totp_step(&app, &pending, &fresh[0])
        .await
        .assert(StatusCode::OK);
}
