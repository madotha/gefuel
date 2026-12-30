//! Password login, sessions, CSRF checks, rate limits and login pauses
//! (architecture, section 6), against a real PostgreSQL.

use crate::common;

use std::time::{Duration, Instant};

use axum::{
    Router,
    body::Body,
    extract::ConnectInfo,
    http::{Method, Request, StatusCode, header},
};
use gefuel::{
    auth::throttle::{self, LimiterClock},
    web::router,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::net::SocketAddr;
use time::OffsetDateTime;
use tower::ServiceExt;

use common::{
    CLIENT, COOKIE, NewUser, Reply, app, app_and_clock, app_with, audit_actions, burst, call,
    config, config_with, count, create_user, credentials, get, get_as, login, login_call, state,
    try_login, with_real_passwords,
};

const PASSWORD: &str = "correct horse battery";

async fn me(app: &axum::Router, token: &str) -> Reply {
    get_as("/api/v1/me", token).send(app).await
}

// ---------------------------------------------------------------- passwords

/// The app with the password hashes of an install.
fn real_app(pool: &PgPool) -> Router {
    router(with_real_passwords(state(
        config(),
        pool.clone(),
        &LimiterClock::manual(),
    )))
}

/// Over plain http:// at a private address (`PUBLIC_URL`) browsers send no `Sec-Fetch-Site`, only `Origin`, and drop a cookie with `Secure`.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_private_address_over_http_signs_in_at_exactly_that_address(pool: PgPool) {
    const HOME: &str = "http://192.168.1.20:8080";
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app_with(config_with(&[("PUBLIC_URL", HOME)]), pool);
    let from = async |origin: &str| {
        let request = Request::post("/api/v1/auth/login")
            .header("origin", origin)
            .header("content-type", "application/json")
            .extension(ConnectInfo(SocketAddr::from(([192, 168, 1, 7], 50_000))))
            .body(Body::from(credentials("alice", PASSWORD).to_string()))
            .unwrap();
        app.clone().oneshot(request).await.unwrap()
    };
    let reply = from(HOME).await;
    assert_eq!(reply.status(), StatusCode::OK);
    let cookie = reply.headers()[header::SET_COOKIE].to_str().unwrap();
    assert!(cookie.starts_with("gefuel_session="), "{cookie}");
    assert!(cookie.contains("HttpOnly; SameSite=Lax"), "{cookie}");
    assert!(!cookie.contains("Secure"), "{cookie}");
    assert!(
        !reply
            .headers()
            .contains_key(header::STRICT_TRANSPORT_SECURITY)
    );
    for other in [
        "http://192.168.1.21:8080",
        "http://192.168.1.20",
        "http://192.168.1.20:3000",
        "https://192.168.1.20:8080",
        "http://localhost:8080",
    ] {
        assert_eq!(from(other).await.status(), StatusCode::FORBIDDEN, "{other}");
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn login_sets_a_host_only_secure_session_cookie(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let reply = try_login(&app, "alice", PASSWORD, CLIENT).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["username"], "alice");
    assert_eq!(reply.json["must_change_password"], false);
    assert!(reply.json.get("password_hash").is_none());

    let set = reply.set_cookie().unwrap();
    let token = reply.token().unwrap();
    assert_eq!(token.len(), 43, "32 random bytes, base64url");
    assert_eq!(
        set,
        format!("{COOKIE}={token}; Path=/; Max-Age=15552000; HttpOnly; SameSite=Lax; Secure")
    );
    me(&app, &token).await.assert(StatusCode::OK);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_database_holds_only_the_hash_of_the_token(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "alice", PASSWORD).await;
    let stored: Vec<Vec<u8>> = sqlx::query_scalar("SELECT token_hash FROM sessions")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(stored, [Sha256::digest(token.as_bytes()).to_vec()]);
    let dump: String = sqlx::query_scalar("SELECT string_agg(s::text, ' ') FROM sessions s")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(!dump.contains(&token));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_plain_http_localhost_instance_uses_a_cookie_without_secure(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app_with(
        config_with(&[("PUBLIC_URL", "http://localhost:8080")]),
        pool,
    );
    let reply = call(Method::POST, "/api/v1/auth/login")
        .json(&common::credentials("alice", PASSWORD))
        .send(&app)
        .await;
    reply.assert(StatusCode::OK);
    let set = reply.headers[header::SET_COOKIE].to_str().unwrap();
    assert!(set.starts_with("gefuel_session="), "{set}");
    assert!(
        set.ends_with("; Path=/; Max-Age=15552000; HttpOnly; SameSite=Lax"),
        "{set}"
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn passwords_are_stored_as_argon2id_with_the_design_parameters(pool: PgPool) {
    let id = create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = real_app(&pool);
    let token = login(&app, "alice", PASSWORD).await;
    call(Method::POST, "/api/v1/me/password")
        .token(&token)
        .json(&json!({"current_password": PASSWORD, "new_password": "a new long passphrase"}))
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(
        hash.starts_with("$argon2id$v=19$m=65536,t=3,p=1$"),
        "{hash}"
    );
    // 16-byte salt (22 base64 characters), 32-byte output (43).
    let parts: Vec<&str> = hash.split('$').collect();
    assert_eq!((parts[4].len(), parts[5].len()), (22, 43));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn unknown_user_and_wrong_password_get_the_same_answer(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let disabled = create_user(&pool, "dora", PASSWORD, NewUser::default()).await;
    sqlx::query("UPDATE users SET disabled_at = now() WHERE id = $1")
        .bind(disabled)
        .execute(&pool)
        .await
        .unwrap();
    // Single sign-on only: no password at all.
    sqlx::query("INSERT INTO users (username, display_name) VALUES ('sso', 'SSO')")
        .execute(&pool)
        .await
        .unwrap();
    let app = app(pool.clone());

    let cases = [
        ("alice", "wrong password!"),
        ("nobody", "wrong password!"),
        ("dora", PASSWORD),
        ("sso", PASSWORD),
        ("", ""),
    ];
    let mut answers = Vec::new();
    for (index, (username, password)) in cases.iter().enumerate() {
        let ip = format!("192.0.2.{}", 100 + index);
        let reply = try_login(&app, username, password, &ip).await;
        let mut headers: Vec<_> = reply
            .headers
            .keys()
            .filter(|name| *name != "x-request-id")
            .map(ToString::to_string)
            .collect();
        headers.sort();
        answers.push((reply.status, reply.json.clone(), headers));
    }
    for answer in &answers[1..] {
        assert_eq!(answer, &answers[0]);
    }
    assert_eq!(answers[0].0, StatusCode::UNAUTHORIZED);
    assert_eq!(answers[0].1["code"], "invalid_credentials");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn unknown_disabled_and_sso_users_take_as_long_as_wrong_passwords(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let disabled = create_user(&pool, "dora", PASSWORD, NewUser::default()).await;
    sqlx::query("UPDATE users SET disabled_at = now() WHERE id = $1")
        .bind(disabled)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO users (username, display_name) VALUES ('sso', 'SSO')")
        .execute(&pool)
        .await
        .unwrap();
    // Hashes as in an install: this is about their time.
    let state = with_real_passwords(state(config(), pool.clone(), &LimiterClock::manual()));
    let real = state.auth.hasher.hash(PASSWORD).await.unwrap();
    sqlx::query("UPDATE users SET password_hash = $1 WHERE password_hash IS NOT NULL")
        .bind(real)
        .execute(&pool)
        .await
        .unwrap();
    let app = router(state.clone());
    // The dummy hash is made on first use (at startup in the real server).
    try_login(&app, "warm-up", "x", "198.51.100.1").await;

    // (username, password); the first is the reference: a wrong password.
    let cases = [
        ("alice", "wrong password!"),
        ("nobody", "wrong password!"),
        ("dora", PASSWORD),
        ("sso", PASSWORD),
    ];
    let mut took = [Duration::MAX; 4];
    for round in 0..5 {
        for (index, (username, password)) in cases.iter().enumerate() {
            let ip = format!("198.51.100.{}", 10 + round * 10 + index);
            let runs = state.auth.hasher.argon2_runs();
            let started = Instant::now();
            try_login(&app, username, password, &ip)
                .await
                .assert(StatusCode::UNAUTHORIZED);
            took[index] = took[index].min(started.elapsed());
            // The exact check: every case runs one full Argon2id verification
            // (an unknown or SSO-only user against the dummy hash), no more, no less.
            assert_eq!(
                state.auth.hasher.argon2_runs() - runs,
                1,
                "{username}: Argon2id verifications"
            );
        }
    }
    // And the clock agrees: without the dummy hash an unknown or SSO-only user
    // would answer in a few milliseconds instead of a hash's hundreds. The
    // fastest of five rounds per case (load only ever slows a request down) and
    // a wide margin, so a busy machine cannot make this fail.
    let wrong = took[0];
    for (index, other) in took.iter().enumerate().skip(1) {
        let case = cases[index].0;
        assert!(*other * 10 > wrong, "{case}: {other:?} vs wrong {wrong:?}");
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn usernames_are_case_insensitive_at_login(pool: PgPool) {
    create_user(&pool, "Alice", PASSWORD, NewUser::default()).await;
    let app = app(pool);
    login(&app, "aLICE", PASSWORD).await;
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_hash_with_old_parameters_is_redone_at_login(pool: PgPool) {
    use argon2::{Algorithm, Argon2, Params, PasswordHasher, Version};
    let old = Argon2::new(
        Algorithm::Argon2id,
        Version::V0x13,
        Params::new(19 * 1024, 2, 1, None).unwrap(),
    )
    .hash_password(PASSWORD.as_bytes())
    .unwrap()
    .to_string();
    let id: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO users (username, display_name, password_hash) VALUES ('old', 'Old', $1)
         RETURNING id",
    )
    .bind(&old)
    .fetch_one(&pool)
    .await
    .unwrap();
    let app = real_app(&pool);
    login(&app, "old", PASSWORD).await;
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(
        hash.starts_with("$argon2id$v=19$m=65536,t=3,p=1$"),
        "{hash}"
    );
    login(&app, "old", PASSWORD).await;
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn new_passwords_follow_the_rules(pool: PgPool) {
    create_user(&pool, "alice-in-wonderland", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "alice-in-wonderland", PASSWORD).await;
    let cases = [
        (PASSWORD, "elevenchars", "new_password", "too_short"),
        (PASSWORD, &"x".repeat(129), "new_password", "too_long"),
        (PASSWORD, "Password1234", "new_password", "too_common"),
        (
            PASSWORD,
            "Alice-In-Wonderland",
            "new_password",
            "same_as_username",
        ),
        (PASSWORD, PASSWORD, "new_password", "unchanged"),
        (
            "not my password",
            "a new long passphrase",
            "current_password",
            "incorrect",
        ),
    ];
    for (current, new, field, code) in cases {
        let reply = call(Method::POST, "/api/v1/me/password")
            .token(&token)
            .json(&json!({"current_password": current, "new_password": new}))
            .send(&app)
            .await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.json["errors"],
            json!([{"field": field, "code": code}]),
            "{new}"
        );
    }
    // Nothing changed: the old password and the session still work.
    me(&app, &token).await.assert(StatusCode::OK);
    login(&app, "alice-in-wonderland", PASSWORD).await;
}

// ----------------------------------------------------------------- sessions

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn without_a_session_the_api_answers_401(pool: PgPool) {
    let app = app(pool);
    let reply = get(&app, "/api/v1/me").await;
    reply.assert(StatusCode::UNAUTHORIZED);
    assert_eq!(reply.code(), "unauthorized");
    assert_eq!(
        reply.headers[header::CONTENT_TYPE],
        "application/problem+json"
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_unknown_or_malformed_cookie_is_no_session_and_is_removed(pool: PgPool) {
    let app = app(pool);
    for token in [
        "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
        "short",
        "'; DROP TABLE",
    ] {
        let reply = me(&app, token).await;
        reply.assert(StatusCode::UNAUTHORIZED);
        assert_eq!(
            reply.set_cookie().unwrap(),
            format!("{COOKIE}=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax; Secure")
        );
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn two_session_cookies_count_as_none(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool);
    let token = login(&app, "alice", PASSWORD).await;
    // A second cookie with our name (cookie tossing): neither is used.
    get_as("/api/v1/me", &token)
        .header(
            "cookie",
            &format!("{COOKIE}=BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB"),
        )
        .send(&app)
        .await
        .assert(StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn sessions_end_after_thirty_idle_days(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "alice", PASSWORD).await;
    let (idle, absolute): (i64, i64) = sqlx::query_as(
        "SELECT extract(epoch FROM idle_expires_at - created_at)::bigint,
                extract(epoch FROM absolute_expires_at - created_at)::bigint FROM sessions",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((idle, absolute), (30 * 86_400, 180 * 86_400));

    sqlx::query("UPDATE sessions SET idle_expires_at = now() - interval '1 second'")
        .execute(&pool)
        .await
        .unwrap();
    me(&app, &token).await.assert(StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn use_extends_the_idle_time_but_never_past_180_days(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "alice", PASSWORD).await;

    sqlx::query(
        "UPDATE sessions SET last_seen_at = now() - interval '2 days',
                             idle_expires_at = now() + interval '1 hour'",
    )
    .execute(&pool)
    .await
    .unwrap();
    me(&app, &token).await.assert(StatusCode::OK);
    let seconds: i64 = sqlx::query_scalar(
        "SELECT extract(epoch FROM idle_expires_at - now())::bigint FROM sessions",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        (30 * 86_400 - 60..=30 * 86_400).contains(&seconds),
        "extended to 30 days from now: {seconds}"
    );

    sqlx::query(
        "UPDATE sessions SET last_seen_at = now() - interval '2 days',
                             absolute_expires_at = now() + interval '1 day'",
    )
    .execute(&pool)
    .await
    .unwrap();
    me(&app, &token).await.assert(StatusCode::OK);
    let capped: bool =
        sqlx::query_scalar("SELECT idle_expires_at = absolute_expires_at FROM sessions")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(capped);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn sessions_end_after_180_days_even_when_used(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "alice", PASSWORD).await;
    sqlx::query("UPDATE sessions SET absolute_expires_at = now() - interval '1 second'")
        .execute(&pool)
        .await
        .unwrap();
    me(&app, &token).await.assert(StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_disabled_user_loses_their_sessions(pool: PgPool) {
    let id = create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "alice", PASSWORD).await;
    sqlx::query("UPDATE users SET disabled_at = now() WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    me(&app, &token).await.assert(StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_session_waiting_for_its_second_factor_is_not_signed_in(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "alice", PASSWORD).await;
    sqlx::query(
        "UPDATE sessions SET state = 'totp_pending', last_seen_at = now() - interval '2 minutes'",
    )
    .execute(&pool)
    .await
    .unwrap();
    let seen = || async {
        sqlx::query_scalar::<_, time::OffsetDateTime>("SELECT last_seen_at FROM sessions")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let before = seen().await;

    // Refused, but the cookie stays (the second step still needs it) and the
    // session is not extended.
    let reply = me(&app, &token).await;
    reply.assert(StatusCode::UNAUTHORIZED);
    assert_eq!(reply.set_cookie(), None);
    assert_eq!(seen().await, before);

    // Five minutes after it started, it is gone; the cookie is removed.
    sqlx::query("UPDATE sessions SET created_at = now() - interval '5 minutes 1 second'")
        .execute(&pool)
        .await
        .unwrap();
    let reply = me(&app, &token).await;
    reply.assert(StatusCode::UNAUTHORIZED);
    assert_eq!(reply.token().as_deref(), Some(""));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn login_always_starts_a_new_session(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let first = login(&app, "alice", PASSWORD).await;
    // Logging in again from the same browser replaces its session.
    let second = call(Method::POST, "/api/v1/auth/login")
        .token(&first)
        .json(&common::credentials("alice", PASSWORD))
        .send(&app)
        .await
        .token()
        .unwrap();
    assert_ne!(first, second);
    me(&app, &first).await.assert(StatusCode::UNAUTHORIZED);
    me(&app, &second).await.assert(StatusCode::OK);
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_planted_session_id_is_never_adopted(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    // An attacker sets a cookie value of their choice before the victim logs in.
    let planted = "PLANTEDPLANTEDPLANTEDPLANTEDPLANTEDPLANTED0";
    let reply = call(Method::POST, "/api/v1/auth/login")
        .token(planted)
        .json(&common::credentials("alice", PASSWORD))
        .send(&app)
        .await;
    reply.assert(StatusCode::OK);
    assert_ne!(reply.token().unwrap(), planted);
    me(&app, planted).await.assert(StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_password_change_ends_all_sessions_and_rotates_the_current_one(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let phone = login(&app, "alice", PASSWORD).await;
    let laptop = login(&app, "alice", PASSWORD).await;
    let reply = call(Method::POST, "/api/v1/me/password")
        .token(&phone)
        .json(&json!({"current_password": PASSWORD, "new_password": "a new long passphrase"}))
        .send(&app)
        .await;
    reply.assert(StatusCode::NO_CONTENT);
    let renewed = reply.token().unwrap();
    assert_ne!(renewed, phone);
    me(&app, &phone).await.assert(StatusCode::UNAUTHORIZED);
    me(&app, &laptop).await.assert(StatusCode::UNAUTHORIZED);
    me(&app, &renewed).await.assert(StatusCode::OK);
    try_login(&app, "alice", PASSWORD, CLIENT)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    login(&app, "alice", "a new long passphrase").await;
    assert!(
        audit_actions(&pool)
            .await
            .contains(&"password_changed".to_owned())
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn users_list_and_sign_out_their_own_sessions(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    create_user(&pool, "bob", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let phone = call(Method::POST, "/api/v1/auth/login")
        .header("user-agent", "Phone <b>browser</b>")
        .json(&common::credentials("alice", PASSWORD))
        .send(&app)
        .await
        .token()
        .unwrap();
    let laptop = login(&app, "alice", PASSWORD).await;
    let bob = login(&app, "bob", PASSWORD).await;

    let list = get_as("/api/v1/me/sessions", &laptop).send(&app).await;
    list.assert(StatusCode::OK);
    let sessions = list.json.as_array().unwrap();
    assert_eq!(sessions.len(), 2, "only alice's own sessions");
    let current: Vec<bool> = sessions.iter().map(|s| s["current"] == true).collect();
    assert_eq!(current.iter().filter(|c| **c).count(), 1);
    let phone_entry = sessions
        .iter()
        .find(|s| s["user_agent"] == "Phone bbrowser/b")
        .expect("user agent kept, cleaned");
    assert_eq!(phone_entry["auth_method"], "password");
    assert!(phone_entry.get("token_hash").is_none());
    let phone_id = phone_entry["id"].as_str().unwrap().to_owned();

    // Bob cannot see or end alice's sessions: 404, like an unknown ID.
    call(Method::DELETE, &format!("/api/v1/me/sessions/{phone_id}"))
        .token(&bob)
        .send(&app)
        .await
        .assert(StatusCode::NOT_FOUND);
    me(&app, &phone).await.assert(StatusCode::OK);
    call(Method::DELETE, "/api/v1/me/sessions/not-a-uuid")
        .token(&laptop)
        .send(&app)
        .await
        .assert(StatusCode::NOT_FOUND);

    call(Method::DELETE, &format!("/api/v1/me/sessions/{phone_id}"))
        .token(&laptop)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    me(&app, &phone).await.assert(StatusCode::UNAUTHORIZED);
    me(&app, &laptop).await.assert(StatusCode::OK);
    me(&app, &bob).await.assert(StatusCode::OK);
    assert!(
        audit_actions(&pool)
            .await
            .contains(&"session_revoked".to_owned())
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn all_other_devices_are_signed_out_at_once(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    create_user(&pool, "bob", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let phone = login(&app, "alice", PASSWORD).await;
    let tablet = login(&app, "alice", PASSWORD).await;
    let laptop = login(&app, "alice", PASSWORD).await;
    let bob = login(&app, "bob", PASSWORD).await;
    // A step-up does not make a device look newly signed in.
    sqlx::query("UPDATE sessions SET created_at = created_at - interval '3 days'")
        .execute(&pool)
        .await
        .unwrap();
    call(Method::POST, "/api/v1/me/reauthenticate")
        .token(&laptop)
        .json(&json!({ "password": PASSWORD }))
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    let end_others = async |token: &str| {
        call(Method::DELETE, "/api/v1/me/sessions")
            .token(token)
            .send(&app)
            .await
            .assert(StatusCode::NO_CONTENT);
    };
    end_others(&laptop).await;
    for gone in [&phone, &tablet] {
        me(&app, gone).await.assert(StatusCode::UNAUTHORIZED);
    }
    me(&app, &bob).await.assert(StatusCode::OK);
    let left = get_as("/api/v1/me/sessions", &laptop).send(&app).await;
    left.assert(StatusCode::OK);
    assert_eq!(left.json.as_array().unwrap().len(), 1);
    assert_eq!(left.json[0]["current"], true);
    let began = left.json[0]["signed_in_at"].as_str().unwrap();
    let began =
        OffsetDateTime::parse(began, &time::format_description::well_known::Rfc3339).unwrap();
    assert!(OffsetDateTime::now_utc() - began > time::Duration::days(2));

    // Nobody left to sign out: nothing happens, and nothing more is in the audit log.
    end_others(&laptop).await;
    let detail: Vec<serde_json::Value> =
        sqlx::query_scalar("SELECT detail FROM audit_log WHERE action = 'other_sessions_revoked'")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(detail, [json!({ "sessions_ended": 2 })]);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn logout_ends_the_session_and_removes_the_cookie(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "alice", PASSWORD).await;
    let reply = call(Method::POST, "/api/v1/auth/logout")
        .token(&token)
        .send(&app)
        .await;
    reply.assert(StatusCode::NO_CONTENT);
    assert_eq!(reply.token().as_deref(), Some(""));
    assert!(reply.set_cookie().unwrap().contains("Max-Age=0"));
    me(&app, &token).await.assert(StatusCode::UNAUTHORIZED);
    call(Method::POST, "/api/v1/auth/logout")
        .token(&token)
        .send(&app)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    assert_eq!(audit_actions(&pool).await, ["login_succeeded", "logout"]);
}

// --------------------------------------------------------------------- CSRF

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn cross_site_requests_with_the_cookie_are_refused(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "alice", PASSWORD).await;
    let attempts = [
        vec![("sec-fetch-site", "cross-site")],
        vec![("sec-fetch-site", "same-site")],
        vec![("origin", "https://evil.example")],
        vec![("origin", "null")],
        // An old browser that sends neither header.
        vec![],
    ];
    for headers in attempts {
        let mut request = call(Method::POST, "/api/v1/auth/logout")
            .token(&token)
            .no_fetch_metadata();
        for (name, value) in &headers {
            request = request.header(name, value);
        }
        let reply = request.send(&app).await;
        reply.assert(StatusCode::FORBIDDEN);
        assert_eq!(reply.code(), "cross_site", "{headers:?}");
    }
    me(&app, &token).await.assert(StatusCode::OK);
    // The same origin, told by Origin alone, is fine.
    call(Method::POST, "/api/v1/auth/logout")
        .token(&token)
        .no_fetch_metadata()
        .header("origin", common::PUBLIC_URL)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_cross_site_login_is_refused(pool: PgPool) {
    // Login CSRF: signing the victim in to the attacker's account.
    create_user(&pool, "mallory", PASSWORD, NewUser::default()).await;
    let app = app(pool);
    let reply = call(Method::POST, "/api/v1/auth/login")
        .no_fetch_metadata()
        .header("sec-fetch-site", "cross-site")
        .json(&common::credentials("mallory", PASSWORD))
        .send(&app)
        .await;
    reply.assert(StatusCode::FORBIDDEN);
    assert!(reply.set_cookie().is_none());
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn bodies_must_be_json(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool);
    let form = "username=alice&password=correct+horse+battery"; // repo-check: allow (test fixture)
    for content_type in [
        Some("application/x-www-form-urlencoded"),
        Some("text/plain"),
        Some("multipart/form-data; boundary=x"),
        None,
    ] {
        let reply = call(Method::POST, "/api/v1/auth/login")
            .raw_body(content_type, form)
            .header("content-length", &form.len().to_string())
            .send(&app)
            .await;
        reply.assert(StatusCode::UNSUPPORTED_MEDIA_TYPE);
        assert_eq!(reply.code(), "unsupported_media_type");
    }
    // JSON smuggled in as text/plain (a "simple" cross-site request) is refused too.
    let json = common::credentials("alice", PASSWORD).to_string();
    call(Method::POST, "/api/v1/auth/login")
        .raw_body(Some("text/plain"), &json)
        .send(&app)
        .await
        .assert(StatusCode::UNSUPPORTED_MEDIA_TYPE);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn no_cors_headers_are_ever_sent(pool: PgPool) {
    let app = app(pool);
    let reply = call(Method::OPTIONS, "/api/v1/auth/login")
        .no_fetch_metadata()
        .header("origin", "https://evil.example")
        .header("access-control-request-method", "POST")
        .header("access-control-request-headers", "content-type")
        .send(&app)
        .await;
    assert!(reply.status.is_client_error());
    assert!(
        !reply
            .headers
            .keys()
            .any(|name| name.as_str().starts_with("access-control-"))
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn bad_bodies_get_codes_but_no_parser_messages(pool: PgPool) {
    let app = app(pool);
    let reply = call(Method::POST, "/api/v1/auth/login")
        .raw_body(Some("application/json"), "{\"username\": \"<script>")
        .send(&app)
        .await;
    reply.assert(StatusCode::BAD_REQUEST);
    assert_eq!(reply.code(), "malformed_body");
    assert!(!reply.json.to_string().contains("script"));

    let reply = call(Method::POST, "/api/v1/auth/login")
        .json(&json!({"username": "a", "password": "b", "is_admin": true}))
        .send(&app)
        .await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        reply.json["errors"],
        json!([{"field": "body", "code": "invalid"}])
    );
    assert!(!reply.json.to_string().contains("is_admin"));
}

// ------------------------------------------------------- limits and pauses

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn login_is_limited_to_ten_per_minute_per_ip(pool: PgPool) {
    let app = app(pool.clone());
    let calls = (0..13)
        .map(|n| login_call(&format!("user{n}"), "x", "203.0.113.5"))
        .collect();
    let replies = burst(&app, calls).await;
    assert_eq!(count(&replies, StatusCode::UNAUTHORIZED), 10);
    assert_eq!(count(&replies, StatusCode::TOO_MANY_REQUESTS), 3);
    // Audited, but at most once a minute per network.
    let actions = audit_actions(&pool).await;
    assert_eq!(
        actions.iter().filter(|a| *a == "auth_rate_limited").count(),
        1
    );
    let limited = replies
        .iter()
        .find(|r| r.status == StatusCode::TOO_MANY_REQUESTS)
        .unwrap();
    assert_eq!(limited.code(), "too_many_requests");
    // The limiters' clock stands still: the next request is due in 6 seconds.
    assert_eq!(retry_after(limited), 6);
    // Another client is not affected.
    try_login(&app, "user12", "x", "203.0.113.6")
        .await
        .assert(StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn ipv6_clients_are_limited_per_64(pool: PgPool) {
    let app = app(pool);
    // Eleven addresses of one /64 count as one client.
    let calls = (0..11)
        .map(|n| {
            login_call(
                &format!("nobody{n}"),
                "x",
                &format!("2001:db8:7:7::{:x}", n + 1),
            )
        })
        .collect();
    let replies = burst(&app, calls).await;
    assert_eq!(count(&replies, StatusCode::TOO_MANY_REQUESTS), 1);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_spoofed_forwarded_for_header_does_not_escape_the_limit(pool: PgPool) {
    // No trusted proxies: X-Forwarded-For is ignored, whatever it says.
    let app = app(pool);
    let calls = (0..11)
        .map(|n| {
            login_call(&format!("nobody{n}"), "x", "203.0.113.9")
                .header("x-forwarded-for", &format!("198.51.100.{n}"))
        })
        .collect();
    let replies = burst(&app, calls).await;
    assert_eq!(count(&replies, StatusCode::TOO_MANY_REQUESTS), 1);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn behind_a_trusted_proxy_the_forwarded_client_counts(pool: PgPool) {
    let app = app_with(config_with(&[("TRUSTED_PROXIES", "203.0.113.0/24")]), pool);
    // Ten clients behind the proxy, one request each, plus eleven from one client
    // (whose fake left-most entry is ignored: the proxy appended the real one).
    let mut calls: Vec<_> = (0..10)
        .map(|n| {
            login_call(&format!("a{n}"), "x", "203.0.113.1")
                .header("x-forwarded-for", &format!("198.51.100.{}", 10 + n))
        })
        .collect();
    calls.extend((0..11).map(|n| {
        login_call(&format!("b{n}"), "x", "203.0.113.1")
            .header("x-forwarded-for", &format!("192.0.2.{n}, 198.51.100.1"))
    }));
    let replies = burst(&app, calls).await;
    assert_eq!(count(&replies[..10], StatusCode::UNAUTHORIZED), 10);
    assert_eq!(count(&replies[10..], StatusCode::UNAUTHORIZED), 10);
    assert_eq!(count(&replies[10..], StatusCode::TOO_MANY_REQUESTS), 1);
}

/// Moves recorded failures into the past.
async fn age_failures(pool: &PgPool, by: &str) {
    sqlx::query("UPDATE login_failures SET at = at - $1::text::interval")
        .bind(by)
        .execute(pool)
        .await
        .unwrap();
}

fn retry_after(reply: &Reply) -> u64 {
    reply.headers[header::RETRY_AFTER]
        .to_str()
        .unwrap()
        .parse()
        .unwrap()
}

/// When the newest failure was recorded, by the database's clock (the one the
/// pauses are computed with).
async fn last_failure(pool: &PgPool) -> OffsetDateTime {
    sqlx::query_scalar("SELECT max(at) FROM login_failures")
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Checks the `Retry-After` of a pause of `minutes` that began with the failure
/// at `started` (read with [`last_failure`] before the refused request).
///
/// The server computed the header at some moment between `started` and now, so
/// it lies between the whole pause and what is left of it now. Both ends come
/// from the database's clock, so this holds however slow the machine is, and
/// still fails for a pause that is longer or clearly shorter.
async fn assert_pause_left(pool: &PgPool, reply: &Reply, started: OffsetDateTime, minutes: i64) {
    reply.assert(StatusCode::TOO_MANY_REQUESTS);
    let now: OffsetDateTime = sqlx::query_scalar("SELECT now()")
        .fetch_one(pool)
        .await
        .unwrap();
    let pause = time::Duration::minutes(minutes);
    let whole = u64::try_from(pause.whole_seconds()).unwrap();
    let least = throttle::retry_after(started + pause, now);
    let got = retry_after(reply);
    assert!(
        (least..=whole).contains(&got),
        "Retry-After {got}, expected {least}..={whole} for a pause of {minutes} min"
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn five_failures_pause_the_account_for_that_ip_only(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    for _ in 0..5 {
        try_login(&app, "alice", "wrong password!", "203.0.113.20")
            .await
            .assert(StatusCode::UNAUTHORIZED);
    }
    // Paused even with the right password.
    let started = last_failure(&pool).await;
    let reply = try_login(&app, "alice", PASSWORD, "203.0.113.20").await;
    assert_pause_left(&pool, &reply, started, 1).await;
    // The owner, elsewhere, can still log in.
    try_login(&app, "alice", PASSWORD, "203.0.113.21")
        .await
        .assert(StatusCode::OK);

    let actions = audit_actions(&pool).await;
    assert_eq!(actions.iter().filter(|a| *a == "login_failed").count(), 5);
    assert_eq!(actions.iter().filter(|a| *a == "login_paused").count(), 1);
    assert!(actions.contains(&"login_succeeded".to_owned()));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_pause_doubles_up_to_fifteen_minutes(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    // A fresh app (as after a restart) for every attempt: the per-IP request limit
    // (10 per minute, in memory) must not get in the way; the pauses live in the
    // database and survive.
    let attempt = |password: &'static str| {
        let app = app(pool.clone());
        async move { try_login(&app, "alice", password, "203.0.113.77").await }
    };
    for _ in 0..5 {
        attempt("wrong password!")
            .await
            .assert(StatusCode::UNAUTHORIZED);
    }
    for expected_minutes in [1, 2, 4, 8, 15, 15] {
        let started = last_failure(&pool).await;
        let reply = attempt("wrong password!").await;
        assert_pause_left(&pool, &reply, started, expected_minutes).await;
        // Wait the pause out (in the database), then fail once more.
        age_failures(&pool, &format!("{expected_minutes} minutes")).await;
        attempt("wrong password!")
            .await
            .assert(StatusCode::UNAUTHORIZED);
    }
    // A pause never stops a correct login for good, and a success resets the count.
    age_failures(&pool, "15 minutes").await;
    attempt(PASSWORD).await.assert(StatusCode::OK);
    attempt("wrong password!")
        .await
        .assert(StatusCode::UNAUTHORIZED);
    attempt(PASSWORD).await.assert(StatusCode::OK);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn twenty_failures_in_an_hour_pause_the_account_everywhere(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    // Four IPs, five failures each (each IP then has its own pause, too).
    for ip in 1..=4 {
        for _ in 0..5 {
            try_login(&app, "alice", "wrong password!", &format!("203.0.113.{ip}"))
                .await
                .assert(StatusCode::UNAUTHORIZED);
        }
    }
    let started = last_failure(&pool).await;
    let reply = try_login(&app, "alice", PASSWORD, "203.0.113.50").await;
    assert_pause_left(&pool, &reply, started, 15).await;
    let paused: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT detail FROM audit_log WHERE action = 'login_paused' ORDER BY at DESC LIMIT 1",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(paused[0]["scope"], "account");

    // The pause ends; a correct login works again.
    age_failures(&pool, "15 minutes").await;
    try_login(&app, "alice", PASSWORD, "203.0.113.50")
        .await
        .assert(StatusCode::OK);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn unknown_usernames_are_paused_like_real_ones(pool: PgPool) {
    // Otherwise the pause would tell an attacker which accounts exist.
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool);
    let mut answers = Vec::new();
    for (username, ip) in [("alice", "203.0.113.30"), ("nobody", "203.0.113.31")] {
        let mut statuses = Vec::new();
        for _ in 0..6 {
            statuses.push(
                try_login(&app, username, "wrong password!", ip)
                    .await
                    .status,
            );
        }
        answers.push(statuses);
    }
    assert_eq!(answers[0], answers[1]);
    assert_eq!(answers[0][5], StatusCode::TOO_MANY_REQUESTS);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_audit_log_never_holds_secrets_or_typed_names(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    try_login(&app, "alice", "my secret guess", CLIENT).await;
    try_login(&app, "typed-a-password-here", "x", CLIENT).await;
    let token = login(&app, "alice", PASSWORD).await;
    call(Method::POST, "/api/v1/me/password")
        .token(&token)
        .json(&json!({"current_password": PASSWORD, "new_password": "a new long passphrase"}))
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);

    let dump: String = sqlx::query_scalar("SELECT string_agg(a::text, ' ') FROM audit_log a")
        .fetch_one(&pool)
        .await
        .unwrap();
    for secret in [
        PASSWORD,
        "my secret guess",
        "a new long passphrase",
        "typed-a-password-here",
        &token,
    ] {
        assert!(!dump.contains(secret), "{secret} in {dump}");
    }
    let failures: String =
        sqlx::query_scalar("SELECT string_agg(f::text, ' ') FROM login_failures f")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!failures.contains("typed-a-password-here"));
    assert_eq!(
        audit_actions(&pool).await,
        [
            "login_failed",
            "login_failed",
            "login_succeeded",
            "password_changed"
        ]
    );
    let networks: String =
        sqlx::query_scalar("SELECT string_agg(n::text, ' ') FROM login_known_networks n")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(
        !networks.contains(CLIENT),
        "only a hash of the network: {networks}"
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn everything_else_is_limited_to_300_per_minute(pool: PgPool) {
    let (app, clock) = app_and_clock(pool);
    let health = || call(Method::GET, "/api/v1/health").ip("203.0.113.40");
    let replies = burst(&app, (0..301).map(|_| health()).collect()).await;
    assert_eq!(count(&replies, StatusCode::OK), 300);
    let limited = replies
        .iter()
        .find(|r| r.status == StatusCode::TOO_MANY_REQUESTS)
        .unwrap();
    assert_eq!(limited.code(), "too_many_requests");
    // One more every 200 ms, rounded up to whole seconds.
    assert_eq!(retry_after(limited), 1);
    // Another client is not affected.
    call(Method::GET, "/api/v1/health")
        .ip("203.0.113.41")
        .send(&app)
        .await
        .assert(StatusCode::OK);
    // The budget refills at 300 per minute: one request after 200 ms, not before.
    clock.advance(Duration::from_millis(199));
    health()
        .send(&app)
        .await
        .assert(StatusCode::TOO_MANY_REQUESTS);
    clock.advance(Duration::from_millis(1));
    health().send(&app).await.assert(StatusCode::OK);
    health()
        .send(&app)
        .await
        .assert(StatusCode::TOO_MANY_REQUESTS);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn random_cookies_do_not_buy_a_fresh_request_budget(pool: PgPool) {
    let app = app(pool);
    // A different made-up session token on every request: still one client.
    let calls = (0..320)
        .map(|n| get_as("/api/v1/health", &format!("{n:0>43}")).ip("203.0.113.42"))
        .collect();
    let replies = burst(&app, calls).await;
    assert_eq!(count(&replies, StatusCode::OK), 300);
    assert_eq!(count(&replies, StatusCode::TOO_MANY_REQUESTS), 20);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_attacker_cannot_lock_the_owner_out_of_a_known_network(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    // The owner has logged in from home before.
    try_login(&app, "alice", PASSWORD, "198.51.100.7")
        .await
        .assert(StatusCode::OK);
    // Twenty failures from four other networks: the account-wide pause.
    for ip in 1..=4 {
        for _ in 0..5 {
            try_login(&app, "alice", "wrong password!", &format!("203.0.113.{ip}"))
                .await
                .assert(StatusCode::UNAUTHORIZED);
        }
    }
    // A network without a successful login is paused ...
    try_login(&app, "alice", PASSWORD, "203.0.113.50")
        .await
        .assert(StatusCode::TOO_MANY_REQUESTS);
    // ... the owner at home is not.
    try_login(&app, "alice", PASSWORD, "198.51.100.7")
        .await
        .assert(StatusCode::OK);
    // The per-network pause still applies to a known network.
    for _ in 0..5 {
        try_login(&app, "alice", "wrong password!", "198.51.100.7")
            .await
            .assert(StatusCode::UNAUTHORIZED);
    }
    try_login(&app, "alice", PASSWORD, "198.51.100.7")
        .await
        .assert(StatusCode::TOO_MANY_REQUESTS);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_network_known_for_another_account_does_not_count(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    create_user(&pool, "mallory", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    // Mallory logs in from her network, then attacks Alice from it.
    try_login(&app, "mallory", PASSWORD, "203.0.113.1")
        .await
        .assert(StatusCode::OK);
    for ip in 1..=4 {
        for _ in 0..5 {
            try_login(&app, "alice", "wrong password!", &format!("203.0.113.{ip}"))
                .await
                .assert(StatusCode::UNAUTHORIZED);
        }
    }
    let started = last_failure(&pool).await;
    let reply = try_login(&app, "alice", PASSWORD, "203.0.113.50").await;
    assert_pause_left(&pool, &reply, started, 15).await;
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn concurrent_wrong_passwords_are_all_counted(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    // Ten at once from one network: the attempts are reserved one after the
    // other, so exactly five get a password check and the rest wait out the pause.
    let calls = (0..10)
        .map(|_| login_call("alice", "wrong password!", "203.0.113.60"))
        .collect();
    let replies = burst(&app, calls).await;
    assert_eq!(count(&replies, StatusCode::UNAUTHORIZED), 5);
    assert_eq!(count(&replies, StatusCode::TOO_MANY_REQUESTS), 5);
    let actions = audit_actions(&pool).await;
    assert_eq!(actions.iter().filter(|a| *a == "login_failed").count(), 5);
    // Five refusals during the pause, audited once (at most once a minute).
    assert_eq!(
        actions
            .iter()
            .filter(|a| *a == "auth_refused_paused")
            .count(),
        1
    );
    // Paused even with the right password.
    try_login(&app, "alice", PASSWORD, "203.0.113.60")
        .await
        .assert(StatusCode::TOO_MANY_REQUESTS);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn logins_are_limited_per_ipv6_48_and_overall(pool: PgPool) {
    let app = app(pool.clone());
    // 31 networks (/64) of one /48: 30 per minute.
    let calls = (0..31)
        .map(|n| {
            login_call(
                &format!("nobody{n}"),
                "x",
                &format!("2001:db8:5:{:x}::1", n + 1),
            )
        })
        .collect();
    let replies = burst(&app, calls).await;
    assert_eq!(count(&replies, StatusCode::TOO_MANY_REQUESTS), 1);

    // 60 per minute overall, from 61 networks.
    let app = common::app(pool);
    let calls = (0..61)
        .map(|n| {
            login_call(
                &format!("other{n}"),
                "x",
                &format!("198.51.{}.{}", n / 200, n % 200 + 1),
            )
        })
        .collect();
    let replies = burst(&app, calls).await;
    let limited: Vec<_> = replies
        .iter()
        .filter(|r| r.status == StatusCode::TOO_MANY_REQUESTS)
        .collect();
    assert_eq!(limited.len(), 1);
    assert_eq!(limited[0].code(), "too_many_requests");
}

/// Strangers from sixty networks: the budget of everybody is used up.
async fn use_up_the_budget_of_everybody(app: &Router) {
    let calls = (0..60)
        .map(|n| login_call(&format!("nobody{n}"), "x", &format!("192.0.2.{n}")))
        .collect();
    let replies = burst(app, calls).await;
    assert_eq!(count(&replies, StatusCode::UNAUTHORIZED), 60);
}

/// Somebody signed in from this network so many days ago.
async fn know(pool: &PgPool, user: uuid::Uuid, ip: &str, days: i32) {
    let network = gefuel::client_ip::ClientIp(ip.parse().unwrap()).network();
    sqlx::query(
        "INSERT INTO login_known_networks (user_id, network_hash, last_success_at)
         VALUES ($1, $2, now() - make_interval(days => $3))",
    )
    .bind(user)
    .bind(throttle::network_hash(network))
    .bind(days)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn strangers_cannot_keep_known_networks_from_signing_in(pool: PgPool) {
    const HOME: &str = "198.51.100.7";
    let alice = create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let gone = create_user(&pool, "gone", PASSWORD, NewUser::default()).await;
    let (app, clock) = app_and_clock(pool.clone());
    try_login(&app, "alice", PASSWORD, HOME)
        .await
        .assert(StatusCode::OK);
    // Known only from long ago, and only from an account that is disabled now.
    know(&pool, alice, "203.0.113.1", 91).await;
    know(&pool, gone, "203.0.113.2", 1).await;
    sqlx::query("UPDATE users SET disabled_at = now() WHERE id = $1")
        .bind(gone)
        .execute(&pool)
        .await
        .unwrap();
    clock.advance(Duration::from_secs(60));
    use_up_the_budget_of_everybody(&app).await;

    // Unknown networks wait, whoever signs in there.
    for ip in ["203.0.113.1", "203.0.113.2", "203.0.113.3"] {
        let refused = try_login(&app, "alice", PASSWORD, ip).await;
        refused.assert(StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(retry_after(&refused), 1, "{ip}");
    }
    // Home goes on, up to the ten a minute of every network.
    for _ in 0..10 {
        try_login(&app, "alice", PASSWORD, HOME)
            .await
            .assert(StatusCode::OK);
    }
    let refused = try_login(&app, "alice", PASSWORD, HOME).await;
    refused.assert(StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(retry_after(&refused), 6);

    // The reserve is bounded, too: twenty more from known networks. Then they are told the same as strangers.
    for n in 0..3 {
        know(&pool, alice, &format!("198.51.100.{}", 100 + n), 1).await;
    }
    for n in 0..20 {
        try_login(
            &app,
            "alice",
            PASSWORD,
            &format!("198.51.100.{}", 100 + n / 10),
        )
        .await
        .assert(StatusCode::OK);
    }
    let refused = try_login(&app, "alice", PASSWORD, "198.51.100.102").await;
    refused.assert(StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(retry_after(&refused), 1);

    // The budget of everybody fills again: one a second.
    clock.advance(Duration::from_secs(1));
    try_login(&app, "alice", PASSWORD, "203.0.113.4")
        .await
        .assert(StatusCode::OK);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn strangers_cannot_block_what_signed_in_people_confirm(pool: PgPool) {
    let alice = create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "alice", PASSWORD).await;
    burst(
        &app,
        (0..60)
            .map(|n| login_call(&format!("nobody{n}"), "x", &format!("192.0.2.{n}")))
            .collect(),
    )
    .await;
    // On the road: a network nobody knows. A stranger there waits, she does not.
    let road = "203.0.113.9";
    try_login(&app, "alice", PASSWORD, road)
        .await
        .assert(StatusCode::TOO_MANY_REQUESTS);
    let confirm = || {
        call(Method::POST, "/api/v1/me/reauthenticate")
            .token(&token)
            .json(&json!({ "password": PASSWORD }))
    };
    confirm()
        .ip(road)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    // Ten a minute for a person, whatever the network.
    for n in 0..9 {
        confirm()
            .ip(&format!("203.0.113.{}", 20 + n))
            .send(&app)
            .await
            .assert(StatusCode::NO_CONTENT);
    }
    let refused = confirm().ip("203.0.113.40").send(&app).await;
    refused.assert(StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(retry_after(&refused), 6);
    // Noted under her name and once a minute, also from another network.
    let refused = confirm().ip("203.0.113.41").send(&app).await;
    refused.assert(StatusCode::TOO_MANY_REQUESTS);
    let noted: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT detail FROM audit_log WHERE action = 'auth_rate_limited' AND actor_user_id = $1",
    )
    .bind(alice)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(noted, [json!({ "kind": "password_check" })]);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_public_url_is_compared_in_normal_form(pool: PgPool) {
    let app = app_with(
        config_with(&[("PUBLIC_URL", "HTTPS://Gefuel.Example.ORG:443/")]),
        pool,
    );
    // A browser without Fetch Metadata sends the normal form as Origin.
    login_call("nobody", "x", CLIENT)
        .no_fetch_metadata()
        .header("origin", "https://gefuel.example.org")
        .send(&app)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    login_call("nobody", "x", CLIENT)
        .no_fetch_metadata()
        .header("origin", "https://gefuel.example.org:8443")
        .send(&app)
        .await
        .assert(StatusCode::FORBIDDEN);
}

// ---------------------------------------------------- password change guesses

fn change(token: &str, current: &str) -> common::Call {
    call(Method::POST, "/api/v1/me/password")
        .token(token)
        .json(&json!({"current_password": current, "new_password": "a new long passphrase"}))
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn wrong_current_passwords_are_paused_like_logins(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "alice", PASSWORD).await;
    for _ in 0..5 {
        let reply = change(&token, "a wrong guess").send(&app).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.json["errors"],
            json!([{"field": "current_password", "code": "incorrect"}])
        );
    }
    // Paused, even with the right password.
    let started = last_failure(&pool).await;
    let reply = change(&token, PASSWORD).send(&app).await;
    assert_pause_left(&pool, &reply, started, 1).await;

    let actions = audit_actions(&pool).await;
    assert_eq!(
        actions
            .iter()
            .filter(|a| *a == "password_change_failed")
            .count(),
        5
    );
    assert_eq!(actions.iter().filter(|a| *a == "login_paused").count(), 1);
    // The login of the same user is a separate count.
    try_login(&app, "alice", PASSWORD, "203.0.113.70")
        .await
        .assert(StatusCode::OK);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn ten_wrong_current_passwords_end_the_session(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let token = login(&app(pool.clone()), "alice", PASSWORD).await;
    for attempt in 1..=10 {
        // A fresh app (the request limits are in memory) and the pauses waited out.
        let app = app(pool.clone());
        age_failures(&pool, "1 hour").await;
        let reply = change(&token, "a wrong guess").send(&app).await;
        if attempt < 10 {
            reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        } else {
            reply.assert(StatusCode::UNAUTHORIZED);
            assert_eq!(reply.token().as_deref(), Some(""), "the cookie is removed");
        }
    }
    let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(sessions, 0);
    let ended: serde_json::Value =
        sqlx::query_scalar("SELECT detail FROM audit_log WHERE action = 'session_ended'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(ended["reason"], "password_failures");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_rehash_never_overwrites_a_changed_password(pool: PgPool) {
    let id = create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let stored: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    // The password changed since `stale` was read: nothing happens.
    let replaced = gefuel::db::users::replace_hash(&pool, id, "$argon2id$stale", "$argon2id$new")
        .await
        .unwrap();
    assert!(!replaced);
    let now: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(now, stored);
    assert!(
        gefuel::db::users::replace_hash(&pool, id, &stored, "$argon2id$new")
            .await
            .unwrap()
    );
}

// ------------------------------------------------------------- theme

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_user_changes_their_theme(pool: PgPool) {
    create_user(&pool, "alex", PASSWORD, NewUser::default()).await;
    create_user(&pool, "sam", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "alex", PASSWORD).await;
    let patch =
        |body: serde_json::Value| call(Method::PATCH, "/api/v1/me").token(&token).json(&body);
    assert_eq!(me(&app, &token).await.json["color_mode"], "system");

    for mode in ["dark", "light", "system"] {
        let reply = patch(json!({ "color_mode": mode })).send(&app).await;
        reply.assert(StatusCode::OK);
        assert_eq!(reply.json["color_mode"], mode);
        assert_eq!(me(&app, &token).await.json["color_mode"], mode);
    }

    // Other fields stay, and the theme stays when the others change.
    patch(json!({ "color_mode": "dark", "display_name": "Alex Example" }))
        .send(&app)
        .await
        .assert(StatusCode::OK);
    let reply = patch(json!({ "default_currency": "CHF" })).send(&app).await;
    assert_eq!(reply.json["color_mode"], "dark");
    assert_eq!(reply.json["display_name"], "Alex Example");
    let reply = patch(json!({ "color_mode": "light" })).send(&app).await;
    assert_eq!(reply.json["display_name"], "Alex Example");
    assert_eq!(reply.json["default_currency"], "CHF");

    // Anything else is refused, and nothing changes (not even the other fields).
    for wrong in [
        json!("auto"),
        json!("Dark"),
        json!(""),
        json!(1),
        json!(true),
    ] {
        let reply = patch(json!({ "color_mode": wrong, "display_name": "Nobody" }))
            .send(&app)
            .await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    }
    let reply = patch(json!({ "color_mode": "auto" })).send(&app).await;
    assert_eq!(
        reply.json["errors"],
        json!([{ "field": "color_mode", "code": "unknown" }])
    );
    // `null` is a field left out, as for the display name.
    let reply = patch(json!({ "color_mode": null })).send(&app).await;
    reply.assert(StatusCode::OK);
    let now = me(&app, &token).await.json;
    assert_eq!(now["color_mode"], "light");
    assert_eq!(now["display_name"], "Alex Example");

    // Per account, and no audit entry: a display preference.
    let other = login(&app, "sam", PASSWORD).await;
    assert_eq!(me(&app, &other).await.json["color_mode"], "system");
    let actions: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT action FROM audit_log WHERE action <> 'login_succeeded' ORDER BY 1",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(actions, ["display_name_changed"]);
}

// ------------------------------------------------------------- display name

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_user_changes_their_own_display_name(pool: PgPool) {
    create_user(&pool, "alex", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "alex", PASSWORD).await;
    let patch =
        |body: serde_json::Value| call(Method::PATCH, "/api/v1/me").token(&token).json(&body);

    let reply = patch(json!({ "display_name": "  Alex Example " }))
        .send(&app)
        .await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["display_name"], "Alex Example");
    assert_eq!(reply.json["username"], "alex");
    assert_eq!(me(&app, &token).await.json["display_name"], "Alex Example");

    // The same rules as at sign-up.
    for (name, code) in [
        ("x".repeat(101), "too_long"),
        ("Alex\u{202e}".to_owned(), "invalid"),
        ("Al\u{200b}ex".to_owned(), "invalid"),
        ("Al\nex".to_owned(), "invalid"),
    ] {
        let reply = patch(json!({ "display_name": name })).send(&app).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.json["errors"],
            json!([{ "field": "display_name", "code": code }])
        );
    }
    assert_eq!(me(&app, &token).await.json["display_name"], "Alex Example");

    // Empty: the username.
    let reply = patch(json!({ "display_name": "   " })).send(&app).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["display_name"], "alex");

    // Only that field, and only signed in.
    patch(json!({ "display_name": "A", "username": "x" }))
        .send(&app)
        .await
        .assert(StatusCode::UNPROCESSABLE_ENTITY);
    call(Method::PATCH, "/api/v1/me")
        .json(&json!({ "display_name": "A" }))
        .send(&app)
        .await
        .assert(StatusCode::UNAUTHORIZED);

    let audit: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT detail FROM audit_log WHERE action = 'display_name_changed' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(audit.len(), 2);
    assert_eq!(audit[0], json!({ "from": "alex", "to": "Alex Example" }));
}
