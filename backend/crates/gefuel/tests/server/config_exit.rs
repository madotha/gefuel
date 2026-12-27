//! A bad configuration must list every problem at once and exit non-zero.

use std::process::Command;

#[test]
fn bad_config_lists_all_problems_and_fails() {
    let output = Command::new(env!("CARGO_BIN_EXE_gefuel"))
        .env_clear()
        .env("PUBLIC_URL", "ftp://example.org")
        .env("DATABASE_URL", "mysql://user:s3cret@host/db")
        .env("BIND_ADDR", "not-an-address")
        .env("LOG_LEVEL", "loud")
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    for variable in [
        "PUBLIC_URL",
        "DATABASE_URL",
        "SECRET_KEY",
        "BIND_ADDR",
        "LOG_LEVEL",
    ] {
        assert!(stderr.contains(variable), "{variable} missing in: {stderr}");
    }
    assert!(!stderr.contains("s3cret"), "a secret leaked: {stderr}");
}

#[test]
fn healthcheck_fails_when_nothing_listens() {
    let output = Command::new(env!("CARGO_BIN_EXE_gefuel"))
        .arg("healthcheck")
        .env_clear()
        .env("PUBLIC_URL", "http://localhost")
        .env("DATABASE_URL", "postgres://u:p@localhost/none")
        // Base64 of `gefuel-TEST-only-not-a-real-key!`.
        .env("SECRET_KEY", "Z2VmdWVsLVRFU1Qtb25seS1ub3QtYS1yZWFsLWtleSE=") // repo-check: allow (test key)
        .env("BIND_ADDR", "127.0.0.1:1")
        .output()
        .unwrap();
    assert!(!output.status.success());
}
