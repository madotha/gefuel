//! The generated first-run password as the server binary prints it: one marked
//! line, whatever the log level, and nowhere else in the output.

use crate::common;

use std::{
    io::{BufRead, BufReader, Read},
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::Duration,
};

use axum::http::StatusCode;
use sqlx::PgPool;

use common::{CLIENT, app, try_login};

const MARKER: &str = "GEFUEL FIRST RUN";

fn database_url(pool: &PgPool) -> String {
    let base = std::env::var("DATABASE_URL").expect("DATABASE_URL is set for the tests");
    let (server, _) = base.rsplit_once('/').unwrap();
    format!(
        "{server}/{}",
        pool.connect_options().get_database().unwrap()
    )
}

/// Starts `gefuel serve`, reads its output until a line contains `until`, then
/// stops it and returns everything it wrote (stdout and stderr).
fn run_server(pool: &PgPool, log_level: &str, log_format: &str, until: &str) -> String {
    let mut child: Child = Command::new(env!("CARGO_BIN_EXE_gefuel"))
        .arg("serve")
        .env_clear()
        .env("PUBLIC_URL", "http://localhost")
        .env("DATABASE_URL", database_url(pool))
        // Base64 of `gefuel-TEST-only-not-a-real-key!`.
        .env("SECRET_KEY", "Z2VmdWVsLVRFU1Qtb25seS1ub3QtYS1yZWFsLWtleSE=") // repo-check: allow (test key)
        .env("BIND_ADDR", "127.0.0.1:0")
        // No request to the ECB from a test.
        .env("FX_PROVIDER", "none")
        .env("LOG_LEVEL", log_level)
        .env("LOG_FORMAT", log_format)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let (lines, received) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if lines.send(line).is_err() {
                break;
            }
        }
    });
    let mut output = String::new();
    loop {
        let Ok(line) = received.recv_timeout(Duration::from_secs(60)) else {
            let _ = child.kill();
            let mut errors = String::new();
            let _ = stderr.read_to_string(&mut errors);
            panic!("no line with {until:?}; output:\n{output}\nstderr:\n{errors}");
        };
        let done = line.contains(until);
        output.push_str(&line);
        output.push('\n');
        if done {
            break;
        }
    }
    child.kill().unwrap();
    child.wait().unwrap();
    reader.join().unwrap();
    output.extend(received.try_iter().map(|line| line + "\n"));
    stderr.read_to_string(&mut output).unwrap();
    output
}

/// The password in the marked line (text or JSON format).
fn password_in(output: &str) -> String {
    let lines: Vec<&str> = output.lines().filter(|l| l.contains(MARKER)).collect();
    assert_eq!(lines.len(), 1, "exactly one marked line:\n{output}");
    let after = lines[0]
        .split("with the password ")
        .nth(1)
        .expect("the line names the password");
    let password = after.split(' ').next().unwrap().to_owned();
    assert_eq!(password.chars().count(), 20, "{}", lines[0]);
    password
}

async fn age_generated_password(pool: &PgPool) {
    sqlx::query(
        "UPDATE users SET initial_password_generated_at = initial_password_generated_at - interval '2 minutes'
         WHERE initial_password_generated_at IS NOT NULL",
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_server_prints_the_generated_password_once_until_it_is_used(pool: PgPool) {
    // Even at level `error` the line is printed (it bypasses the log filter).
    let first_output = run_server(&pool, "error", "json", MARKER);
    let first = password_in(&first_output);
    assert_eq!(
        first_output.matches(&first).count(),
        1,
        "the password appears only in the marked line:\n{first_output}"
    );
    let line = first_output.lines().find(|l| l.contains(MARKER)).unwrap();
    let json: serde_json::Value = serde_json::from_str(line).unwrap();
    assert_eq!(json["level"], "WARN");

    // A restart before it was used: a new password, the old one is void.
    age_generated_password(&pool).await;
    let second_output = run_server(&pool, "info", "text", "listening");
    let second = password_in(&second_output);
    assert_ne!(first, second);
    assert_eq!(second_output.matches(&second).count(), 1, "{second_output}");
    let app = app(pool.clone());
    try_login(&app, "admin", &first, CLIENT)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    try_login(&app, "admin", &second, CLIENT)
        .await
        .assert(StatusCode::OK);

    // Used: no password is printed any more.
    age_generated_password(&pool).await;
    let third_output = run_server(&pool, "info", "json", "listening");
    assert!(!third_output.contains(MARKER), "{third_output}");
    assert!(!third_output.contains(&second));
    let admins: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(admins, 1);
}
