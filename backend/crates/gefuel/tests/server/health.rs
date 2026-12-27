//! API tests for the health route, against a real PostgreSQL.

use crate::common;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use gefuel::web::{AppState, router};
use sqlx::PgPool;
use tower::ServiceExt;

use common::{NewUser, app, call, config_with, create_user, get, login};

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn health_is_ok(pool: PgPool) {
    let reply = get(&app(pool), "/api/v1/health").await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.json, serde_json::json!({"status": "ok"}));
    assert!(reply.headers.contains_key("x-request-id"));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn health_reports_an_unreachable_database_as_503(pool: PgPool) {
    let app = app(pool.clone());
    pool.close().await;
    let reply = get(&app, "/api/v1/health").await;
    assert_eq!(reply.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        reply.headers[header::CONTENT_TYPE],
        "application/problem+json"
    );
    assert_eq!(reply.json["code"], "unavailable");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn unknown_api_path_is_a_json_404_with_a_stable_code(pool: PgPool) {
    let reply = get(&app(pool), "/api/v1/nothing-here").await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert_eq!(
        reply.headers[header::CONTENT_TYPE],
        "application/problem+json"
    );
    assert_eq!(reply.json["code"], "not_found");
    assert_eq!(reply.json["status"], 404);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn wrong_method_is_a_json_405_for_a_signed_in_user(pool: PgPool) {
    create_user(&pool, "alice", "correct horse battery", NewUser::default()).await;
    let app = app(pool);
    // Without a session, only the listed public (method, route) pairs are open:
    // POST /health is not one of them, so deny by default answers first.
    let response = app
        .clone()
        .oneshot(Request::post("/api/v1/health").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let token = login(&app, "alice", "correct horse battery").await;
    let reply = call(Method::POST, "/api/v1/health")
        .token(&token)
        .send(&app)
        .await;
    assert_eq!(reply.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(
        reply.headers[header::CONTENT_TYPE],
        "application/problem+json"
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn healthcheck_succeeds_against_a_running_server(pool: PgPool) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let bind = listener.local_addr().unwrap().to_string();
    let config = config_with(&[("BIND_ADDR", bind.as_str())]);
    let app = router(AppState::new(config.clone(), pool));
    tokio::spawn(async move { axum::serve(listener, app).await });
    gefuel::healthcheck::check(&config).await.unwrap();
}
