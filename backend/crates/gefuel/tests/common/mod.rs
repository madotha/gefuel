//! Shared helpers for API tests.
//!
//! Each test gets a fresh PostgreSQL database from `#[sqlx::test]`, created with
//! the same embedded migrator the server runs at startup.
#![allow(dead_code)] // each test file uses a different part

pub mod plans;

use std::{
    collections::HashMap,
    convert::Infallible,
    net::{IpAddr, SocketAddr},
    time::Duration,
};

use axum::{
    Router,
    body::{Body, to_bytes},
    extract::ConnectInfo,
    http::{HeaderMap, Method, Request, StatusCode, header},
};
use gefuel::{
    auth::{
        Auth,
        password::{Hasher, MAX_CONCURRENT_HASHES, MAX_WAITING},
        throttle::{LimiterClock, Limiters},
    },
    config::Config,
    web::{AppState, router},
};
use serde_json::Value;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

pub const PUBLIC_URL: &str = "https://gefuel.example.org";
pub const COOKIE: &str = "__Host-gefuel_session";
/// `SECRET_KEY` of the tests: base64 of `gefuel-TEST-only-not-a-real-key!`.
pub const TEST_SECRET_KEY: &str = "Z2VmdWVsLVRFU1Qtb25seS1ub3QtYS1yZWFsLWtleSE="; // repo-check: allow (test key)
/// The address requests come from unless a test says otherwise.
pub const CLIENT: &str = "192.0.2.10";

pub fn config() -> Config {
    config_with(&[])
}

pub fn config_with(extra: &[(&str, &str)]) -> Config {
    let mut env: HashMap<&str, &str> = HashMap::from([
        ("PUBLIC_URL", PUBLIC_URL),
        // Never used: tests receive their pool from `#[sqlx::test]`.
        ("DATABASE_URL", "postgres://unused@localhost/unused"),
        ("SECRET_KEY", TEST_SECRET_KEY),
        // No test asks the ECB: tests of the rates bring their own source.
        ("FX_PROVIDER", "none"),
    ]);
    env.extend(extra.iter().copied());
    Config::from_lookup(|name| env.get(name).map(|v| (*v).to_owned())).unwrap()
}

pub fn app(pool: PgPool) -> Router {
    app_with(config(), pool)
}

/// The app with this configuration; see [`state`].
pub fn app_with(config: Config, pool: PgPool) -> Router {
    router(state(config, pool, &LimiterClock::manual()))
}

/// The app and its state (to look at the hasher, for example).
pub fn app_and_state(pool: PgPool) -> (Router, AppState) {
    let state = state(config(), pool, &LimiterClock::manual());
    (router(state.clone()), state)
}

/// The app and the clock of its rate limiters, for tests that let time pass.
pub fn app_and_clock(pool: PgPool) -> (Router, LimiterClock) {
    let clock = LimiterClock::manual();
    (router(state(config(), pool, &clock)), clock)
}

/// The app as it hashes passwords in an install, for tests of just that. It takes much longer.
pub fn with_real_passwords(mut state: AppState) -> AppState {
    let auth = std::sync::Arc::get_mut(&mut state.auth).expect("not shared yet");
    auth.hasher = Hasher::with_limits(MAX_CONCURRENT_HASHES, MAX_WAITING, Duration::from_secs(600));
    state
}

/// The app's state for tests. Two differences from production, both so that
/// a result never depends on how fast (or how busy) the machine is:
///
/// - The rate limiters run on a manual clock that stands still unless the test
///   moves it: the budgets do not refill while a slow test runs.
/// - A password check waits for a hashing slot as long as it takes instead of
///   answering `busy` after a few seconds (that limit has its own unit test).
///
/// And passwords are hashed cheaply; see [`with_real_passwords`].
pub fn state(config: Config, pool: PgPool, clock: &LimiterClock) -> AppState {
    let mut auth = Auth::new(&config.public_url);
    auth.limiters = Limiters::with_clock(clock);
    auth.hasher =
        Hasher::with_limits(MAX_CONCURRENT_HASHES, MAX_WAITING, Duration::from_secs(600)).cheap();
    AppState::with_auth(config, pool, auth)
}

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub json: Value,
    /// The body as it came, for answers that are no JSON.
    pub body: Vec<u8>,
}

impl Reply {
    /// The `Set-Cookie` header for the session cookie, if any.
    pub fn set_cookie(&self) -> Option<String> {
        self.headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .find(|v| v.starts_with(&format!("{COOKIE}=")))
            .map(str::to_owned)
    }

    /// The session token the response sets (empty when it clears the cookie).
    pub fn token(&self) -> Option<String> {
        let set = self.set_cookie()?;
        let value = set.split(';').next()?.split_once('=')?.1;
        Some(value.to_owned())
    }

    pub fn code(&self) -> &str {
        self.json["code"].as_str().unwrap_or("")
    }

    #[track_caller]
    pub fn assert(&self, status: StatusCode) -> &Self {
        assert_eq!(self.status, status, "body: {}", self.json);
        self
    }
}

/// A request as a browser on the app's own origin would send it.
pub struct Call {
    method: Method,
    path: String,
    headers: Vec<(String, String)>,
    body: Option<Vec<u8>>,
    endless: bool,
    ip: IpAddr,
    same_origin: bool,
}

pub fn call(method: Method, path: &str) -> Call {
    Call {
        method,
        path: path.to_owned(),
        headers: Vec::new(),
        body: None,
        endless: false,
        ip: CLIENT.parse().unwrap(),
        same_origin: true,
    }
}

pub fn get_as(path: &str, token: &str) -> Call {
    call(Method::GET, path).token(token)
}

impl Call {
    pub fn json(mut self, value: &Value) -> Self {
        self.body = Some(serde_json::to_vec(value).unwrap());
        self.header("content-type", "application/json")
    }

    pub fn raw_body(mut self, content_type: Option<&str>, body: &str) -> Self {
        self.body = Some(body.as_bytes().to_vec());
        if let Some(kind) = content_type {
            self = self.header("content-type", kind);
        }
        self
    }

    pub fn bytes(mut self, content_type: &str, body: &[u8]) -> Self {
        self.body = Some(body.to_vec());
        self.header("content-type", content_type)
    }

    /// A body of which nothing ever arrives.
    pub fn endless(mut self, content_type: &str) -> Self {
        self.endless = true;
        self.header("content-type", content_type)
    }

    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    pub fn token(self, token: &str) -> Self {
        let cookie = format!("{COOKIE}={token}");
        self.header("cookie", &cookie)
    }

    pub fn ip(mut self, ip: &str) -> Self {
        self.ip = ip.parse().unwrap();
        self
    }

    /// Without the `Sec-Fetch-Site: same-origin` a browser adds by itself.
    pub fn no_fetch_metadata(mut self) -> Self {
        self.same_origin = false;
        self
    }

    pub async fn send(self, app: &Router) -> Reply {
        let response = self.send_raw(app).await;
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), 1 << 27).await.unwrap();
        Reply {
            status,
            headers,
            json: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            body: bytes.to_vec(),
        }
    }

    /// The response as it is, the body not yet read (for downloads).
    pub async fn send_raw(self, app: &Router) -> axum::response::Response {
        let mut builder = Request::builder()
            .method(self.method.clone())
            .uri(&self.path);
        if self.same_origin && self.method != Method::GET && self.method != Method::HEAD {
            builder = builder.header("sec-fetch-site", "same-origin");
        }
        for (name, value) in &self.headers {
            builder = builder.header(name, value);
        }
        let body = if self.endless {
            Body::from_stream(futures_util::stream::pending::<Result<Vec<u8>, Infallible>>())
        } else {
            self.body.map_or_else(Body::empty, Body::from)
        };
        let mut request = builder.body(body).unwrap();
        request
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::new(self.ip, 40000)));
        app.clone().oneshot(request).await.unwrap()
    }
}

pub async fn get(app: &Router, path: &str) -> Reply {
    call(Method::GET, path).send(app).await
}

/// Options for a test user.
#[derive(Clone, Copy, Default)]
pub struct NewUser {
    pub admin: bool,
    pub must_change_password: bool,
}

/// Creates a user with a cheap Argon2id hash of `password`. The username is
/// stored the way the app stores it (lower case), the display name as given.
pub async fn create_user(pool: &PgPool, username: &str, password: &str, options: NewUser) -> Uuid {
    let hash = Hasher::default().cheap().hash(password).await.unwrap();
    let canonical = gefuel::auth::username::canonical(username).expect("a valid test username");
    sqlx::query_scalar(
        "INSERT INTO users (username, display_name, password_hash, is_admin, must_change_password)
         VALUES ($1, $2, $3, $4, $5) RETURNING id",
    )
    .bind(canonical)
    .bind(username)
    .bind(hash)
    .bind(options.admin)
    .bind(options.must_change_password)
    .fetch_one(pool)
    .await
    .unwrap()
}

pub fn credentials(username: &str, password: &str) -> Value {
    serde_json::json!({ "username": username, "password": password })
}

pub async fn try_login(app: &Router, username: &str, password: &str, ip: &str) -> Reply {
    call(Method::POST, "/api/v1/auth/login")
        .ip(ip)
        .json(&credentials(username, password))
        .send(app)
        .await
}

/// Logs in and returns the session token.
pub async fn login(app: &Router, username: &str, password: &str) -> String {
    let reply = try_login(app, username, password, CLIENT).await;
    reply.assert(StatusCode::OK);
    reply.token().expect("login sets the session cookie")
}

pub async fn audit_actions(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar("SELECT action FROM audit_log ORDER BY at, id")
        .fetch_all(pool)
        .await
        .unwrap()
}

/// Sends all calls at once and returns the replies in order (concurrent
/// requests, as an attacker would send them).
pub async fn burst(app: &Router, calls: Vec<Call>) -> Vec<Reply> {
    let mut set = tokio::task::JoinSet::new();
    for (index, call) in calls.into_iter().enumerate() {
        let app = app.clone();
        set.spawn(async move { (index, call.send(&app).await) });
    }
    let mut replies: Vec<(usize, Reply)> = set.join_all().await;
    replies.sort_by_key(|(index, _)| *index);
    replies.into_iter().map(|(_, reply)| reply).collect()
}

pub fn login_call(username: &str, password: &str, ip: &str) -> Call {
    call(Method::POST, "/api/v1/auth/login")
        .ip(ip)
        .json(&credentials(username, password))
}

/// How many replies have this status.
pub fn count(replies: &[Reply], status: StatusCode) -> usize {
    replies.iter().filter(|r| r.status == status).count()
}

/// A black picture.
pub fn png(side: u32) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(side, side)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}
