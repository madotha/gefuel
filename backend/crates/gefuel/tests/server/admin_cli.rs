//! `gefuel admin ...` (architecture, section 6 "Break-glass"): the commands as
//! library calls, and the binary itself against the test database.

use crate::common;

use std::{
    io::Write,
    process::{Command, Stdio},
};

use axum::http::StatusCode;
use gefuel::{
    admin_cli::{self, Error},
    auth::password::Hasher,
    secret::Secret,
};
use serde_json::{Value, json};
use sqlx::PgPool;

use common::{CLIENT, NewUser, app, create_user, get_as, login, try_login};

const PASSWORD: &str = "correct horse battery";
const RESET_TO: &str = "an operator chosen passphrase";

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn reset_password_ends_sessions_lifts_pauses_and_audits(pool: PgPool) {
    let id = create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let phone = login(&app, "alice", PASSWORD).await;
    let laptop = login(&app, "alice", PASSWORD).await;
    // Paused after wrong guesses from another network.
    for _ in 0..5 {
        try_login(&app, "alice", "a wrong guess", "203.0.113.9")
            .await
            .assert(StatusCode::UNAUTHORIZED);
    }
    try_login(&app, "alice", PASSWORD, "203.0.113.9")
        .await
        .assert(StatusCode::TOO_MANY_REQUESTS);

    let reset = admin_cli::reset_password(&pool, &Hasher::default(), "Alice", None)
        .await
        .unwrap();
    assert_eq!(reset.username, "alice");
    assert_eq!(reset.sessions_ended, 2);
    let generated = reset.generated.unwrap().expose().clone();
    assert_eq!(generated.chars().count(), 20);

    for token in [&phone, &laptop] {
        get_as("/api/v1/me", token)
            .send(&app)
            .await
            .assert(StatusCode::UNAUTHORIZED);
    }
    try_login(&app, "alice", PASSWORD, CLIENT)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    // The pause is lifted, and the new password must be changed.
    let reply = try_login(&app, "alice", &generated, "203.0.113.9").await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["must_change_password"], true);

    let (actor, target, detail): (Option<uuid::Uuid>, Option<uuid::Uuid>, Value) = sqlx::query_as(
        "SELECT actor_user_id, target_id, detail FROM audit_log WHERE action = 'password_reset'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((actor, target), (None, Some(id)));
    let expected = json!({
        "via": "cli", "sessions_ended": 2, "invitations_revoked": 0, "identities_removed": 0,
        "access_keys_revoked": 0
    });
    assert_eq!(detail, expected);
    assert!(!detail.to_string().contains(&generated));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn reset_password_takes_a_given_password_under_the_rules(pool: PgPool) {
    create_user(&pool, "bob", PASSWORD, NewUser::default()).await;
    let hasher = Hasher::default();
    let given = |p: &str| Some(Secret::new(p.to_owned()));
    for (password, expected) in [
        ("short", "fewer than 12 characters"),
        ("bob.the.user.x", ""),
        ("password1234", "a common password"),
    ] {
        let result = admin_cli::reset_password(&pool, &hasher, "bob", given(password)).await;
        if expected.is_empty() {
            assert!(result.is_ok(), "{password}");
        } else {
            let error = result.unwrap_err();
            assert!(matches!(error, Error::Refused(_)));
            assert!(error.to_string().contains(expected), "{error}");
        }
    }
    let reset = admin_cli::reset_password(&pool, &hasher, "bob", given(RESET_TO))
        .await
        .unwrap();
    assert!(reset.generated.is_none());
    login(&app(pool.clone()), "bob", RESET_TO).await;

    assert!(matches!(
        admin_cli::reset_password(&pool, &hasher, "nobody", None).await,
        Err(Error::UnknownUser(_))
    ));
    assert!(matches!(
        admin_cli::reset_password(&pool, &hasher, "not a name!", None).await,
        Err(Error::UnknownUser(_))
    ));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn reset_totp_without_totp_changes_nothing(pool: PgPool) {
    create_user(&pool, "bob", PASSWORD, NewUser::default()).await;
    assert_eq!(
        admin_cli::reset_totp(&pool, "BOB").await.unwrap(),
        ("bob".to_owned(), false)
    );
    assert!(matches!(
        admin_cli::reset_totp(&pool, "nobody").await,
        Err(Error::UnknownUser(_))
    ));
    let entries: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_log")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(entries, 0, "nothing changed, nothing audited");
}

/// `DATABASE_URL` of this test's own database (the base URL comes from the
/// environment the tests run in).
fn database_url(pool: &PgPool) -> String {
    let base = std::env::var("DATABASE_URL").expect("DATABASE_URL is set for the tests");
    let (server, _) = base.rsplit_once('/').unwrap();
    format!(
        "{server}/{}",
        pool.connect_options().get_database().unwrap()
    )
}

fn gefuel_admin(pool: &PgPool, args: &[&str], stdin: &str) -> (bool, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_gefuel"))
        .arg("admin")
        .args(args)
        .env_clear()
        .env("DATABASE_URL", database_url(pool))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_binary_resets_one_user_and_tells_nothing_about_others(pool: PgPool) {
    create_user(&pool, "alice", PASSWORD, NewUser::default()).await;
    create_user(
        &pool,
        "carol-the-admin",
        PASSWORD,
        NewUser {
            admin: true,
            ..NewUser::default()
        },
    )
    .await;
    let app = app(pool.clone());
    let session = login(&app, "alice", PASSWORD).await;

    let (ok, stdout, stderr) = gefuel_admin(&pool, &["reset-password", "alice"], "");
    assert!(ok, "{stderr}");
    let generated = stdout
        .lines()
        .find_map(|line| {
            line.strip_prefix("New password (shown only here, not in the server log): ")
        })
        .expect("the generated password is shown")
        .to_owned();
    assert!(stdout.contains("1 session(s) ended"), "{stdout}");
    assert!(!stdout.contains("carol") && !stderr.contains("carol"));
    get_as("/api/v1/me", &session)
        .send(&app)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    login(&app, "alice", &generated).await;

    let (ok, stdout, stderr) = gefuel_admin(
        &pool,
        &["reset-password", "alice", "--password-stdin"],
        &format!("{RESET_TO}\n"),
    );
    assert!(ok, "{stderr}");
    assert!(!stdout.contains(RESET_TO), "a given password is not echoed");
    login(&app, "alice", RESET_TO).await;

    let (ok, _, stderr) = gefuel_admin(&pool, &["reset-password", "nobody"], "");
    assert!(!ok);
    assert!(stderr.contains("there is no user \"nobody\""), "{stderr}");
    assert!(!stderr.contains("carol"));

    let (ok, stdout, _) = gefuel_admin(&pool, &["reset-totp", "alice"], "");
    assert!(ok);
    assert!(stdout.contains("Nothing changed"), "{stdout}");

    let (ok, _, stderr) = gefuel_admin(&pool, &["delete-everything"], "");
    assert!(!ok);
    assert!(stderr.contains("Usage: gefuel admin"));
}

#[test]
fn the_binary_needs_a_database_url_and_never_prints_it() {
    let output = Command::new(env!("CARGO_BIN_EXE_gefuel"))
        .args(["admin", "reset-password", "alice"])
        .env_clear()
        .env("DATABASE_URL", "mysql://user:s3cret@host/db")
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("DATABASE_URL"), "{stderr}");
    assert!(!stderr.contains("s3cret"));
}
