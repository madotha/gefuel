//! Single sign-on (architecture, section 6 "OIDC" and "Break-glass") against a
//! small identity provider that runs inside the test (discovery, keys, token
//! endpoint with PKCE and client authentication; ID tokens signed with RS256).
//! The test plays the browser and the person at the provider: it starts the
//! flow, "signs in" at the provider (which hands out a code), and follows the
//! redirect back to the callback.

use crate::common;

use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex, OnceLock},
};

use axum::{
    Json, Router,
    extract::{Form, State},
    http::{HeaderMap, Method, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use gefuel::{
    admin_cli,
    auth::{
        throttle::LimiterClock,
        totp::{code_for_step, now_unix, step_of},
    },
    web::router,
};
use openidconnect::{
    Audience, ClientId, EmptyAdditionalClaims, EndUserEmail, EndUserName, EndUserUsername,
    IssuerUrl, JsonWebKeyId, Nonce, PrivateSigningKey, StandardClaims, SubjectIdentifier,
    core::{
        CoreHmacKey, CoreIdToken, CoreIdTokenClaims, CoreJsonWebKeySet, CoreJwsSigningAlgorithm,
        CoreRsaPrivateSigningKey,
    },
    url::Url,
};
use rsa::{
    RsaPrivateKey,
    pkcs1::{EncodeRsaPrivateKey, LineEnding},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use common::{
    COOKIE, NewUser, PUBLIC_URL, Reply, app_with, audit_actions, call, config, config_with,
    create_user, get_as, login, try_login,
};

const PASSWORD: &str = "correct horse battery";
const CLIENT_ID: &str = "gefuel-test";
const CLIENT_SECRET: &str = "test-client-secret"; // repo-check: allow (test provider)
const FLOW_COOKIE: &str = "__Host-gefuel_flow";

// --- The test identity provider ---------------------------------------------

/// Two RSA keys (PEM), made once per test run: the second one is for key rotation.
fn key_pems() -> &'static [String; 2] {
    static KEYS: OnceLock<[String; 2]> = OnceLock::new();
    KEYS.get_or_init(|| {
        let make = || {
            RsaPrivateKey::new(&mut rsa::rand_core::OsRng, 2048)
                .unwrap()
                .to_pkcs1_pem(LineEnding::LF)
                .unwrap()
                .to_string()
        };
        [make(), make()]
    })
}

fn signing_key(index: usize) -> CoreRsaPrivateSigningKey {
    CoreRsaPrivateSigningKey::from_pem(
        &key_pems()[index],
        Some(JsonWebKeyId::new(format!("key-{index}"))),
    )
    .unwrap()
}

/// How the provider bends the ID token for a test.
#[derive(Clone, Default)]
struct Tweak {
    nonce: Option<String>,
    expired: bool,
    /// Instead of just our client ID.
    audiences: Option<Vec<String>>,
    azp: Option<String>,
    /// Instead of the provider's issuer.
    issuer: Option<String>,
    email: Option<String>,
    username: Option<String>,
    /// The `name` claim.
    name: Option<String>,
    auth_time: AuthTime,
    alg: Alg,
}

/// The ID token's `auth_time`.
#[derive(Clone, Copy, Default)]
enum AuthTime {
    /// The person signed in at the provider just now.
    #[default]
    Now,
    /// A silent sign-in: the provider's session is this many seconds old.
    Ago(i64),
    Missing,
}

#[derive(Clone, Copy, Default)]
enum Alg {
    #[default]
    Rs256,
    /// Signed with the client secret.
    Hs256,
    /// Not signed at all.
    None,
}

struct Grant {
    subject: String,
    nonce: String,
    challenge: String,
    redirect_uri: String,
    tweak: Tweak,
}

struct ProviderState {
    issuer: String,
    /// Index of the key that signs; the keys published in the JWKS.
    signing: usize,
    published: Vec<usize>,
    grants: HashMap<String, Grant>,
    up: bool,
    discoveries: usize,
    /// Says in its discovery document that it always sends `iss` (RFC 9207).
    iss_parameter: bool,
    /// Answers with keys larger than the app reads.
    huge_jwks: bool,
}

#[derive(Clone)]
struct Provider {
    url: String,
    state: Arc<Mutex<ProviderState>>,
}

impl Provider {
    async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr: SocketAddr = listener.local_addr().unwrap();
        let url = format!("http://127.0.0.1:{}", addr.port());
        let state = Arc::new(Mutex::new(ProviderState {
            issuer: url.clone(),
            signing: 0,
            published: vec![0],
            grants: HashMap::new(),
            up: true,
            discoveries: 0,
            iss_parameter: false,
            huge_jwks: false,
        }));
        let router = Router::new()
            .route("/.well-known/openid-configuration", get(discovery))
            .route("/jwks", get(jwks))
            .route("/token", post(token))
            .with_state(state.clone());
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        Self { url, state }
    }

    fn set_up(&self, up: bool) {
        self.state.lock().unwrap().up = up;
    }

    /// The person signs in at the provider as `subject`: the provider checks
    /// the authorization request and hands out a code for the redirect back.
    fn authorize(&self, request: &Authorization, subject: &str, tweak: Tweak) -> String {
        assert_eq!(request.param("response_type"), "code");
        assert_eq!(request.param("client_id"), CLIENT_ID);
        assert_eq!(request.param("code_challenge_method"), "S256");
        let scope = request.param("scope");
        let scopes: Vec<&str> = scope.split(' ').collect();
        assert!(scopes.contains(&"openid"), "{scopes:?}");
        assert_eq!(
            request.param("redirect_uri"),
            format!("{PUBLIC_URL}/api/v1/auth/oidc/callback")
        );
        let code = Uuid::now_v7().to_string();
        self.state.lock().unwrap().grants.insert(
            code.clone(),
            Grant {
                subject: subject.to_owned(),
                nonce: request.param("nonce"),
                challenge: request.param("code_challenge"),
                redirect_uri: request.param("redirect_uri"),
                tweak,
            },
        );
        code
    }

    fn discoveries(&self) -> usize {
        self.state.lock().unwrap().discoveries
    }
}

type Shared = State<Arc<Mutex<ProviderState>>>;

async fn discovery(State(state): Shared) -> Response {
    let mut state = state.lock().unwrap();
    if !state.up {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    state.discoveries += 1;
    let issuer = state.issuer.clone();
    let iss_parameter = state.iss_parameter;
    Json(json!({
        "authorization_response_iss_parameter_supported": iss_parameter,
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}/authorize"),
        "token_endpoint": format!("{issuer}/token"),
        "jwks_uri": format!("{issuer}/jwks"),
        "response_types_supported": ["code"],
        "subject_types_supported": ["public"],
        "id_token_signing_alg_values_supported": ["RS256"],
        "token_endpoint_auth_methods_supported": ["client_secret_basic"],
        "code_challenge_methods_supported": ["S256"],
        "scopes_supported": ["openid", "profile", "email"],
    }))
    .into_response()
}

async fn jwks(State(state): Shared) -> Response {
    if state.lock().unwrap().huge_jwks {
        return "x".repeat(2 * 1024 * 1024).into_response();
    }
    let published = state.lock().unwrap().published.clone();
    let keys = published
        .into_iter()
        .map(|index| signing_key(index).as_verification_key())
        .collect();
    Json(CoreJsonWebKeySet::new(keys)).into_response()
}

#[derive(Deserialize)]
struct TokenRequest {
    grant_type: String,
    code: String,
    redirect_uri: String,
    code_verifier: String,
}

async fn token(
    State(state): Shared,
    headers: HeaderMap,
    Form(form): Form<TokenRequest>,
) -> Response {
    // client_secret_basic: "Basic base64(client_id:client_secret)".
    let expected = format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(format!("{CLIENT_ID}:{CLIENT_SECRET}"))
    );
    if headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        != Some(&expected)
    {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "invalid_client" })),
        )
            .into_response();
    }
    let mut state = state.lock().unwrap();
    let invalid_grant = || {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid_grant" })),
        )
            .into_response()
    };
    if form.grant_type != "authorization_code" {
        return invalid_grant();
    }
    // A code works once.
    let Some(grant) = state.grants.remove(&form.code) else {
        return invalid_grant();
    };
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(form.code_verifier.as_bytes()));
    if challenge != grant.challenge || form.redirect_uri != grant.redirect_uri {
        return invalid_grant();
    }
    let id_token = id_token(&state.issuer, state.signing, &grant);
    Json(json!({
        "access_token": Uuid::now_v7().to_string(),
        "token_type": "Bearer",
        "expires_in": 300,
        "id_token": id_token,
    }))
    .into_response()
}

/// The ID token for a grant, bent as the test asked.
fn id_token(provider_issuer: &str, signing: usize, grant: &Grant) -> String {
    let now = chrono::Utc::now();
    let (issued, expires) = if grant.tweak.expired {
        (
            now - chrono::Duration::hours(2),
            now - chrono::Duration::hours(1),
        )
    } else {
        (now, now + chrono::Duration::minutes(5))
    };
    let tweak = &grant.tweak;
    let mut standard = StandardClaims::new(SubjectIdentifier::new(grant.subject.clone()));
    if let Some(email) = &tweak.email {
        standard = standard.set_email(Some(EndUserEmail::new(email.clone())));
    }
    if let Some(username) = &tweak.username {
        standard = standard.set_preferred_username(Some(EndUserUsername::new(username.clone())));
    }
    if let Some(name) = &tweak.name {
        let mut localized = openidconnect::LocalizedClaim::new();
        localized.insert(None, EndUserName::new(name.clone()));
        standard = standard.set_name(Some(localized));
    }
    let audiences = tweak
        .audiences
        .clone()
        .unwrap_or_else(|| vec![CLIENT_ID.to_owned()]);
    let claims = CoreIdTokenClaims::new(
        IssuerUrl::new(
            tweak
                .issuer
                .clone()
                .unwrap_or_else(|| provider_issuer.to_owned()),
        )
        .unwrap(),
        audiences.into_iter().map(Audience::new).collect(),
        expires,
        issued,
        standard,
        EmptyAdditionalClaims {},
    )
    .set_nonce(Some(Nonce::new(
        tweak.nonce.clone().unwrap_or_else(|| grant.nonce.clone()),
    )))
    .set_authorized_party(tweak.azp.clone().map(ClientId::new))
    .set_auth_time(match tweak.auth_time {
        AuthTime::Now => Some(now),
        AuthTime::Ago(seconds) => Some(now - chrono::Duration::seconds(seconds)),
        AuthTime::Missing => None,
    });
    match tweak.alg {
        Alg::Rs256 => CoreIdToken::new(
            claims,
            &signing_key(signing),
            CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256,
            None,
            None,
        )
        .unwrap()
        .to_string(),
        Alg::Hs256 => CoreIdToken::new(
            claims,
            &CoreHmacKey::new(CLIENT_SECRET.as_bytes()),
            CoreJwsSigningAlgorithm::HmacSha256,
            None,
            None,
        )
        .unwrap()
        .to_string(),
        Alg::None => format!(
            "{}.{}.",
            URL_SAFE_NO_PAD.encode(br#"{"alg":"none","typ":"JWT"}"#),
            URL_SAFE_NO_PAD.encode(serde_json::to_vec(&claims).unwrap())
        ),
    }
}

// --- The browser's side -------------------------------------------------------

/// The authorization request the app sent the browser to.
struct Authorization {
    url: Url,
    /// The flow cookie the answer set.
    flow_cookie: String,
}

impl Authorization {
    fn param(&self, name: &str) -> String {
        self.url
            .query_pairs()
            .find(|(key, _)| key == name)
            .map_or_else(String::new, |(_, value)| value.into_owned())
    }
}

fn cookie_value(reply: &Reply, name: &str) -> Option<String> {
    reply
        .headers
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|v| v.starts_with(&format!("{name}=")))
        .and_then(|v| v.split(';').next())
        .and_then(|pair| pair.split_once('='))
        .map(|(_, value)| value.to_owned())
}

/// Reads the answer of a start (`/auth/oidc/start` or `/me/oidc/link`).
fn authorization(reply: &Reply, provider: &Provider) -> Authorization {
    reply.assert(StatusCode::OK);
    let url = Url::parse(reply.json["authorization_url"].as_str().unwrap()).unwrap();
    assert!(
        url.as_str()
            .starts_with(&format!("{}/authorize?", provider.url))
    );
    let set = reply
        .headers
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|v| v.starts_with(FLOW_COOKIE))
        .unwrap()
        .to_owned();
    assert!(set.contains("HttpOnly") && set.contains("SameSite=Lax") && set.contains("Secure"));
    assert!(set.contains("Max-Age=600"));
    Authorization {
        url,
        flow_cookie: cookie_value(reply, FLOW_COOKIE).unwrap(),
    }
}

async fn start_login(app: &Router, provider: &Provider) -> Authorization {
    let reply = call(Method::POST, "/api/v1/auth/oidc/start")
        .send(app)
        .await;
    authorization(&reply, provider)
}

async fn start_link(app: &Router, provider: &Provider, session: &str) -> Authorization {
    let reply = call(Method::POST, "/api/v1/me/oidc/link")
        .token(session)
        .json(&json!({}))
        .send(app)
        .await;
    authorization(&reply, provider)
}

/// The provider's redirect back, as the browser follows it: a cross-site
/// top-level navigation with the flow cookie (and the session cookie, if any).
async fn callback(
    app: &Router,
    query: &str,
    flow_cookie: Option<&str>,
    session: Option<&str>,
) -> Reply {
    let mut request = call(Method::GET, &format!("/api/v1/auth/oidc/callback?{query}"))
        .header("sec-fetch-site", "cross-site")
        .header("sec-fetch-mode", "navigate");
    if let Some(flow) = flow_cookie {
        request = request.header("cookie", &format!("{FLOW_COOKIE}={flow}"));
    }
    if let Some(token) = session {
        request = request.token(token);
    }
    request.send(app).await
}

fn query(code: &str, state: &str) -> String {
    let mut url = Url::parse("https://x.invalid/").unwrap();
    url.query_pairs_mut()
        .append_pair("code", code)
        .append_pair("state", state);
    url.query().unwrap().to_owned()
}

/// Start, sign in at the provider as `subject`, come back.
async fn sign_in_as(
    app: &Router,
    provider: &Provider,
    subject: &str,
    tweak: Tweak,
    session: Option<&str>,
) -> Reply {
    let auth = start_login(app, provider).await;
    let code = provider.authorize(&auth, subject, tweak);
    callback(
        app,
        &query(&code, &auth.param("state")),
        Some(&auth.flow_cookie),
        session,
    )
    .await
}

/// Links `subject` to the session's account (step-up must be fresh).
async fn link_as(app: &Router, provider: &Provider, session: &str, subject: &str) -> Reply {
    let auth = start_link(app, provider, session).await;
    let code = provider.authorize(&auth, subject, Tweak::default());
    callback(
        app,
        &query(&code, &auth.param("state")),
        Some(&auth.flow_cookie),
        Some(session),
    )
    .await
}

#[track_caller]
fn assert_redirect(reply: &Reply, path: &str) {
    reply.assert(StatusCode::SEE_OTHER);
    assert_eq!(
        reply
            .headers
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
        format!("{PUBLIC_URL}{path}")
    );
    assert_eq!(
        reply.headers.get(header::CACHE_CONTROL).unwrap(),
        "no-store"
    );
    // The flow cookie is always removed.
    assert_eq!(cookie_value(reply, FLOW_COOKIE).as_deref(), Some(""));
}

fn oidc_config(provider: &Provider) -> gefuel::config::Config {
    config_with(&[
        ("OIDC_ISSUER", &provider.url),
        ("OIDC_CLIENT_ID", CLIENT_ID),
        ("OIDC_CLIENT_SECRET", CLIENT_SECRET),
        ("OIDC_NAME", "Test ID"),
    ])
}

/// For tests that start more flows than the rate limit allows per minute:
/// the test moves the limiters' clock.
async fn setup_with_clock(pool: &PgPool) -> (Router, Provider, LimiterClock) {
    let provider = Provider::start().await;
    let clock = LimiterClock::manual();
    let app = router(common::state(oidc_config(&provider), pool.clone(), &clock));
    (app, provider, clock)
}

async fn setup(pool: &PgPool) -> (Router, Provider) {
    let provider = Provider::start().await;
    let app = app_with(oidc_config(&provider), pool.clone());
    (app, provider)
}

async fn sessions_of(pool: &PgPool, user: Uuid) -> Vec<(String, String)> {
    sqlx::query_as("SELECT state, auth_method FROM sessions WHERE user_id = $1 ORDER BY created_at")
        .bind(user)
        .fetch_all(pool)
        .await
        .unwrap()
}

/// Turns TOTP on for the session's user.
async fn enrol_totp(app: &Router, token: &str) {
    let reply = call(Method::POST, "/api/v1/me/totp/setup")
        .token(token)
        .send(app)
        .await;
    reply.assert(StatusCode::OK);
    let secret = totp_rs::Secret::try_from_base32(reply.json["secret"].as_str().unwrap())
        .unwrap()
        .as_bytes()
        .to_vec();
    call(Method::POST, "/api/v1/me/totp/confirm")
        .token(token)
        .json(&json!({ "code": code_for_step(&secret, step_of(now_unix())) }))
        .send(app)
        .await
        .assert(StatusCode::OK);
}

/// Makes the session's step-up older than 10 minutes.
async fn age_step_up(pool: &PgPool) {
    sqlx::query("UPDATE sessions SET authenticated_at = now() - interval '11 minutes'")
        .execute(pool)
        .await
        .unwrap();
}

// --- Tests ------------------------------------------------------------------

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn without_the_settings_single_sign_on_is_off(pool: PgPool) {
    let app = app_with(config(), pool);
    let instance = common::get(&app, "/api/v1/instance").await;
    assert_eq!(instance.json["oidc_enabled"], json!(false));
    assert_eq!(instance.json["oidc_name"], Value::Null);
    call(Method::POST, "/api/v1/auth/oidc/start")
        .send(&app)
        .await
        .assert(StatusCode::NOT_FOUND);
    callback(&app, "code=x&state=y", Some("z"), None)
        .await
        .assert(StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_whole_flow_signs_in_without_totp_and_rotates_the_session(pool: PgPool) {
    let (app, provider) = setup(&pool).await;
    let instance = common::get(&app, "/api/v1/instance").await;
    assert_eq!(instance.json["oidc_enabled"], json!(true));
    assert_eq!(instance.json["oidc_name"], json!("Test ID"));
    // Discovery on first use, not at startup.
    assert_eq!(provider.discoveries(), 0);

    let user = create_user(&pool, "dana", PASSWORD, NewUser::default()).await;
    let session = login(&app, "dana", PASSWORD).await;
    enrol_totp(&app, &session).await;
    assert_redirect(
        &link_as(&app, &provider, &session, "subject-dana").await,
        "/settings?oidc=linked",
    );

    // A session already in the browser (here a password step waiting for its
    // TOTP code) does not carry over.
    let planted = try_login(&app, "dana", PASSWORD, common::CLIENT).await;
    planted.assert(StatusCode::ACCEPTED);
    let planted = planted.token().unwrap();
    let reply = sign_in_as(
        &app,
        &provider,
        "subject-dana",
        Tweak::default(),
        Some(&planted),
    )
    .await;
    assert_redirect(&reply, "/");
    let token = reply.token().unwrap();
    assert_ne!(token, "");
    // No TOTP step: the session is active at once.
    let me = get_as("/api/v1/me", &token).send(&app).await;
    me.assert(StatusCode::OK);
    assert_eq!(me.json["username"], json!("dana"));
    assert_eq!(
        get_as("/api/v1/me/sessions", &token).send(&app).await.json[0]["auth_method"],
        json!("oidc")
    );
    assert_eq!(
        sessions_of(&pool, user).await,
        [
            ("active".to_owned(), "password".to_owned()),
            ("active".to_owned(), "oidc".to_owned())
        ]
    );
    let detail: Value = sqlx::query_scalar(
        "SELECT detail FROM audit_log WHERE action = 'login_succeeded' ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(detail, json!({ "method": "oidc" }));
    let last_login: Option<time::OffsetDateTime> =
        sqlx::query_scalar("SELECT last_login_at FROM auth_identities WHERE user_id = $1")
            .bind(user)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(last_login.is_some());
    // A fresh sign-in through the provider counts as step-up.
    call(Method::POST, "/api/v1/me/oidc/link")
        .token(&token)
        .json(&json!({}))
        .send(&app)
        .await
        .assert(StatusCode::OK);
    // The discovery document is cached.
    assert_eq!(provider.discoveries(), 1);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_identity_never_signs_in_by_email(pool: PgPool) {
    let (app, provider) = setup(&pool).await;
    let user = create_user(&pool, "erin", PASSWORD, NewUser::default()).await;
    sqlx::query("UPDATE users SET email = 'erin@example.org' WHERE id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    // The provider vouches for the same email (and the subject is the username):
    // still nobody's identity.
    let tweak = Tweak {
        email: Some("erin@example.org".to_owned()),
        ..Tweak::default()
    };
    let reply = sign_in_as(&app, &provider, "erin", tweak, None).await;
    assert_redirect(&reply, "/login?oidc_error=not_linked");
    assert!(reply.token().is_none());
    assert_eq!(sessions_of(&pool, user).await, []);
    assert!(
        audit_actions(&pool)
            .await
            .contains(&"oidc_login_failed".to_owned())
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_state_must_belong_to_this_browser_and_works_once(pool: PgPool) {
    let (app, provider) = setup(&pool).await;
    let user = create_user(&pool, "finn", PASSWORD, NewUser::default()).await;
    let session = login(&app, "finn", PASSWORD).await;
    assert_redirect(
        &link_as(&app, &provider, &session, "subject-finn").await,
        "/settings?oidc=linked",
    );

    let auth = start_login(&app, &provider).await;
    let code = provider.authorize(&auth, "subject-finn", Tweak::default());
    let state = auth.param("state");
    // A wrong state.
    let reply = callback(
        &app,
        &query(&code, "not-the-state"),
        Some(&auth.flow_cookie),
        None,
    )
    .await;
    assert_redirect(&reply, "/login?oidc_error=invalid_state");
    // No flow cookie (a callback link sent to someone else's browser).
    let reply = callback(&app, &query(&code, &state), None, None).await;
    assert_redirect(&reply, "/login?oidc_error=invalid_state");
    // The flow cookie of another browser.
    let other = start_login(&app, &provider).await;
    let reply = callback(&app, &query(&code, &state), Some(&other.flow_cookie), None).await;
    assert_redirect(&reply, "/login?oidc_error=invalid_state");
    // None of these used the flow up: the right browser still signs in.
    let reply = callback(&app, &query(&code, &state), Some(&auth.flow_cookie), None).await;
    assert_redirect(&reply, "/");
    // Once.
    let replay = callback(&app, &query(&code, &state), Some(&auth.flow_cookie), None).await;
    assert_redirect(&replay, "/login?oidc_error=invalid_state");
    assert!(replay.token().is_none());
    // An error from the provider (the person cancelled).
    let auth = start_login(&app, &provider).await;
    let reply = callback(
        &app,
        &format!("error=access_denied&state={}", auth.param("state")),
        Some(&auth.flow_cookie),
        None,
    )
    .await;
    assert_redirect(&reply, "/login?oidc_error=denied");
    // Nothing to sign in with at all.
    let reply = callback(&app, "", None, None).await;
    assert_redirect(&reply, "/login?oidc_error=invalid_state");
    assert_eq!(sessions_of(&pool, user).await.len(), 2);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_id_token_is_checked(pool: PgPool) {
    let (app, provider, clock) = setup_with_clock(&pool).await;
    let user = create_user(&pool, "gail", PASSWORD, NewUser::default()).await;
    let session = login(&app, "gail", PASSWORD).await;
    assert_redirect(
        &link_as(&app, &provider, &session, "subject-gail").await,
        "/settings?oidc=linked",
    );
    let sessions_before = sessions_of(&pool, user).await.len();
    for (case, tweak) in [
        (
            "wrong nonce",
            Tweak {
                nonce: Some("a-nonce-from-another-login".to_owned()),
                ..Tweak::default()
            },
        ),
        (
            "expired",
            Tweak {
                expired: true,
                ..Tweak::default()
            },
        ),
        (
            "wrong audience",
            Tweak {
                audiences: Some(vec!["another-client".to_owned()]),
                ..Tweak::default()
            },
        ),
        (
            "another audience next to ours",
            Tweak {
                audiences: Some(vec![CLIENT_ID.to_owned(), "another-client".to_owned()]),
                azp: Some(CLIENT_ID.to_owned()),
                ..Tweak::default()
            },
        ),
        (
            "wrong authorized party",
            Tweak {
                azp: Some("another-client".to_owned()),
                ..Tweak::default()
            },
        ),
        (
            "wrong issuer claim",
            Tweak {
                issuer: Some("https://id.example.org".to_owned()),
                ..Tweak::default()
            },
        ),
        (
            "not signed (alg none)",
            Tweak {
                alg: Alg::None,
                ..Tweak::default()
            },
        ),
        (
            "signed with the client secret (HS256)",
            Tweak {
                alg: Alg::Hs256,
                ..Tweak::default()
            },
        ),
    ] {
        clock.advance(std::time::Duration::from_secs(10));
        let reply = sign_in_as(&app, &provider, "subject-gail", tweak, None).await;
        assert_eq!(
            reply
                .headers
                .get(header::LOCATION)
                .unwrap()
                .to_str()
                .unwrap(),
            format!("{PUBLIC_URL}/login?oidc_error=failed"),
            "{case}"
        );
        assert!(reply.token().is_none(), "{case}");
    }
    // A wrong PKCE verifier: the provider refuses the code.
    let auth = start_login(&app, &provider).await;
    let code = provider.authorize(&auth, "subject-gail", Tweak::default());
    provider
        .state
        .lock()
        .unwrap()
        .grants
        .get_mut(&code)
        .unwrap()
        .challenge = "not-the-challenge".to_owned();
    let reply = callback(
        &app,
        &query(&code, &auth.param("state")),
        Some(&auth.flow_cookie),
        None,
    )
    .await;
    assert_redirect(&reply, "/login?oidc_error=failed");
    // A token signed with a key the provider never published.
    {
        let mut state = provider.state.lock().unwrap();
        state.signing = 1;
        state.published = vec![0];
    }
    let reply = sign_in_as(&app, &provider, "subject-gail", Tweak::default(), None).await;
    assert_redirect(&reply, "/login?oidc_error=failed");
    assert_eq!(sessions_of(&pool, user).await.len(), sessions_before);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn rotated_keys_are_fetched_again(pool: PgPool) {
    let (app, provider) = setup(&pool).await;
    create_user(&pool, "hana", PASSWORD, NewUser::default()).await;
    let session = login(&app, "hana", PASSWORD).await;
    assert_redirect(
        &link_as(&app, &provider, &session, "subject-hana").await,
        "/settings?oidc=linked",
    );
    assert_eq!(provider.discoveries(), 1);
    // The provider moves to a new key (the old one is gone from its JWKS).
    {
        let mut state = provider.state.lock().unwrap();
        state.signing = 1;
        state.published = vec![1];
    }
    let reply = sign_in_as(&app, &provider, "subject-hana", Tweak::default(), None).await;
    assert_redirect(&reply, "/");
    assert_eq!(provider.discoveries(), 2);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn password_login_works_while_the_provider_is_down(pool: PgPool) {
    let (app, provider) = setup(&pool).await;
    create_user(&pool, "ivan", PASSWORD, NewUser::default()).await;
    provider.set_up(false);
    let reply = call(Method::POST, "/api/v1/auth/oidc/start")
        .send(&app)
        .await;
    reply.assert(StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(reply.code(), "oidc_unavailable");
    login(&app, "ivan", PASSWORD).await;
    // The failure is remembered for a moment: the next start does not wait
    // for the provider again (that it is tried again later has a unit test).
    provider.set_up(true);
    let reply = call(Method::POST, "/api/v1/auth/oidc/start")
        .send(&app)
        .await;
    assert_eq!(reply.code(), "oidc_unavailable");
    assert_eq!(provider.discoveries(), 0);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn linking_needs_the_step_up_and_a_fresh_session(pool: PgPool) {
    let (app, provider) = setup(&pool).await;
    let user = create_user(&pool, "jo", PASSWORD, NewUser::default()).await;
    let session = login(&app, "jo", PASSWORD).await;
    age_step_up(&pool).await;
    let reply = call(Method::POST, "/api/v1/me/oidc/link")
        .token(&session)
        .json(&json!({}))
        .send(&app)
        .await;
    reply.assert(StatusCode::FORBIDDEN);
    assert_eq!(reply.code(), "reauthentication_required");
    call(Method::POST, "/api/v1/me/reauthenticate")
        .token(&session)
        .json(&json!({ "password": PASSWORD }))
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);

    let auth = start_link(&app, &provider, &session).await;
    let code = provider.authorize(&auth, "subject-jo", Tweak::default());
    let reply = callback(
        &app,
        &query(&code, &auth.param("state")),
        Some(&auth.flow_cookie),
        Some(&session),
    )
    .await;
    assert_redirect(&reply, "/settings?oidc=linked");
    // A new session ID; the old one is gone.
    let fresh = reply.token().unwrap();
    assert_ne!(fresh, session);
    get_as("/api/v1/me", &session)
        .send(&app)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    let status = get_as("/api/v1/me/oidc", &fresh).send(&app).await;
    status.assert(StatusCode::OK);
    assert_eq!(status.json["enabled"], json!(true));
    assert_eq!(status.json["provider_name"], json!("Test ID"));
    assert_eq!(status.json["has_password"], json!(true));
    assert_eq!(status.json["identities"][0]["issuer"], json!(provider.url));
    // The password session stays a password session.
    assert_eq!(
        sessions_of(&pool, user).await,
        [("active".to_owned(), "password".to_owned())]
    );
    assert!(
        audit_actions(&pool)
            .await
            .contains(&"oidc_linked".to_owned())
    );

    // The setup wizard returns to itself.
    let reply = call(Method::POST, "/api/v1/me/oidc/link")
        .token(&fresh)
        .json(&json!({ "return_to": "setup" }))
        .send(&app)
        .await;
    let auth = authorization(&reply, &provider);
    let code = provider.authorize(&auth, "subject-jo", Tweak::default());
    let reply = callback(
        &app,
        &query(&code, &auth.param("state")),
        Some(&auth.flow_cookie),
        Some(&fresh),
    )
    .await;
    assert_redirect(&reply, "/setup?oidc=linked");
    // The same identity again: nothing changes, the session stays.
    assert!(reply.token().is_none());
    // Anything else is refused.
    call(Method::POST, "/api/v1/me/oidc/link")
        .token(&fresh)
        .json(&json!({ "return_to": "https://evil.example.org" }))
        .send(&app)
        .await
        .assert(StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn linking_refuses_someone_elses_identity_and_an_ended_session(pool: PgPool) {
    let (app, provider) = setup(&pool).await;
    create_user(&pool, "kim", PASSWORD, NewUser::default()).await;
    create_user(&pool, "lou", PASSWORD, NewUser::default()).await;
    let kim = login(&app, "kim", PASSWORD).await;
    assert_redirect(
        &link_as(&app, &provider, &kim, "subject-kim").await,
        "/settings?oidc=linked",
    );
    let lou = login(&app, "lou", PASSWORD).await;
    let reply = link_as(&app, &provider, &lou, "subject-kim").await;
    assert_redirect(&reply, "/settings?oidc_error=already_linked");
    assert!(reply.token().is_none());
    // Lou's session is untouched.
    get_as("/api/v1/me", &lou)
        .send(&app)
        .await
        .assert(StatusCode::OK);

    // The session that started linking signed out before the provider answered.
    let auth = start_link(&app, &provider, &lou).await;
    call(Method::POST, "/api/v1/auth/logout")
        .token(&lou)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    let code = provider.authorize(&auth, "subject-lou", Tweak::default());
    let reply = callback(
        &app,
        &query(&code, &auth.param("state")),
        Some(&auth.flow_cookie),
        None,
    )
    .await;
    assert_redirect(&reply, "/settings?oidc_error=signed_out");
    let linked: i64 =
        sqlx::query_scalar("SELECT count(*) FROM auth_identities WHERE subject = 'subject-lou'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(linked, 0);
}

/// Signs "max" in and links an identity that is not theirs. Returns the new session.
async fn link_intruder(app: &Router, provider: &Provider) -> String {
    let session = login(app, "max", PASSWORD).await;
    let reply = link_as(app, provider, &session, "intruder").await;
    assert_redirect(&reply, "/settings?oidc=linked");
    reply.token().unwrap()
}

/// Whoever linked their own identity to someone's account is out after a password reset by an admin.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_reset_by_an_admin_removes_linked_identities(pool: PgPool) {
    let (app, provider) = setup(&pool).await;
    let user = create_user(&pool, "max", PASSWORD, NewUser::default()).await;
    let admin = NewUser {
        admin: true,
        ..NewUser::default()
    };
    create_user(&pool, "root", PASSWORD, admin).await;
    let root = login(&app, "root", PASSWORD).await;
    link_intruder(&app, &provider).await;
    let path = format!("/api/v1/admin/users/{user}/password-reset");
    let reset = call(Method::POST, &path).token(&root).send(&app).await;
    reset.assert(StatusCode::OK);
    let reply = sign_in_as(&app, &provider, "intruder", Tweak::default(), None).await;
    assert_redirect(&reply, "/login?oidc_error=not_linked");
}

/// The same on the host. Where password login is limited to admins, the identity is the only way in
/// for everyone else, and stays.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_reset_on_the_host_removes_linked_identities(pool: PgPool) {
    use gefuel::{admin_cli::reset_password, auth::password::Hasher};
    let (app, provider) = setup(&pool).await;
    create_user(&pool, "max", PASSWORD, NewUser::default()).await;
    link_intruder(&app, &provider).await;
    for (mode, removed) in [("break_glass", 0), ("all", 1)] {
        sqlx::query("UPDATE instance_settings SET password_login = $1")
            .bind(mode)
            .execute(&pool)
            .await
            .unwrap();
        let reset = reset_password(&pool, &Hasher::default(), "max", None).await;
        assert_eq!(reset.unwrap().identities_removed, removed, "{mode}");
        let reply = sign_in_as(&app, &provider, "intruder", Tweak::default(), None).await;
        assert_eq!(reply.token().is_some(), removed == 0, "{mode}");
    }
}

/// Unlinking ends the sessions that began at the provider; one's own stays, whatever it began with.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn unlinking_ends_the_sessions_of_the_identity(pool: PgPool) {
    let (app, provider) = setup(&pool).await;
    create_user(&pool, "max", PASSWORD, NewUser::default()).await;
    let own = link_intruder(&app, &provider).await;
    let reply = sign_in_as(&app, &provider, "intruder", Tweak::default(), None).await;
    let theirs = reply.token().unwrap();
    let phone = login(&app, "max", PASSWORD).await;
    let id = get_as("/api/v1/me/oidc", &own).send(&app).await.json["identities"][0]["id"].clone();
    let path = format!("/api/v1/me/oidc/{}", id.as_str().unwrap());
    let unlink = call(Method::DELETE, &path).token(&own).send(&app).await;
    unlink.assert(StatusCode::NO_CONTENT);
    for (session, status) in [
        (&own, StatusCode::OK),
        (&phone, StatusCode::OK),
        (&theirs, StatusCode::UNAUTHORIZED),
    ] {
        let me = get_as("/api/v1/me", session).send(&app).await;
        me.assert(status);
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_last_way_in_cannot_be_unlinked(pool: PgPool) {
    let (app, provider) = setup(&pool).await;
    let user = create_user(&pool, "max", PASSWORD, NewUser::default()).await;
    let session = login(&app, "max", PASSWORD).await;
    let reply = link_as(&app, &provider, &session, "subject-max").await;
    let session = reply.token().unwrap();
    let id = get_as("/api/v1/me/oidc", &session).send(&app).await.json["identities"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // Without a password, single sign-on is the only way in.
    sqlx::query("UPDATE users SET password_hash = NULL WHERE id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    let reply = call(Method::DELETE, &format!("/api/v1/me/oidc/{id}"))
        .token(&session)
        .send(&app)
        .await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "last_sign_in_method");
    // Someone else's or an unknown ID: not found.
    call(
        Method::DELETE,
        &format!("/api/v1/me/oidc/{}", Uuid::now_v7()),
    )
    .token(&session)
    .send(&app)
    .await
    .assert(StatusCode::NOT_FOUND);
    // With a password it can go (after the step-up).
    let hash = gefuel::auth::password::Hasher::default()
        .hash(PASSWORD)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
        .bind(user)
        .bind(hash)
        .execute(&pool)
        .await
        .unwrap();
    age_step_up(&pool).await;
    let reply = call(Method::DELETE, &format!("/api/v1/me/oidc/{id}"))
        .token(&session)
        .send(&app)
        .await;
    assert_eq!(reply.code(), "reauthentication_required");
    sqlx::query("UPDATE sessions SET authenticated_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    call(Method::DELETE, &format!("/api/v1/me/oidc/{id}"))
        .token(&session)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    assert!(
        audit_actions(&pool)
            .await
            .contains(&"oidc_unlinked".to_owned())
    );
    // The identity signs nobody in any more.
    let reply = sign_in_as(&app, &provider, "subject-max", Tweak::default(), None).await;
    assert_redirect(&reply, "/login?oidc_error=not_linked");
}

async fn set_password_login(app: &Router, token: &str, mode: &str) -> Reply {
    call(Method::PUT, "/api/v1/admin/instance/password-login")
        .token(token)
        .json(&json!({ "password_login": mode }))
        .send(app)
        .await
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn break_glass_limits_the_password_form_to_admins(pool: PgPool) {
    let (app, provider) = setup(&pool).await;
    let admin = create_user(
        &pool,
        "root",
        PASSWORD,
        NewUser {
            admin: true,
            ..NewUser::default()
        },
    )
    .await;
    create_user(&pool, "nora", PASSWORD, NewUser::default()).await;
    let nora = login(&app, "nora", PASSWORD).await;
    let linked = link_as(&app, &provider, &nora, "subject-nora").await;
    assert_redirect(&linked, "/settings?oidc=linked");
    // Linking replaced the session.
    let nora = linked.token().unwrap();
    let root = login(&app, "root", PASSWORD).await;

    // Admins only, with the step-up.
    set_password_login(&app, &nora, "break_glass")
        .await
        .assert(StatusCode::FORBIDDEN);
    age_step_up(&pool).await;
    let reply = set_password_login(&app, &root, "break_glass").await;
    assert_eq!(reply.code(), "reauthentication_required");
    sqlx::query("UPDATE sessions SET authenticated_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    set_password_login(&app, &root, "anything")
        .await
        .assert(StatusCode::UNPROCESSABLE_ENTITY);
    let reply = set_password_login(&app, &root, "break_glass").await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["password_login"], json!("break_glass"));
    assert_eq!(
        common::get(&app, "/api/v1/instance").await.json["password_login"],
        json!("break_glass")
    );

    // Nora's password is right, but the password form is for admins now
    // (a wrong password still gets the usual answer).
    let reply = try_login(&app, "nora", PASSWORD, common::CLIENT).await;
    reply.assert(StatusCode::FORBIDDEN);
    assert_eq!(reply.code(), "password_login_disabled");
    assert!(reply.token().is_none());
    let reply = try_login(&app, "nora", "a wrong password", common::CLIENT).await;
    assert_eq!(reply.code(), "invalid_credentials");
    // Single sign-on works, and the admin keeps the password form.
    assert_redirect(
        &sign_in_as(&app, &provider, "subject-nora", Tweak::default(), None).await,
        "/",
    );
    login(&app, "root", PASSWORD).await;

    // No admin with a password left: break-glass would lock everyone out
    // while the provider is down, so it is refused.
    set_password_login(&app, &root, "all")
        .await
        .assert(StatusCode::OK);
    sqlx::query("UPDATE users SET password_hash = NULL WHERE id = $1")
        .bind(admin)
        .execute(&pool)
        .await
        .unwrap();
    let reply = set_password_login(&app, &root, "break_glass").await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "no_break_glass_admin");
    let changes: Vec<Value> = sqlx::query_scalar(
        "SELECT detail FROM audit_log WHERE action = 'password_login_changed' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        changes,
        [
            json!({ "to": "break_glass", "via": "admin" }),
            json!({ "to": "all", "via": "admin" })
        ]
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn break_glass_needs_single_sign_on(pool: PgPool) {
    // Without single sign-on configured, break-glass cannot be switched on, and
    // a stored break-glass mode is not in force (nobody is locked out).
    let app = app_with(config(), pool.clone());
    create_user(
        &pool,
        "root",
        PASSWORD,
        NewUser {
            admin: true,
            ..NewUser::default()
        },
    )
    .await;
    create_user(&pool, "olga", PASSWORD, NewUser::default()).await;
    let root = login(&app, "root", PASSWORD).await;
    let reply = set_password_login(&app, &root, "break_glass").await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "oidc_not_configured");
    sqlx::query("UPDATE instance_settings SET password_login = 'break_glass'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        common::get(&app, "/api/v1/instance").await.json["password_login"],
        json!("all")
    );
    login(&app, "olga", PASSWORD).await;
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_command_line_opens_password_login_again(pool: PgPool) {
    let (app, _provider) = setup(&pool).await;
    create_user(&pool, "pia", PASSWORD, NewUser::default()).await;
    sqlx::query("UPDATE instance_settings SET password_login = 'break_glass'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        try_login(&app, "pia", PASSWORD, common::CLIENT)
            .await
            .code(),
        "password_login_disabled"
    );

    let mut out = Vec::new();
    admin_cli::run(
        &pool,
        &admin_cli::Command::parse(&["enable-password-login".to_owned()]).unwrap(),
        &mut "".as_bytes(),
        &mut out,
    )
    .await
    .unwrap();
    assert!(
        String::from_utf8(out)
            .unwrap()
            .contains("open to everyone again")
    );
    login(&app, "pia", PASSWORD).await;
    let detail: Value =
        sqlx::query_scalar("SELECT detail FROM audit_log WHERE action = 'password_login_changed'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(detail, json!({ "to": "all", "via": "cli" }));
    // Again: nothing to do.
    assert!(!admin_cli::enable_password_login(&pool).await.unwrap());
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn starting_needs_a_same_origin_request(pool: PgPool) {
    let (app, _provider) = setup(&pool).await;
    // Another site cannot start a sign-in in the user's browser.
    let reply = call(Method::POST, "/api/v1/auth/oidc/start")
        .no_fetch_metadata()
        .header("sec-fetch-site", "cross-site")
        .send(&app)
        .await;
    reply.assert(StatusCode::FORBIDDEN);
    assert_eq!(reply.code(), "cross_site");
    assert!(cookie_value(&reply, FLOW_COOKIE).is_none());
    // The session cookie name is untouched by the flow.
    assert_ne!(COOKIE, FLOW_COOKIE);
}

/// The step-up time of the user's newest session.
async fn authenticated_at(pool: &PgPool, user: Uuid) -> time::OffsetDateTime {
    sqlx::query_scalar(
        "SELECT authenticated_at FROM sessions WHERE user_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(user)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn has_step_up(app: &Router, token: &str) -> bool {
    // Starting a link needs the step-up (and changes nothing by itself).
    let reply = call(Method::POST, "/api/v1/me/oidc/link")
        .token(token)
        .json(&json!({}))
        .send(app)
        .await;
    match reply.status {
        StatusCode::OK => true,
        StatusCode::FORBIDDEN => {
            assert_eq!(reply.code(), "reauthentication_required");
            false
        }
        other => panic!("unexpected {other}"),
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn only_a_new_sign_in_at_the_provider_is_a_step_up(pool: PgPool) {
    let (app, provider, clock) = setup_with_clock(&pool).await;
    let user = create_user(&pool, "quinn", PASSWORD, NewUser::default()).await;
    let session = login(&app, "quinn", PASSWORD).await;

    // Linking asks the provider for a new sign-in.
    let auth = start_link(&app, &provider, &session).await;
    assert_eq!(auth.param("prompt"), "login");
    assert_eq!(auth.param("max_age"), "0");
    // A silent sign-in (an old session at the provider) or none at all: refused.
    for auth_time in [AuthTime::Ago(600), AuthTime::Missing] {
        let auth = start_link(&app, &provider, &session).await;
        let code = provider.authorize(
            &auth,
            "subject-quinn",
            Tweak {
                auth_time,
                ..Tweak::default()
            },
        );
        let reply = callback(
            &app,
            &query(&code, &auth.param("state")),
            Some(&auth.flow_cookie),
            Some(&session),
        )
        .await;
        assert_redirect(&reply, "/settings?oidc_error=failed");
    }
    // A plain sign-in does not ask for one.
    assert_eq!(start_login(&app, &provider).await.param("prompt"), "");

    // Linking keeps the session's step-up time (it is no step-up itself).
    let before = authenticated_at(&pool, user).await;
    let linked = link_as(&app, &provider, &session, "subject-quinn").await;
    assert_redirect(&linked, "/settings?oidc=linked");
    let session = linked.token().unwrap();
    assert_eq!(authenticated_at(&pool, user).await, before);
    // Linking the same identity again changes nothing: no new session, no audit.
    let again = link_as(&app, &provider, &session, "subject-quinn").await;
    assert_redirect(&again, "/settings?oidc=linked");
    assert!(again.token().is_none());
    get_as("/api/v1/me", &session)
        .send(&app)
        .await
        .assert(StatusCode::OK);
    let links: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_log WHERE action = 'oidc_linked'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(links, 1);

    // A sign-in through the provider is a step-up only with a fresh auth_time.
    clock.advance(std::time::Duration::from_secs(60));
    for (auth_time, step_up) in [
        (AuthTime::Now, true),
        (AuthTime::Ago(3600), false),
        (AuthTime::Missing, false),
    ] {
        let reply = sign_in_as(
            &app,
            &provider,
            "subject-quinn",
            Tweak {
                auth_time,
                ..Tweak::default()
            },
            None,
        )
        .await;
        assert_redirect(&reply, "/");
        assert_eq!(has_step_up(&app, &reply.token().unwrap()).await, step_up);
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_provider_can_stand_in_for_the_password_at_the_step_up(pool: PgPool) {
    let (app, provider) = setup(&pool).await;
    let user = create_user(&pool, "rosa", PASSWORD, NewUser::default()).await;
    create_user(&pool, "sam", PASSWORD, NewUser::default()).await;
    let session = login(&app, "rosa", PASSWORD).await;
    // Without a linked identity there is nothing to confirm with.
    let reply = call(Method::POST, "/api/v1/me/oidc/reauthenticate")
        .token(&session)
        .json(&json!({}))
        .send(&app)
        .await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "no_linked_identity");
    let session = link_as(&app, &provider, &session, "subject-rosa")
        .await
        .token()
        .unwrap();
    let sam = login(&app, "sam", PASSWORD).await;
    link_as(&app, &provider, &sam, "subject-sam").await;
    // Rosa has no password any more: single sign-on is her only way in.
    sqlx::query("UPDATE users SET password_hash = NULL WHERE id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    age_step_up(&pool).await;
    assert!(!has_step_up(&app, &session).await);

    let reauthenticate = |tweak: Tweak, subject: &'static str| {
        let (app, provider, session) = (app.clone(), provider.clone(), session.clone());
        async move {
            let reply = call(Method::POST, "/api/v1/me/oidc/reauthenticate")
                .token(&session)
                .json(&json!({ "return_to": "settings" }))
                .send(&app)
                .await;
            let auth = authorization(&reply, &provider);
            assert_eq!(auth.param("prompt"), "login");
            assert_eq!(auth.param("max_age"), "0");
            let code = provider.authorize(&auth, subject, tweak);
            callback(
                &app,
                &query(&code, &auth.param("state")),
                Some(&auth.flow_cookie),
                Some(&session),
            )
            .await
        }
    };
    // Someone else's identity, or a silent sign-in: no step-up.
    let reply = reauthenticate(Tweak::default(), "subject-sam").await;
    assert_redirect(&reply, "/settings?oidc_error=other_identity");
    let reply = reauthenticate(
        Tweak {
            auth_time: AuthTime::Ago(600),
            ..Tweak::default()
        },
        "subject-rosa",
    )
    .await;
    assert_redirect(&reply, "/settings?oidc_error=failed");
    assert!(!has_step_up(&app, &session).await);
    // Her own identity, signed in just now: step-up, same session.
    let reply = reauthenticate(Tweak::default(), "subject-rosa").await;
    assert_redirect(&reply, "/settings?oidc=reauthenticated");
    assert!(reply.token().is_none());
    assert!(has_step_up(&app, &session).await);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_answer_and_the_account_are_checked(pool: PgPool) {
    let (app, provider) = setup(&pool).await;
    let user = create_user(&pool, "tess", PASSWORD, NewUser::default()).await;
    let session = login(&app, "tess", PASSWORD).await;
    link_as(&app, &provider, &session, "subject-tess").await;

    // RFC 9207: an iss in the answer that is not the provider's.
    let auth = start_login(&app, &provider).await;
    let code = provider.authorize(&auth, "subject-tess", Tweak::default());
    let reply = callback(
        &app,
        &format!(
            "{}&iss=https%3A%2F%2Fid.example.org",
            query(&code, &auth.param("state"))
        ),
        Some(&auth.flow_cookie),
        None,
    )
    .await;
    assert_redirect(&reply, "/login?oidc_error=failed");
    // A provider that says it always sends iss must send it.
    provider.state.lock().unwrap().iss_parameter = true;
    let app = app_with(oidc_config(&provider), pool.clone());
    let reply = sign_in_as(&app, &provider, "subject-tess", Tweak::default(), None).await;
    assert_redirect(&reply, "/login?oidc_error=failed");
    let auth = start_login(&app, &provider).await;
    let code = provider.authorize(&auth, "subject-tess", Tweak::default());
    let iss = url_encode(&provider.url);
    let reply = callback(
        &app,
        &format!("{}&iss={iss}", query(&code, &auth.param("state"))),
        Some(&auth.flow_cookie),
        None,
    )
    .await;
    assert_redirect(&reply, "/");

    // A disabled user does not sign in (the same answer as an unknown identity).
    sqlx::query("UPDATE users SET disabled_at = now() WHERE id = $1")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
    let auth = start_login(&app, &provider).await;
    let code = provider.authorize(&auth, "subject-tess", Tweak::default());
    let reply = callback(
        &app,
        &format!("{}&iss={iss}", query(&code, &auth.param("state"))),
        Some(&auth.flow_cookie),
        None,
    )
    .await;
    assert_redirect(&reply, "/login?oidc_error=not_linked");
    assert!(reply.token().is_none());
}

fn url_encode(value: &str) -> String {
    let mut url = Url::parse("https://x.invalid/").unwrap();
    url.query_pairs_mut().append_pair("v", value);
    url.query().unwrap().trim_start_matches("v=").to_owned()
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_label_is_shown_but_never_matched(pool: PgPool) {
    let (app, provider) = setup(&pool).await;
    create_user(&pool, "uma", PASSWORD, NewUser::default()).await;
    let session = login(&app, "uma", PASSWORD).await;
    let auth = start_link(&app, &provider, &session).await;
    let code = provider.authorize(
        &auth,
        "subject-uma",
        Tweak {
            username: Some("uma@id".to_owned()),
            ..Tweak::default()
        },
    );
    let reply = callback(
        &app,
        &query(&code, &auth.param("state")),
        Some(&auth.flow_cookie),
        Some(&session),
    )
    .await;
    let session = reply.token().unwrap();
    let status = get_as("/api/v1/me/oidc", &session).send(&app).await;
    assert_eq!(
        status.json["identities"][0]["display_label"],
        json!("uma@id")
    );
    // Another subject with the same label is still nobody's.
    let reply = sign_in_as(
        &app,
        &provider,
        "another-subject",
        Tweak {
            username: Some("uma@id".to_owned()),
            ..Tweak::default()
        },
        None,
    )
    .await;
    assert_redirect(&reply, "/login?oidc_error=not_linked");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn callbacks_without_a_flow_are_audited_at_most_once_a_minute(pool: PgPool) {
    let (app, _provider) = setup(&pool).await;
    for _ in 0..20 {
        let reply = callback(&app, "code=x&state=y", Some("z"), None).await;
        assert_redirect(&reply, "/login?oidc_error=invalid_state");
    }
    let audited: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit_log WHERE action = 'oidc_login_failed'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(audited, 1);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_oversized_answer_from_the_provider_is_refused(pool: PgPool) {
    let (app, provider) = setup(&pool).await;
    provider.state.lock().unwrap().huge_jwks = true;
    let reply = call(Method::POST, "/api/v1/auth/oidc/start")
        .send(&app)
        .await;
    reply.assert(StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(reply.code(), "oidc_unavailable");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn break_glass_asks_before_it_locks_users_out(pool: PgPool) {
    let (app, _provider) = setup(&pool).await;
    create_user(
        &pool,
        "root",
        PASSWORD,
        NewUser {
            admin: true,
            ..NewUser::default()
        },
    )
    .await;
    create_user(&pool, "vic", PASSWORD, NewUser::default()).await;
    let vic = login(&app, "vic", PASSWORD).await;
    let root = login(&app, "root", PASSWORD).await;
    // Vic has no linked identity: break-glass would lock him out.
    let reply = set_password_login(&app, &root, "break_glass").await;
    reply.assert(StatusCode::CONFLICT);
    assert_eq!(reply.code(), "users_without_single_sign_on");
    assert_eq!(reply.json["affected_users"], json!(1));
    let reply = call(Method::PUT, "/api/v1/admin/instance/password-login")
        .token(&root)
        .json(&json!({ "password_login": "break_glass", "confirm": true }))
        .send(&app)
        .await;
    reply.assert(StatusCode::OK);
    // His open session stays open; a new password sign-in is refused, and that
    // is audited (at most once a minute).
    get_as("/api/v1/me", &vic)
        .send(&app)
        .await
        .assert(StatusCode::OK);
    for _ in 0..2 {
        assert_eq!(
            try_login(&app, "vic", PASSWORD, common::CLIENT)
                .await
                .code(),
            "password_login_disabled"
        );
    }
    let refused: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action = 'password_login_refused'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(refused, 1);
}

// --- Sign-up through the provider -------------------------------------------

/// An admin (`inviter`) and the token of a new invitation.
async fn invitation(app: &Router, pool: &PgPool) -> String {
    create_user(
        pool,
        "inviter",
        PASSWORD,
        NewUser {
            admin: true,
            ..NewUser::default()
        },
    )
    .await;
    let admin = login(app, "inviter", PASSWORD).await;
    new_invitation(app, &admin).await
}

async fn new_invitation(app: &Router, admin: &str) -> String {
    let reply = call(Method::POST, "/api/v1/invitations")
        .token(admin)
        .json(&json!({}))
        .send(app)
        .await;
    reply.assert(StatusCode::CREATED);
    reply.json["link"]
        .as_str()
        .unwrap()
        .split_once('#')
        .unwrap()
        .1
        .to_owned()
}

fn accept_with_provider(token: &str, username: &str) -> common::Call {
    call(Method::POST, "/api/v1/invitations/accept/oidc")
        .ip("198.51.100.20")
        .json(&json!({ "token": token, "username": username, "display_name": "Sam K." }))
}

/// The invitation page starts the sign-up; the person signs in at the
/// provider as `subject`; the provider sends the browser back.
async fn sign_up_as(
    app: &Router,
    provider: &Provider,
    token: &str,
    username: &str,
    subject: &str,
) -> Reply {
    sign_up_with(
        app,
        provider,
        accept_with_provider(token, username),
        subject,
        Tweak::default(),
    )
    .await
}

async fn sign_up_with(
    app: &Router,
    provider: &Provider,
    start: common::Call,
    subject: &str,
    tweak: Tweak,
) -> Reply {
    let auth = authorization(&start.send(app).await, provider);
    // A new sign-in at the provider, not an old session there.
    assert_eq!(auth.param("prompt"), "login");
    assert_eq!(auth.param("max_age"), "0");
    let code = provider.authorize(&auth, subject, tweak);
    callback(
        app,
        &query(&code, &auth.param("state")),
        Some(&auth.flow_cookie),
        None,
    )
    .await
}

async fn user_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_invitation_signs_up_through_the_provider(pool: PgPool) {
    let (app, provider) = setup(&pool).await;
    let token = invitation(&app, &pool).await;

    let reply = sign_up_as(&app, &provider, &token, "Sam", "subject-sam").await;
    assert_redirect(&reply, "/");
    let session = reply.token().unwrap();
    let me = get_as("/api/v1/me", &session).send(&app).await;
    me.assert(StatusCode::OK);
    assert_eq!(me.json["username"], "sam");
    assert_eq!(me.json["display_name"], "Sam K.");
    assert_eq!(me.json["is_admin"], false);
    // No password: the provider is the way in.
    let sam: (Uuid, Option<String>) =
        sqlx::query_as("SELECT id, password_hash FROM users WHERE username = 'sam'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(sam.1, None);
    assert_eq!(
        sessions_of(&pool, sam.0).await,
        [("active".to_owned(), "oidc".to_owned())]
    );
    let identities = get_as("/api/v1/me/oidc", &session).send(&app).await;
    assert_eq!(identities.json["identities"].as_array().unwrap().len(), 1);
    assert_eq!(identities.json["has_password"], false);
    // A fresh sign-in at the provider: the step-up holds.
    assert!(has_step_up(&app, &session).await);
    let detail: Value =
        sqlx::query_scalar("SELECT detail FROM audit_log WHERE action = 'invitation_accepted'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(detail["via"], "oidc");

    // Used up; the next sign-in is an ordinary one.
    let again = call(Method::POST, "/api/v1/invitations/check")
        .json(&json!({ "token": token }))
        .send(&app)
        .await;
    again.assert(StatusCode::NOT_FOUND);
    assert_redirect(
        &sign_in_as(&app, &provider, "subject-sam", Tweak::default(), None).await,
        "/",
    );
    assert_eq!(user_count(&pool).await, 2);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_sign_up_is_checked_again_when_the_provider_sends_the_person_back(pool: PgPool) {
    let (app, provider, clock) = setup_with_clock(&pool).await;
    let token = invitation(&app, &pool).await;
    let admin = login(&app, "inviter", PASSWORD).await;

    // The username is checked before the provider is asked...
    let taken = accept_with_provider(&token, "inviter").send(&app).await;
    taken.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        taken.json["errors"],
        json!([{ "field": "username", "code": "taken" }])
    );
    let invalid = accept_with_provider(&"D".repeat(43), "sam")
        .send(&app)
        .await;
    invalid.assert(StatusCode::NOT_FOUND);
    assert_eq!(invalid.code(), "invitation_invalid");

    // ...and again when the person comes back: taken meanwhile.
    let auth = authorization(
        &accept_with_provider(&token, "sam").send(&app).await,
        &provider,
    );
    create_user(&pool, "sam", PASSWORD, NewUser::default()).await;
    let code = provider.authorize(&auth, "subject-sam", Tweak::default());
    let reply = callback(
        &app,
        &query(&code, &auth.param("state")),
        Some(&auth.flow_cookie),
        None,
    )
    .await;
    assert_redirect(&reply, "/invite?oidc_error=username_taken");
    assert!(reply.token().is_none());

    // Revoked meanwhile.
    let auth = authorization(
        &accept_with_provider(&token, "sam2").send(&app).await,
        &provider,
    );
    let id: Uuid = sqlx::query_scalar("SELECT id FROM invitations WHERE accepted_at IS NULL")
        .fetch_one(&pool)
        .await
        .unwrap();
    call(Method::DELETE, &format!("/api/v1/invitations/{id}"))
        .token(&admin)
        .send(&app)
        .await
        .assert(StatusCode::NO_CONTENT);
    let code = provider.authorize(&auth, "subject-sam", Tweak::default());
    let reply = callback(
        &app,
        &query(&code, &auth.param("state")),
        Some(&auth.flow_cookie),
        None,
    )
    .await;
    assert_redirect(&reply, "/invite?oidc_error=invitation_invalid");
    clock.advance(std::time::Duration::from_secs(60));

    // An identity that has an account already signs in with it instead.
    let token = new_invitation(&app, &admin).await;
    let rosa = login(&app, "sam", PASSWORD).await;
    link_as(&app, &provider, &rosa, "subject-rosa").await;
    let reply = sign_up_as(&app, &provider, &token, "rosa2", "subject-rosa").await;
    assert_redirect(&reply, "/invite?oidc_error=already_linked");
    // Nothing was created, and the invitation still works.
    assert_eq!(user_count(&pool).await, 2);
    call(Method::POST, "/api/v1/invitations/check")
        .ip("198.51.100.21")
        .json(&json!({ "token": token }))
        .send(&app)
        .await
        .assert(StatusCode::OK);
    let reasons: Vec<Value> = sqlx::query_scalar(
        "SELECT detail->'reason' FROM audit_log WHERE action = 'oidc_login_failed' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        reasons,
        [
            json!("username_taken"),
            json!("invitation_invalid"),
            json!("already_linked")
        ]
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn without_an_invitation_the_provider_signs_nobody_up_unless_signup_is_open(pool: PgPool) {
    // OIDC_SIGNUP unset: invited only.
    let (app, provider) = setup(&pool).await;
    let tweak = || Tweak {
        username: Some("Dana.K".to_owned()),
        ..Tweak::default()
    };
    let reply = sign_in_as(&app, &provider, "subject-dana", tweak(), None).await;
    assert_redirect(&reply, "/login?oidc_error=not_linked");
    assert_eq!(user_count(&pool).await, 0);

    // OIDC_SIGNUP=open: the first sign-in creates the account.
    let provider = Provider::start().await;
    let open = config_with(&[
        ("OIDC_ISSUER", &provider.url),
        ("OIDC_CLIENT_ID", CLIENT_ID),
        ("OIDC_CLIENT_SECRET", CLIENT_SECRET),
        ("OIDC_SIGNUP", "open"),
    ]);
    let app = app_with(open, pool.clone());
    let reply = sign_in_as(&app, &provider, "subject-dana", tweak(), None).await;
    assert_redirect(&reply, "/");
    let me = get_as("/api/v1/me", &reply.token().unwrap())
        .send(&app)
        .await;
    assert_eq!(me.json["username"], "dana.k");
    assert_eq!(me.json["is_admin"], false);
    // The same sign-in again: the same account.
    let reply = sign_in_as(&app, &provider, "subject-dana", tweak(), None).await;
    assert_redirect(&reply, "/");
    assert_eq!(user_count(&pool).await, 1);
    // Someone else with the same name at the provider gets another username.
    let reply = sign_in_as(&app, &provider, "subject-other-dana", tweak(), None).await;
    assert_redirect(&reply, "/");
    let me = get_as("/api/v1/me", &reply.token().unwrap())
        .send(&app)
        .await;
    assert_eq!(me.json["username"], "dana.k-2");
    // A reserved name at the provider gets a number, even though nobody has it.
    let admin_like = || Tweak {
        username: Some("Admin".to_owned()),
        ..Tweak::default()
    };
    let reply = sign_in_as(&app, &provider, "subject-admin", admin_like(), None).await;
    assert_redirect(&reply, "/");
    let me = get_as("/api/v1/me", &reply.token().unwrap())
        .send(&app)
        .await;
    assert_eq!(me.json["username"], "admin-2");
    assert_eq!(me.json["is_admin"], false);
    assert_eq!(
        audit_actions(&pool)
            .await
            .iter()
            .filter(|a| *a == "user_signed_up")
            .count(),
        3
    );
    // A disabled account stays shut; no new one is made for it.
    sqlx::query("UPDATE users SET disabled_at = now() WHERE username = 'dana.k'")
        .execute(&pool)
        .await
        .unwrap();
    let reply = sign_in_as(&app, &provider, "subject-dana", tweak(), None).await;
    assert_redirect(&reply, "/login?oidc_error=not_linked");
    assert_eq!(user_count(&pool).await, 3);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn under_break_glass_an_invitation_is_accepted_through_the_provider_only(pool: PgPool) {
    let (app, provider) = setup(&pool).await;
    let token = invitation(&app, &pool).await;
    sqlx::query("UPDATE instance_settings SET password_login = 'break_glass'")
        .execute(&pool)
        .await
        .unwrap();
    let refused = call(Method::POST, "/api/v1/invitations/accept")
        .json(&json!({ "token": token, "username": "sam", "password": "a fresh long passphrase" }))
        .send(&app)
        .await;
    refused.assert(StatusCode::FORBIDDEN);
    assert_eq!(refused.code(), "password_login_disabled");
    assert_redirect(
        &sign_up_as(&app, &provider, &token, "sam", "subject-sam").await,
        "/",
    );

    // Without single sign-on there is no such route.
    let plain = app_with(config(), pool.clone());
    let reply = call(Method::POST, "/api/v1/invitations/accept/oidc")
        .json(&json!({ "token": token, "username": "x" }))
        .send(&plain)
        .await;
    reply.assert(StatusCode::NOT_FOUND);
    assert_eq!(reply.code(), "not_found");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_empty_display_name_takes_the_providers_name_else_the_username(pool: PgPool) {
    let (app, provider) = setup(&pool).await;
    let first = invitation(&app, &pool).await;
    let admin = login(&app, "inviter", PASSWORD).await;
    let start = |token: &str, username: &str| {
        call(Method::POST, "/api/v1/invitations/accept/oidc")
            .ip("198.51.100.20")
            .json(&json!({ "token": token, "username": username }))
    };
    let named = |name: &str| Tweak {
        name: Some(name.to_owned()),
        ..Tweak::default()
    };
    let display_name = |reply: Reply| {
        let app = app.clone();
        async move {
            assert_redirect(&reply, "/");
            let me = get_as("/api/v1/me", &reply.token().unwrap())
                .send(&app)
                .await;
            me.json["display_name"].as_str().unwrap().to_owned()
        }
    };

    // Typed name wins over the provider's.
    let typed = call(Method::POST, "/api/v1/invitations/accept/oidc")
        .ip("198.51.100.20")
        .json(&json!({ "token": first, "username": "kim", "display_name": "Kim Typed" }));
    let reply = sign_up_with(&app, &provider, typed, "subject-kim", named("Kim Provider")).await;
    assert_eq!(display_name(reply).await, "Kim Typed");

    // Left empty: the provider's name.
    let token = new_invitation(&app, &admin).await;
    let reply = sign_up_with(
        &app,
        &provider,
        start(&token, "alex"),
        "subject-alex",
        named("  Alex Example "),
    )
    .await;
    assert_eq!(display_name(reply).await, "Alex Example");

    // No name claim: the username.
    let token = new_invitation(&app, &admin).await;
    let reply = sign_up_with(
        &app,
        &provider,
        start(&token, "bo"),
        "subject-bo",
        Tweak::default(),
    )
    .await;
    assert_eq!(display_name(reply).await, "bo");

    // Control and invisible characters never get that far (they are removed
    // from the claim) and a long name is cut to 100 characters: the sign-up works.
    let token = new_invitation(&app, &admin).await;
    let reply = sign_up_with(
        &app,
        &provider,
        start(&token, "cy"),
        "subject-cy",
        named(&"x".repeat(101)),
    )
    .await;
    assert_eq!(display_name(reply).await, "x".repeat(100));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn an_account_without_a_password_can_set_one_with_the_step_up(pool: PgPool) {
    let (app, provider) = setup(&pool).await;
    let invite = invitation(&app, &pool).await;
    let reply = sign_up_as(&app, &provider, &invite, "sam", "subject-sam").await;
    let session = reply.token().unwrap();
    let sam: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE username = 'sam'")
        .fetch_one(&pool)
        .await
        .unwrap();
    // A second browser, signed in at the provider too.
    let other = sign_in_as(&app, &provider, "subject-sam", Tweak::default(), None)
        .await
        .token()
        .unwrap();
    let set = |token: &str, password: &str| {
        call(Method::POST, "/api/v1/me/password")
            .token(token)
            .json(&json!({ "new_password": password }))
    };
    let login_as_sam = |password: &str| {
        call(Method::POST, "/api/v1/auth/login").json(&common::credentials("sam", password))
    };

    // No password yet: the password form does not work.
    login_as_sam("a fresh long passphrase")
        .send(&app)
        .await
        .assert(StatusCode::UNAUTHORIZED);

    // Without a recent sign-in at the provider: the step-up is asked.
    age_step_up(&pool).await;
    let reply = set(&session, "a fresh long passphrase").send(&app).await;
    reply.assert(StatusCode::FORBIDDEN);
    assert_eq!(reply.code(), "reauthentication_required");

    // The rules of every password.
    let fresh = sign_in_as(&app, &provider, "subject-sam", Tweak::default(), None)
        .await
        .token()
        .unwrap();
    for (password, code) in [
        ("short", "too_short"),
        ("password1234", "too_common"),
        ("sam", "too_short"),
    ] {
        let reply = set(&fresh, password).send(&app).await;
        reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.json["errors"],
            json!([{ "field": "new_password", "code": code }])
        );
    }
    assert!(!has_password(&pool, sam).await);

    // With the step-up (the fresh sign-in): set; the other sessions end, this
    // one continues with a new ID, still an `oidc` session.
    let reply = set(&fresh, "a fresh long passphrase").send(&app).await;
    reply.assert(StatusCode::NO_CONTENT);
    let renewed = reply.token().unwrap();
    assert!(has_password(&pool, sam).await);
    get_as("/api/v1/me", &other)
        .send(&app)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    get_as("/api/v1/me", &session)
        .send(&app)
        .await
        .assert(StatusCode::UNAUTHORIZED);
    get_as("/api/v1/me", &renewed)
        .send(&app)
        .await
        .assert(StatusCode::OK);
    assert_eq!(
        sessions_of(&pool, sam).await,
        [("active".to_owned(), "oidc".to_owned())]
    );
    let detail: Value = sqlx::query_scalar(
        "SELECT detail FROM audit_log WHERE action = 'password_changed' ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(detail, json!({ "first_password": true }));

    // Now the account has a password: changing it needs the current one.
    let reply = set(&renewed, "another long passphrase").send(&app).await;
    reply.assert(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        reply.json["errors"],
        json!([{ "field": "current_password", "code": "required" }])
    );

    // Password login works, and asks for the second factor once it is on
    // (set up with the step-up of the provider's sign-in).
    login_as_sam("a fresh long passphrase")
        .ip("198.51.100.30")
        .send(&app)
        .await
        .assert(StatusCode::OK);
    enrol_totp(&app, &renewed).await;
    let reply = login_as_sam("a fresh long passphrase")
        .ip("198.51.100.30")
        .send(&app)
        .await;
    reply.assert(StatusCode::ACCEPTED);
    assert_eq!(reply.json, json!({ "second_factor": "totp" }));
}

async fn has_password(pool: &PgPool, user: Uuid) -> bool {
    sqlx::query_scalar("SELECT password_hash IS NOT NULL FROM users WHERE id = $1")
        .bind(user)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// An invitation to a vehicle makes no account, whatever `invite_new_users` says.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_vehicle_invitation_signs_nobody_up_through_the_provider(pool: PgPool) {
    let (app, _provider) = setup(&pool).await;
    let owner = create_user(&pool, "owner", PASSWORD, NewUser::default()).await;
    let session = login(&app, "owner", PASSWORD).await;
    let vehicle: Uuid = sqlx::query_scalar(
        "INSERT INTO vehicles (owner_id, name, fuel_type, currency)
         VALUES ($1, 'Golf', 'petrol', 'CHF') RETURNING id",
    )
    .bind(owner)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE instance_settings SET invite_new_users = 'everyone'")
        .execute(&pool)
        .await
        .unwrap();
    let created = call(
        Method::POST,
        &format!("/api/v1/vehicles/{vehicle}/invitations"),
    )
    .token(&session)
    .json(&json!({ "role": "member" }))
    .send(&app)
    .await;
    created.assert(StatusCode::CREATED);
    let token = created.json["link"].as_str().unwrap();
    let token = token.split_once('#').unwrap().1;
    let refused = accept_with_provider(token, "sam").send(&app).await;
    refused.assert(StatusCode::NOT_FOUND);
    assert_eq!(refused.code(), "invitation_invalid");
    assert_eq!(user_count(&pool).await, 1);
}
