//! Deny by default (architecture, section 7): every route of the `OpenAPI`
//! document is called without a principal, as a user, as an admin, and with
//! sessions that may not do anything yet. A new route is covered without
//! touching this file; a new public route changes the fixed list below.

use crate::common;

use std::collections::BTreeSet;

use axum::{
    Router,
    http::{Method, StatusCode},
};
use serde_json::{Value, json};
use sqlx::PgPool;

use common::{NewUser, Reply, app, app_with, call, config_with, create_user, get, get_as, login};

/// The only routes that answer without a principal. Adding one is a visible,
/// reviewed change to this list.
const PUBLIC: &[(&str, &str)] = &[
    ("GET", "/api/v1/health"),
    ("GET", "/api/v1/instance"),
    ("GET", "/api/v1/openapi.json"),
    ("POST", "/api/v1/auth/login"),
    // The TOTP step: only a session waiting for its code gets past the handler.
    ("POST", "/api/v1/auth/totp"),
    // Single sign-on: starting a sign-in (404 while it is not configured), and
    // the provider's redirect back, protected by the state and the flow cookie.
    ("POST", "/api/v1/auth/oidc/start"),
    ("GET", "/api/v1/auth/oidc/callback"),
    // The invitation page: the token in the body is the credential (strictly
    // rate limited, one answer for every token without an open invitation).
    ("POST", "/api/v1/invitations/check"),
    ("POST", "/api/v1/invitations/accept"),
    ("POST", "/api/v1/invitations/accept/oidc"),
    // One click in a mail program: the token in the path is the credential (rate
    // limited, one answer for every token).
    ("POST", "/api/v1/channels/unsubscribe/{token}"),
];

/// What a session waiting for its TOTP code may call besides the public list.
const PENDING_SESSION: &[(&str, &str)] = &[("POST", "/api/v1/auth/logout")];

/// What a session that must change its password may still call.
const PASSWORD_CHANGE: &[(&str, &str)] = &[
    ("POST", "/api/v1/me/password"),
    ("POST", "/api/v1/auth/logout"),
];

/// Answers 403 to everyone who signed in: only a key of a dashboard gets it (`tests/server/access_keys.rs`).
const KEY_ONLY: &str = "/api/v1/widget";

const PASSWORD: &str = "correct horse battery";

/// Every (method, route template) in the generated document. Logout comes last,
/// so walking the list with one session does not end that session half way.
fn operations() -> Vec<(String, String)> {
    let doc = serde_json::to_value(gefuel::api::openapi()).unwrap();
    let mut found = Vec::new();
    for (path, item) in doc["paths"].as_object().unwrap() {
        for method in item.as_object().unwrap().keys() {
            found.push((method.to_ascii_uppercase(), path.clone()));
        }
    }
    found.sort_by_key(|(method, path)| {
        (path == "/api/v1/auth/logout", method.clone(), path.clone())
    });
    assert!(
        found.len() >= PUBLIC.len() + 5,
        "the document lists the routes: {found:?}"
    );
    found
}

fn listed(list: &[(&str, &str)], method: &str, path: &str) -> bool {
    list.iter().any(|(m, p)| *m == method && *p == path)
}

/// Calls a route like a browser on the app's origin would: path parameters
/// filled with a fresh ID, a JSON body `{}` for methods that take one.
async fn hit(app: &Router, method: &str, template: &str, token: Option<&str>) -> Reply {
    let id = uuid::Uuid::now_v7().to_string();
    let mut path = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let end = rest[start..].find('}').unwrap() + start;
        path.push_str(&rest[..start]);
        path.push_str(&id);
        rest = &rest[end + 1..];
    }
    path.push_str(rest);
    let method = Method::from_bytes(method.as_bytes()).unwrap();
    let takes_body = matches!(method, Method::POST | Method::PUT | Method::PATCH);
    let mut request = call(method, &path);
    if takes_body {
        request = request.json(&json!({}));
    }
    if let Some(token) = token {
        request = request.token(token);
    }
    request.send(app).await
}

#[test]
fn the_public_list_is_exactly_this() {
    let policy: BTreeSet<(String, String)> = gefuel::api::policy()
        .public()
        .map(|(m, p)| (m.to_owned(), p.to_owned()))
        .collect();
    let fixed: BTreeSet<(String, String)> = PUBLIC
        .iter()
        .map(|(m, p)| ((*m).to_owned(), (*p).to_owned()))
        .collect();
    assert_eq!(
        policy, fixed,
        "the public router changed: update PUBLIC on purpose"
    );
    let documented: BTreeSet<(String, String)> = operations().into_iter().collect();
    assert!(fixed.is_subset(&documented));
}

#[test]
fn the_password_change_list_is_exactly_this() {
    assert_eq!(gefuel::access::PASSWORD_CHANGE_ROUTES, PASSWORD_CHANGE);
}

#[test]
fn the_pending_session_list_is_exactly_this() {
    assert_eq!(gefuel::access::PENDING_SESSION_ROUTES, PENDING_SESSION);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn every_route_outside_the_public_list_answers_401_without_a_principal(pool: PgPool) {
    let app = app(pool);
    let mut open = BTreeSet::new();
    for (method, path) in operations() {
        let reply = hit(&app, &method, &path, None).await;
        if reply.status == StatusCode::UNAUTHORIZED {
            assert_eq!(reply.code(), "unauthorized", "{method} {path}");
        } else {
            open.insert((method, path));
        }
    }
    let public: BTreeSet<(String, String)> = PUBLIC
        .iter()
        .map(|(m, p)| ((*m).to_owned(), (*p).to_owned()))
        .collect();
    assert_eq!(open, public, "routes that answered without a principal");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_stale_or_forged_cookie_is_no_principal_anywhere(pool: PgPool) {
    let app = app(pool);
    for (method, path) in operations() {
        if listed(PUBLIC, &method, &path) {
            continue;
        }
        let reply = hit(
            &app,
            &method,
            &path,
            Some("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"),
        )
        .await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{method} {path}");
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn admin_routes_answer_403_to_everyone_but_admins(pool: PgPool) {
    create_user(&pool, "user", PASSWORD, NewUser::default()).await;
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
    // Everyone may invite: the one route outside `/admin` that depends on a
    // setting (`POST /invitations`) is open to users too. Its 403 for users
    // while only admins may invite is tested in `tests/server/invitations.rs`.
    sqlx::query("UPDATE instance_settings SET invite_new_users = 'everyone'")
        .execute(&pool)
        .await
        .unwrap();
    let app = app(pool);
    let user = login(&app, "user", PASSWORD).await;
    let admin = login(&app, "admin", PASSWORD).await;
    let mut admin_routes = 0;
    for (method, path) in operations() {
        if listed(PUBLIC, &method, &path) || path == KEY_ONLY {
            continue;
        }
        let as_user = hit(&app, &method, &path, Some(&user)).await;
        let as_admin = hit(&app, &method, &path, Some(&admin)).await;
        if path.starts_with("/api/v1/admin/") {
            admin_routes += 1;
            assert_eq!(as_user.status, StatusCode::FORBIDDEN, "{method} {path}");
            assert_eq!(as_user.code(), "forbidden");
        } else {
            assert!(
                ![StatusCode::UNAUTHORIZED, StatusCode::FORBIDDEN].contains(&as_user.status),
                "{method} {path}: {}",
                as_user.status
            );
        }
        assert!(
            ![StatusCode::UNAUTHORIZED, StatusCode::FORBIDDEN].contains(&as_admin.status),
            "{method} {path}: {}",
            as_admin.status
        );
    }
    assert!(admin_routes > 0, "at least one admin route is walked");
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_session_that_must_change_its_password_can_do_nothing_else(pool: PgPool) {
    create_user(
        &pool,
        "admin",
        PASSWORD,
        NewUser {
            admin: true,
            must_change_password: true,
        },
    )
    .await;
    let app = app(pool);
    let reply = common::try_login(&app, "admin", PASSWORD, common::CLIENT).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["must_change_password"], true);
    let token = reply.token().unwrap();

    for (method, path) in operations() {
        if listed(PUBLIC, &method, &path) {
            continue;
        }
        let reply = hit(&app, &method, &path, Some(&token)).await;
        if listed(PASSWORD_CHANGE, &method, &path) {
            assert_ne!(reply.status, StatusCode::FORBIDDEN, "{method} {path}");
            assert_ne!(reply.status, StatusCode::UNAUTHORIZED, "{method} {path}");
        } else {
            assert_eq!(reply.status, StatusCode::FORBIDDEN, "{method} {path}");
            assert_eq!(reply.code(), "password_change_required", "{method} {path}");
        }
    }

    // After the change, the new session can do everything an admin can.
    let token = login(&app, "admin", PASSWORD).await;
    let reply = call(Method::POST, "/api/v1/me/password")
        .token(&token)
        .json(&json!({"current_password": PASSWORD, "new_password": "a new long passphrase"}))
        .send(&app)
        .await;
    reply.assert(StatusCode::NO_CONTENT);
    let renewed = reply.token().unwrap();
    let me = get_as("/api/v1/me", &renewed).send(&app).await;
    me.assert(StatusCode::OK);
    assert_eq!(me.json["must_change_password"], false);
    get_as("/api/v1/admin/audit-log", &renewed)
        .send(&app)
        .await
        .assert(StatusCode::OK);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn a_session_waiting_for_its_second_factor_is_refused_everywhere(pool: PgPool) {
    create_user(&pool, "user", PASSWORD, NewUser::default()).await;
    let app = app(pool.clone());
    let token = login(&app, "user", PASSWORD).await;
    sqlx::query("UPDATE sessions SET state = 'totp_pending'")
        .execute(&pool)
        .await
        .unwrap();
    for (method, path) in operations() {
        if listed(PUBLIC, &method, &path) || listed(PENDING_SESSION, &method, &path) {
            continue;
        }
        let reply = hit(&app, &method, &path, Some(&token)).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{method} {path}");
    }
    // Logout ends it.
    let reply = hit(&app, "POST", "/api/v1/auth/logout", Some(&token)).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM sessions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_instance_route_tells_only_what_the_login_page_needs(pool: PgPool) {
    let reply = get(&app(pool), "/api/v1/instance").await;
    reply.assert(StatusCode::OK);
    let keys: BTreeSet<&str> = reply
        .json
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        BTreeSet::from([
            "instance_name",
            "languages",
            "default_language",
            "oidc_enabled",
            "oidc_name",
            "password_login",
            "source_url",
        ])
    );
    assert_eq!(
        reply.json,
        json!({
            "instance_name": "Gefuel",
            "languages": ["de", "en"],
            "default_language": "en",
            "oidc_enabled": false,
            "oidc_name": null,
            "password_login": "all",
            "source_url": null,
        })
    );
    assert!(!reply.json.to_string().contains(env!("CARGO_PKG_VERSION")));
}

/// The app's version helps an attacker pick exploits, so only a signed-in user
/// sees it (`GET /me`). Every route is called signed out: neither body
/// nor headers name it.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn only_signed_in_users_see_the_app_version(pool: PgPool) {
    const VERSION: &str = env!("CARGO_PKG_VERSION");
    create_user(&pool, "driver", PASSWORD, NewUser::default()).await;
    let app = app(pool);
    for (method, path) in operations() {
        let reply = hit(&app, &method, &path, None).await;
        assert!(
            !reply.json.to_string().contains(VERSION),
            "{method} {path} names the version: {}",
            reply.json
        );
        assert!(
            !format!("{:?}", reply.headers).contains(VERSION),
            "{method} {path} names the version in a header"
        );
    }
    let token = login(&app, "driver", PASSWORD).await;
    let reply = get_as("/api/v1/me", &token).send(&app).await;
    reply.assert(StatusCode::OK);
    assert_eq!(reply.json["app_version"], VERSION);
}

/// Whoever runs a modified version offers its source to everyone who uses it, also
/// before they sign in; without the setting only signed-in users get an address.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_source_of_a_modified_version_is_public(pool: PgPool) {
    const FORK: &str = "https://git.example.org/me/fork";
    create_user(&pool, "driver", PASSWORD, NewUser::default()).await;
    let published = app(pool.clone());
    let token = login(&published, "driver", PASSWORD).await;
    let reply = get_as("/api/v1/me", &token).send(&published).await;
    assert_eq!(
        reply.json["source_url"],
        "https://github.com/madotha/gefuel"
    );

    let modified = app_with(config_with(&[("SOURCE_URL", FORK)]), pool);
    let reply = get(&modified, "/api/v1/instance").await;
    assert_eq!(reply.json["source_url"], FORK);
    let reply = get_as("/api/v1/me", &token).send(&modified).await;
    assert_eq!(reply.json["source_url"], FORK);
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_served_document_is_the_committed_one(pool: PgPool) {
    let reply = get(&app(pool), "/api/v1/openapi.json").await;
    reply.assert(StatusCode::OK);
    let committed: Value = serde_json::from_str(include_str!("../../../../openapi.json")).unwrap();
    assert_eq!(
        reply.json, committed,
        "backend/openapi.json is stale: run ./dev openapi"
    );
    assert_eq!(
        reply.json["info"]["version"], "1",
        "API version, not the app's"
    );
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn admins_page_through_the_audit_log(pool: PgPool) {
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
    sqlx::query(
        "INSERT INTO audit_log (action, detail)
         SELECT 'test_' || n, jsonb_build_object('n', n) FROM generate_series(1, 150) n",
    )
    .execute(&pool)
    .await
    .unwrap();
    let app = app(pool);
    let token = login(&app, "admin", PASSWORD).await;
    let first = get_as("/api/v1/admin/audit-log", &token).send(&app).await;
    first.assert(StatusCode::OK);
    assert_eq!(first.json["entries"].as_array().unwrap().len(), 100);
    assert_eq!(first.json["entries"][0]["action"], "login_succeeded");
    let cursor = first.json["next_cursor"].as_str().unwrap();
    let second = get_as(&format!("/api/v1/admin/audit-log?before={cursor}"), &token)
        .send(&app)
        .await;
    second.assert(StatusCode::OK);
    assert_eq!(second.json["entries"].as_array().unwrap().len(), 51);
    assert!(second.json["next_cursor"].is_null());
    get_as("/api/v1/admin/audit-log?before=nope", &token)
        .send(&app)
        .await
        .assert(StatusCode::UNPROCESSABLE_ENTITY);
}

/// The admin check lives in the guard, not only in the `AdminUser` extractor:
/// a route below `/api/v1/admin/` whose handler forgets the extractor is still
/// closed to non-admins. Breaking the guard's prefix check fails this test.
#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn the_guard_closes_admin_routes_without_the_extractor(pool: PgPool) {
    use std::sync::Arc;

    use axum::{middleware, routing};
    use gefuel::{
        access::{self, GuardState},
        web::AppState,
    };

    create_user(&pool, "user", PASSWORD, NewUser::default()).await;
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
    let real = app(pool.clone());
    let user = login(&real, "user", PASSWORD).await;
    let admin = login(&real, "admin", PASSWORD).await;

    let state = AppState::new(common::config(), pool);
    let guard = GuardState {
        app: state.clone(),
        policy: Arc::new(gefuel::api::policy()),
    };
    // A handler that takes no principal at all.
    let probe = Router::new()
        .nest(
            "/api/v1",
            Router::new()
                .route("/admin/probe", routing::get(|| async { "probe" }))
                .layer(middleware::from_fn_with_state(guard, access::guard)),
        )
        .with_state(state);

    get(&probe, "/api/v1/admin/probe")
        .await
        .assert(StatusCode::UNAUTHORIZED);
    let as_user = get_as("/api/v1/admin/probe", &user).send(&probe).await;
    as_user.assert(StatusCode::FORBIDDEN);
    assert_eq!(as_user.code(), "forbidden");
    get_as("/api/v1/admin/probe", &admin)
        .send(&probe)
        .await
        .assert(StatusCode::OK);
}
