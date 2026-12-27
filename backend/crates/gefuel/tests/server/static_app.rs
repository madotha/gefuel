//! Static web app: SPA fallback, cache rules, security headers, path traversal.

use crate::common;

use std::{
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{HeaderMap, Request, StatusCode, header},
};
use gefuel::web::{AppState, router};
use sqlx::PgPool;
use tower::ServiceExt;

use common::config_with;

const INDEX: &str =
    "<!doctype html><html><body><div id=\"app\"><script>start()</script></div></body></html>";
const SECRET: &str = "top-secret-outside-the-static-dir";

/// A static dir with an app and, next to it, a file that must never be served.
struct Site {
    root: PathBuf,
    dir: PathBuf,
}

impl Site {
    fn new() -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "gefuel-static-test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let dir = root.join("public");
        std::fs::create_dir_all(dir.join("_app/immutable/entry")).unwrap();
        std::fs::write(dir.join("index.html"), INDEX).unwrap();
        std::fs::write(dir.join("_app/immutable/entry/app.abc123.js"), "export {};").unwrap();
        std::fs::write(dir.join("_app/version.json"), "{}").unwrap();
        std::fs::write(dir.join("service-worker.js"), "// sw").unwrap();
        std::fs::write(dir.join("manifest.webmanifest"), "{}").unwrap();
        std::fs::write(dir.join("icon-192.png"), "png").unwrap();
        std::fs::write(dir.join("favicon.svg"), "<svg/>").unwrap();
        std::fs::write(root.join("secret.txt"), SECRET).unwrap();
        Self { root, dir }
    }

    fn app(&self, pool: PgPool, public_url: &str) -> Router {
        let config = config_with(&[
            ("PUBLIC_URL", public_url),
            ("STATIC_DIR", self.dir.to_str().unwrap()),
        ]);
        router(AppState::new(config, pool))
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

async fn fetch(app: &Router, path: &str) -> (StatusCode, HeaderMap, String) {
    let response = app
        .clone()
        .oneshot(Request::get(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), 1 << 20).await.unwrap();
    (
        status,
        headers,
        String::from_utf8_lossy(&bytes).into_owned(),
    )
}

fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers[name].to_str().unwrap()
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn index_is_served_at_root_and_at_unknown_app_paths(pool: PgPool) {
    let site = Site::new();
    let app = site.app(pool, "https://gefuel.example.org");
    for path in ["/", "/index.html", "/stops/42", "/settings/profile"] {
        let (status, headers, body) = fetch(&app, path).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(body, INDEX, "{path}");
        assert!(
            header_str(&headers, "content-type").starts_with("text/html"),
            "{path}"
        );
        assert_eq!(header_str(&headers, "cache-control"), "no-cache", "{path}");
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn hashed_assets_are_immutable_and_the_rest_revalidates(pool: PgPool) {
    let site = Site::new();
    let app = site.app(pool, "https://gefuel.example.org");

    let (status, headers, body) = fetch(&app, "/_app/immutable/entry/app.abc123.js").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, "export {};");
    assert_eq!(
        header_str(&headers, "cache-control"),
        "public, max-age=31536000, immutable"
    );

    for path in ["/service-worker.js", "/_app/version.json"] {
        let (status, headers, _) = fetch(&app, path).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(header_str(&headers, "cache-control"), "no-cache", "{path}");
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn pwa_files_have_the_right_types_and_headers(pool: PgPool) {
    let site = Site::new();
    let app = site.app(pool, "https://gefuel.example.org");

    let (status, headers, _) = fetch(&app, "/manifest.webmanifest").await;
    assert_eq!(status, StatusCode::OK);
    assert!(header_str(&headers, "content-type").starts_with("application/manifest+json"));
    assert_eq!(header_str(&headers, "cache-control"), "no-cache");
    // The CSP lets the page load it.
    assert!(header_str(&headers, "content-security-policy").contains("manifest-src 'self'"));

    let (status, headers, _) = fetch(&app, "/service-worker.js").await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        header_str(&headers, "content-type").contains("javascript"),
        "browsers refuse a worker script with another type"
    );
    assert_eq!(header_str(&headers, "cache-control"), "no-cache");
    assert_eq!(header_str(&headers, "service-worker-allowed"), "/");
    assert!(header_str(&headers, "content-security-policy").contains("worker-src 'self'"));

    for (path, kind) in [
        ("/icon-192.png", "image/png"),
        ("/favicon.svg", "image/svg+xml"),
    ] {
        let (status, headers, _) = fetch(&app, path).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(header_str(&headers, "content-type"), kind, "{path}");
        assert_eq!(header_str(&headers, "cache-control"), "no-cache", "{path}");
        assert!(!headers.contains_key("service-worker-allowed"), "{path}");
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn missing_assets_are_404_not_the_page(pool: PgPool) {
    let site = Site::new();
    let app = site.app(pool, "https://gefuel.example.org");
    for path in ["/_app/immutable/entry/gone.js", "/missing.png"] {
        let (status, headers, body) = fetch(&app, path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
        assert!(!body.contains("start()"), "{path}");
        assert_eq!(header_str(&headers, "cache-control"), "no-cache", "{path}");
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn unknown_api_paths_stay_json_404s(pool: PgPool) {
    let site = Site::new();
    let app = site.app(pool, "https://gefuel.example.org");
    for path in ["/api/v1/nope", "/api/other", "/api", "/api/"] {
        let (status, headers, body) = fetch(&app, path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
        assert_eq!(
            header_str(&headers, "content-type"),
            "application/problem+json",
            "{path}"
        );
        assert!(body.contains("\"not_found\""), "{path}");
        assert_eq!(header_str(&headers, "cache-control"), "no-store", "{path}");
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn security_headers_are_on_api_and_static_responses(pool: PgPool) {
    let site = Site::new();
    let app = site.app(pool, "https://gefuel.example.org");
    for path in [
        "/",
        "/_app/immutable/entry/app.abc123.js",
        "/nope.png",
        "/api/v1/health",
        "/api/v1/nope",
    ] {
        let (_, headers, _) = fetch(&app, path).await;
        let csp = header_str(&headers, "content-security-policy");
        if path.starts_with("/api/") {
            assert_eq!(csp, "default-src 'none'; frame-ancestors 'none'", "{path}");
            assert_eq!(header_str(&headers, "cache-control"), "no-store", "{path}");
        } else {
            assert!(csp.contains("script-src 'self' 'sha256-"), "{path}");
            assert!(csp.contains("connect-src 'self'"), "{path}");
            assert!(!csp.contains("unsafe-inline"), "{path}");
        }
        assert_eq!(
            header_str(&headers, "x-content-type-options"),
            "nosniff",
            "{path}"
        );
        assert_eq!(header_str(&headers, "x-frame-options"), "DENY", "{path}");
        assert_eq!(
            header_str(&headers, "referrer-policy"),
            "same-origin",
            "{path}"
        );
        assert_eq!(
            header_str(&headers, "cross-origin-opener-policy"),
            "same-origin",
            "{path}"
        );
        assert!(
            header_str(&headers, "permissions-policy").contains("geolocation=(self)"),
            "{path}"
        );
        assert!(
            header_str(&headers, "strict-transport-security").starts_with("max-age="),
            "{path}"
        );
        assert!(headers.contains_key("x-request-id"), "{path}");
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn hsts_only_for_https_origins(pool: PgPool) {
    let site = Site::new();
    let app = site.app(pool, "http://localhost:8080");
    for path in ["/", "/api/v1/health"] {
        let (_, headers, _) = fetch(&app, path).await;
        assert!(
            !headers.contains_key(header::STRICT_TRANSPORT_SECURITY),
            "{path}"
        );
        assert!(
            headers.contains_key(header::CONTENT_SECURITY_POLICY),
            "{path}"
        );
    }
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn path_traversal_is_refused(pool: PgPool) {
    let site = Site::new();
    let app = site.app(pool, "https://gefuel.example.org");
    for path in [
        "/../secret.txt",
        "/..%2fsecret.txt",
        "/%2e%2e/secret.txt",
        "/%2E%2E%2Fsecret.txt",
        "/_app/../../secret.txt",
        "/_app/immutable/%2e%2e/%2e%2e/%2e%2e/secret.txt",
        "/..\\secret.txt",
        "/%5c..%5csecret.txt",
        "/a%00b",
    ] {
        let (status, _, body) = fetch(&app, path).await;
        assert!(!body.contains(SECRET), "{path} leaked the file");
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    // A doubled slash stays inside the directory: it is just an unknown app route.
    let (status, _, body) = fetch(&app, "//etc/passwd").await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, INDEX));
}

#[sqlx::test(migrator = "gefuel::db::MIGRATOR")]
async fn without_static_dir_unknown_paths_are_json_404s(pool: PgPool) {
    let app = common::app(pool);
    let (status, headers, _) = fetch(&app, "/").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        header_str(&headers, "content-type"),
        "application/problem+json"
    );
    assert!(headers.contains_key("content-security-policy"));
}
