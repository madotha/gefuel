//! API tests for the health route, against a real PostgreSQL.

mod common;

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use gefuel::web::{AppState, router};
use sqlx::PgPool;
use tower::ServiceExt;

use common::{app, config_with, get};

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
async fn wrong_method_is_a_json_405(pool: PgPool) {
    let response = app(pool)
        .oneshot(Request::post("/api/v1/health").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "application/problem+json"
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn healthcheck_succeeds_against_a_running_server(pool: PgPool) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let bind = listener.local_addr().unwrap().to_string();
    let config = config_with(&[("BIND_ADDR", bind.as_str())]);
    let app = router(AppState {
        config: Arc::new(config.clone()),
        pool,
    });
    tokio::spawn(async move { axum::serve(listener, app).await });
    gefuel::healthcheck::check(&config).await.unwrap();
}
