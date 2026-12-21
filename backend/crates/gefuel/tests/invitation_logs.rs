//! The invitation token never reaches a log, the audit log or the database.
//! A test binary of its own: it installs the global log subscriber.

mod common;

use std::{
    io::Write,
    sync::{Arc, Mutex},
};

use axum::{
    Router,
    http::{Method, StatusCode},
};
use serde_json::json;
use sqlx::PgPool;

use common::{NewUser, Reply, app, call, create_user, login, try_login};

const PASSWORD: &str = "correct horse battery";
const NEW_PASSWORD: &str = "a fresh long passphrase";

async fn new_token(app: &Router, session: &str) -> String {
    let reply = call(Method::POST, "/api/v1/invitations")
        .token(session)
        .json(&json!({}))
        .send(app)
        .await;
    reply.assert(StatusCode::CREATED);
    let link = reply.json["link"].as_str().unwrap();
    link.split_once('#').unwrap().1.to_owned()
}

async fn check(app: &Router, token: &str, ip: &str) -> Reply {
    call(Method::POST, "/api/v1/invitations/check")
        .ip(ip)
        .json(&json!({ "token": token }))
        .send(app)
        .await
}

async fn accept(app: &Router, token: &str, username: &str, ip: &str) -> Reply {
    call(Method::POST, "/api/v1/invitations/accept")
        .ip(ip)
        .json(&json!({ "token": token, "username": username, "password": NEW_PASSWORD }))
        .send(app)
        .await
}

/// A writer for the log lines of one test.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_token_never_reaches_a_log_the_audit_log_or_the_database(pool: PgPool) {
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .json()
        .with_writer(move || writer.clone())
        .finish();
    // The only test of this binary: a global subscriber sees every thread.
    tracing::subscriber::set_global_default(subscriber).unwrap();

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
    let admin = login(&app, "admin", PASSWORD).await;
    let token = new_token(&app, &admin).await;
    let wrong = format!("{}x", &token[..42]);
    check(&app, &token, "198.51.100.1")
        .await
        .assert(StatusCode::OK);
    check(&app, &wrong, "198.51.100.1")
        .await
        .assert(StatusCode::NOT_FOUND);
    accept(&app, &token, "sam", "198.51.100.1")
        .await
        .assert(StatusCode::OK);
    accept(&app, &token, "sam2", "198.51.100.1")
        .await
        .assert(StatusCode::NOT_FOUND);
    try_login(&app, "sam", NEW_PASSWORD, "198.51.100.1")
        .await
        .assert(StatusCode::OK);

    let logs = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
    // The refused check is logged (the request lines come from the server's own layer).
    assert!(logs.contains("invitation refused"), "the capture works");
    for secret in [
        &token,
        &wrong,
        &token[..20].to_owned(),
        &NEW_PASSWORD.to_owned(),
    ] {
        assert!(!logs.contains(secret.as_str()), "a secret in the log");
    }
    let audit: Vec<String> = sqlx::query_scalar("SELECT detail::text FROM audit_log")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert!(audit.iter().all(|detail| !detail.contains(&token[..20])));
    // Nowhere in the database either (only its hash).
    let dump: String = sqlx::query_scalar(
        "SELECT coalesce(string_agg(t::text, ' '), '') FROM (
             SELECT row_to_json(i)::text AS t FROM invitations i
             UNION ALL SELECT row_to_json(a)::text FROM audit_log a
             UNION ALL SELECT row_to_json(s)::text FROM sessions s) x",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!dump.contains(&token[..20]));
}
