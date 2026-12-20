//! Shared helpers for API tests.
//!
//! Each test gets a fresh PostgreSQL database from `#[sqlx::test]`, created with
//! the same embedded migrator the server runs at startup.
#![allow(dead_code)] // each test file uses a different part

use std::{collections::HashMap, sync::Arc};

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{HeaderMap, Request, StatusCode},
};
use gefuel::{
    config::Config,
    web::{AppState, router},
};
use sqlx::PgPool;
use tower::ServiceExt;

pub fn config() -> Config {
    config_with(&[])
}

pub fn config_with(extra: &[(&str, &str)]) -> Config {
    let mut env: HashMap<&str, &str> = HashMap::from([
        ("PUBLIC_URL", "https://gefuel.example.org"),
        // Never used: tests receive their pool from `#[sqlx::test]`.
        ("DATABASE_URL", "postgres://unused@localhost/unused"),
    ]);
    env.extend(extra.iter().copied());
    Config::from_lookup(|name| env.get(name).map(|v| (*v).to_owned())).unwrap()
}

pub fn app(pool: PgPool) -> Router {
    router(AppState {
        config: Arc::new(config()),
        pool,
    })
}

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub json: serde_json::Value,
}

pub async fn get(app: &Router, path: &str) -> Reply {
    let response = app
        .clone()
        .oneshot(Request::get(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), 1 << 20).await.unwrap();
    Reply {
        status,
        headers,
        json: serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    }
}
