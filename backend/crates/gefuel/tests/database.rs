//! The M0 schema as the migrations create it.

use sqlx::PgPool;

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn migrations_create_exactly_the_m0_tables(pool: PgPool) {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.tables
         WHERE table_schema = 'public' AND table_type = 'BASE TABLE'
           AND table_name <> '_sqlx_migrations'
         ORDER BY table_name",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        tables,
        ["audit_log", "instance_settings", "sessions", "users"]
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn instance_settings_is_a_single_row_with_defaults(pool: PgPool) {
    let (name, password_login, invite): (String, String, String) = sqlx::query_as(
        "SELECT instance_name, password_login, invite_new_users FROM instance_settings",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (name.as_str(), password_login.as_str(), invite.as_str()),
        ("Gefuel", "all", "admins")
    );

    let second = sqlx::query("INSERT INTO instance_settings (id) VALUES (false)")
        .execute(&pool)
        .await;
    assert!(second.is_err(), "a second settings row must be impossible");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn usernames_are_unique_ignoring_case(pool: PgPool) {
    sqlx::query("INSERT INTO users (username, display_name) VALUES ('Admin', 'Admin')")
        .execute(&pool)
        .await
        .unwrap();
    let duplicate =
        sqlx::query("INSERT INTO users (username, display_name) VALUES ('aDMIN', 'Other')")
            .execute(&pool)
            .await;
    assert!(duplicate.is_err());
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn each_test_gets_its_own_database(pool: PgPool) {
    // Another test inserts a user too; if databases were shared, one of them would fail.
    sqlx::query("INSERT INTO users (username, display_name) VALUES ('isolated', 'Isolated')")
        .execute(&pool)
        .await
        .unwrap();
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn deleting_a_user_ends_their_sessions_but_keeps_the_audit_log(pool: PgPool) {
    let user: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO users (username, display_name) VALUES ('u', 'U') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, state, auth_method, authenticated_at,
                               last_seen_at, idle_expires_at, absolute_expires_at)
         VALUES (decode(repeat('ab', 32), 'hex'), $1, 'active', 'password',
                 now(), now(), now() + interval '30 days', now() + interval '180 days')",
    )
    .bind(user)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO audit_log (actor_user_id, action) VALUES ($1, 'login')")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();

    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();

    let sessions: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions")
        .fetch_one(&pool)
        .await
        .unwrap();
    let audit: (i64, i64) = sqlx::query_as("SELECT count(*), count(actor_user_id) FROM audit_log")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(sessions, 0);
    assert_eq!(audit, (1, 0), "one entry kept, its actor cleared");
}
