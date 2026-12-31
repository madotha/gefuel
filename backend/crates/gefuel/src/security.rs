//! Security and cache headers, set on every response by one middleware.
//!
//! The policy is pure functions of (path, status, configuration), so the unit
//! tests below pin the exact header values.

use std::sync::Arc;

use axum::{
    extract::{Request, State},
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header},
    middleware::Next,
    response::Response,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};

use crate::maps::{ChosenPicture, MapPicture};

/// Policy for API responses: they are data, never a document.
pub const API_CSP: &str = "default-src 'none'; frame-ancestors 'none'";

/// Everything off except `geolocation` (station pins need it later).
const PERMISSIONS_POLICY: &str = "accelerometer=(), autoplay=(), bluetooth=(), camera=(), \
    display-capture=(), geolocation=(self), gyroscope=(), hid=(), magnetometer=(), \
    microphone=(), midi=(), payment=(), publickey-credentials-get=(), serial=(), usb=(), \
    xr-spatial-tracking=()";

const HSTS: &str = "max-age=31536000; includeSubDomains";
const IMMUTABLE: &str = "public, max-age=31536000, immutable";

/// Where the map's picture comes from while an admin has chosen `OpenStreetMap`'s live one.
pub const OSM_TILES: &str = "https://tile.openstreetmap.org";

/// The CSP for the web app, and the one that also lets browsers fetch [`OSM_TILES`].
#[derive(Debug, Clone)]
pub struct AppCsp {
    pub own: String,
    pub with_osm: String,
}

impl AppCsp {
    #[must_use]
    pub fn new(index_html: &str) -> Self {
        let own = app_csp(index_html);
        let mut with_osm = own.clone();
        for source in ["img-src 'self'", "connect-src 'self'"] {
            with_osm = with_osm.replace(source, &format!("{source} {OSM_TILES}"));
        }
        Self { own, with_osm }
    }
}

/// What the middleware needs; built once at startup.
#[derive(Debug, Clone)]
pub struct SecurityPolicy {
    /// CSP for the web app, `None` when no web app is served (API only).
    pub app_csp: Option<AppCsp>,
    /// The picture on the map: other headers while it is `OpenStreetMap`'s.
    pub picture: Arc<ChosenPicture>,
    /// HSTS is sent only when the public origin is `https://`.
    pub hsts: bool,
}

/// Builds the CSP for the web app. `SvelteKit`'s start script is inline, so its
/// `sha256` hash (and that of any other inline script in `index.html`) is
/// allowed; nothing else inline is.
#[must_use]
pub fn app_csp(index_html: &str) -> String {
    let mut script_src = String::from("script-src 'self'");
    for script in inline_scripts(index_html) {
        let hash = STANDARD.encode(Sha256::digest(script.as_bytes()));
        let source = format!(" 'sha256-{hash}'");
        if !script_src.contains(&source) {
            script_src.push_str(&source);
        }
    }
    format!(
        "default-src 'self'; {script_src}; style-src 'self'; img-src 'self' data: blob:; \
         font-src 'self'; connect-src 'self'; worker-src 'self'; manifest-src 'self'; \
         object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'"
    )
}

/// The text of every `<script>` without a `src` attribute, exactly as written
/// (a CSP hash covers the bytes between the tags).
fn inline_scripts(html: &str) -> Vec<&str> {
    let lower = html.to_ascii_lowercase();
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(start) = lower[at..].find("<script").map(|i| at + i) {
        let after_name = start + "<script".len();
        // `<scriptfoo` is not a script tag.
        if !lower[after_name..].starts_with([' ', '>', '\t', '\n', '\r', '/']) {
            at = after_name;
            continue;
        }
        let Some(tag_end) = lower[after_name..].find('>').map(|i| after_name + i) else {
            break;
        };
        let Some(close) = lower[tag_end..].find("</script").map(|i| tag_end + i) else {
            break;
        };
        let attributes = &lower[after_name..tag_end];
        let has_src = attributes
            .split(|c: char| c.is_ascii_whitespace() || c == '/')
            .any(|attribute| attribute == "src" || attribute.starts_with("src="));
        if !has_src && close > tag_end + 1 {
            found.push(&html[tag_end + 1..close]);
        }
        at = close;
    }
    found
}

/// How long a response may be cached, by request path and status.
#[must_use]
pub fn cache_control(path: &str, status: StatusCode) -> &'static str {
    if is_photo(path) && (status.is_success() || status == StatusCode::NOT_MODIFIED) {
        // The browser keeps it, but asks each time: without a session it does not get to see it.
        return "private, no-cache";
    }
    if path == "/api" || path.starts_with("/api/") {
        // The tiles of the map as well: kept by the browser they would show, after signing out,
        // where somebody has looked.
        "no-store"
    } else if status.is_success() && path.starts_with("/_app/immutable/") {
        IMMUTABLE
    } else {
        // index.html (also served for every app route), the service worker, the
        // manifest and everything else: always revalidate.
        "no-cache"
    }
}

/// `/api/v1/vehicles/<id>/photo`.
fn is_photo(path: &str) -> bool {
    path.strip_prefix("/api/v1/vehicles/")
        .and_then(|rest| rest.strip_suffix("/photo"))
        .is_some_and(|id| !id.is_empty() && !id.contains('/'))
}

fn is_api(path: &str) -> bool {
    path == "/api" || path.starts_with("/api/")
}

/// `same-origin`: no other site learns which page of the app someone came
/// from. The invitation page (its link carries the token in the fragment,
/// which browsers never put into a `Referer`) sends none at all, not even to
/// the app itself. `OpenStreetMap`'s tile server refuses requests that do not name their site,
/// so with its picture other sites get the origin, and no more.
#[must_use]
pub fn referrer_policy(path: &str, picture: MapPicture) -> &'static str {
    if path == "/invite" || path.starts_with("/invite/") {
        "no-referrer"
    } else if picture == MapPicture::Osm {
        "strict-origin-when-cross-origin"
    } else {
        "same-origin"
    }
}

/// Sets the headers on a response (existing values are replaced).
pub fn apply(policy: &SecurityPolicy, path: &str, status: StatusCode, headers: &mut HeaderMap) {
    let picture = policy.picture.get();
    let csp = match &policy.app_csp {
        Some(csp) if !is_api(path) && picture == MapPicture::Osm => &csp.with_osm,
        Some(csp) if !is_api(path) => &csp.own,
        _ => API_CSP,
    };
    set(headers, header::CONTENT_SECURITY_POLICY, csp);
    set(headers, header::CACHE_CONTROL, cache_control(path, status));
    set(headers, header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    set(headers, header::X_FRAME_OPTIONS, "DENY");
    set(
        headers,
        header::REFERRER_POLICY,
        referrer_policy(path, picture),
    );
    set(
        headers,
        HeaderName::from_static("permissions-policy"),
        PERMISSIONS_POLICY,
    );
    set(
        headers,
        HeaderName::from_static("cross-origin-opener-policy"),
        "same-origin",
    );
    set(
        headers,
        HeaderName::from_static("cross-origin-resource-policy"),
        "same-origin",
    );
    if path == "/service-worker.js" {
        // The worker lives at the root and controls the whole app; say so explicitly.
        set(
            headers,
            HeaderName::from_static("service-worker-allowed"),
            "/",
        );
    }
    if policy.hsts {
        set(headers, header::STRICT_TRANSPORT_SECURITY, HSTS);
    }
}

fn set(headers: &mut HeaderMap, name: HeaderName, value: &str) {
    if let Ok(value) = HeaderValue::from_str(value) {
        headers.insert(name, value);
    }
}

pub async fn middleware(
    State(policy): State<SecurityPolicy>,
    request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path().to_owned();
    let mut response = next.run(request).await;
    let status = response.status();
    apply(&policy, &path, status, response.headers_mut());
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = r#"<!doctype html><html><head>
<script src="/a.js"></script></head><body><div><script>
	{ __sveltekit_x = { base: "" }; }
</script></div></body></html>"#;

    #[test]
    fn csp_is_pinned_for_a_fixture() {
        // sha256 of the exact text between <script> and </script> in INDEX.
        assert_eq!(
            app_csp(INDEX),
            "default-src 'self'; script-src 'self' \
             'sha256-/Ch5z0XPJCUwwFDhkk4H/CcZbp3uKpTkkV7OBq+1zn0='; \
             style-src 'self'; img-src 'self' data: blob:; font-src 'self'; \
             connect-src 'self'; worker-src 'self'; manifest-src 'self'; object-src 'none'; \
             base-uri 'none'; form-action 'self'; frame-ancestors 'none'"
        );
    }

    #[test]
    fn external_scripts_get_no_hash_and_inline_ones_each_get_one() {
        assert_eq!(inline_scripts(r#"<script src="/a.js"></script>"#).len(), 0);
        assert_eq!(
            inline_scripts("<script>a()</script><SCRIPT>b()</SCRIPT>"),
            ["a()", "b()"]
        );
        assert_eq!(inline_scripts("<scripts>a()</scripts>").len(), 0);
        assert!(!app_csp("<html></html>").contains("sha256"));
    }

    #[test]
    fn script_hash_matches_the_script_text() {
        let script = "\n\t{ __sveltekit_x = { base: \"\" }; }\n";
        let expected = STANDARD.encode(Sha256::digest(script.as_bytes()));
        assert!(app_csp(INDEX).contains(&format!("'sha256-{expected}'")));
    }

    #[test]
    fn cache_rules() {
        let ok = StatusCode::OK;
        assert_eq!(
            cache_control("/_app/immutable/entry/start.abc.js", ok),
            IMMUTABLE
        );
        assert_eq!(
            cache_control("/_app/immutable/missing.js", StatusCode::NOT_FOUND),
            "no-cache"
        );
        for path in [
            "/",
            "/index.html",
            "/service-worker.js",
            "/manifest.webmanifest",
            "/favicon.svg",
            "/icon-192.png",
            "/icon-maskable-512.png",
            "/apple-touch-icon.png",
            "/_app/version.json",
            "/stops/1",
        ] {
            assert_eq!(cache_control(path, ok), "no-cache", "{path}");
        }
        assert_eq!(cache_control("/api/v1/health", ok), "no-store");
        assert_eq!(
            cache_control("/api/v1/nope", StatusCode::NOT_FOUND),
            "no-store"
        );
        assert_eq!(cache_control("/api", ok), "no-store");
        let tile = "/api/v1/map/13/4289/2871";
        assert_eq!(cache_control(tile, ok), "no-store");
        assert_eq!(cache_control("/api/v1/map", ok), "no-store");
        assert_eq!(cache_control("/apiary", ok), "no-cache");
        let photo = "/api/v1/vehicles/0192/photo";
        assert_eq!(cache_control(photo, ok), "private, no-cache");
        let kept = StatusCode::NOT_MODIFIED;
        assert_eq!(cache_control(photo, kept), "private, no-cache");
        assert_eq!(cache_control(photo, StatusCode::NOT_FOUND), "no-store");
        for other in ["/api/v1/vehicles//photo", "/api/v1/vehicles/1/2/photo"] {
            assert_eq!(cache_control(other, ok), "no-store");
        }
    }

    #[test]
    fn headers_follow_the_policy() {
        let policy = SecurityPolicy {
            app_csp: Some(AppCsp::new("")),
            picture: Arc::default(),
            hsts: true,
        };
        let mut headers = HeaderMap::new();
        apply(&policy, "/", StatusCode::OK, &mut headers);
        assert_eq!(headers[header::CONTENT_SECURITY_POLICY], app_csp(""));
        assert_eq!(headers[header::STRICT_TRANSPORT_SECURITY], HSTS);
        assert_eq!(headers[header::X_FRAME_OPTIONS], "DENY");
        assert_eq!(
            headers["permissions-policy"]
                .to_str()
                .unwrap()
                .matches("geolocation=(self)")
                .count(),
            1
        );

        assert_eq!(headers[header::REFERRER_POLICY], "same-origin");

        let mut api = HeaderMap::new();
        apply(&policy, "/api/v1/health", StatusCode::OK, &mut api);
        assert_eq!(api[header::CONTENT_SECURITY_POLICY], API_CSP);

        let mut invite = HeaderMap::new();
        apply(&policy, "/invite", StatusCode::OK, &mut invite);
        assert_eq!(invite[header::REFERRER_POLICY], "no-referrer");
        assert_eq!(referrer_policy("/invitee", MapPicture::Own), "same-origin");

        let mut worker = HeaderMap::new();
        apply(&policy, "/service-worker.js", StatusCode::OK, &mut worker);
        assert_eq!(worker["service-worker-allowed"], "/");
        assert_eq!(worker[header::CACHE_CONTROL], "no-cache");
        assert!(!headers.contains_key("service-worker-allowed"));

        let plain = SecurityPolicy {
            hsts: false,
            ..policy
        };
        let mut headers = HeaderMap::new();
        apply(&plain, "/", StatusCode::OK, &mut headers);
        assert!(!headers.contains_key(header::STRICT_TRANSPORT_SECURITY));
    }

    #[test]
    fn another_server_is_allowed_only_with_the_live_picture() {
        let picture = Arc::new(ChosenPicture::default());
        let policy = SecurityPolicy {
            app_csp: Some(AppCsp::new(INDEX)),
            picture: Arc::clone(&picture),
            hsts: true,
        };
        let sent = |path: &str| {
            let mut headers = HeaderMap::new();
            apply(&policy, path, StatusCode::OK, &mut headers);
            let text = |name| headers[name].to_str().unwrap().to_owned();
            (
                text(header::CONTENT_SECURITY_POLICY),
                text(header::REFERRER_POLICY),
            )
        };
        for stored in ["none", "own"] {
            picture.set(stored);
            assert_eq!(sent("/"), (app_csp(INDEX), "same-origin".to_owned()));
        }
        picture.set("osm");
        let (csp, referrer) = sent("/");
        assert_eq!(csp.matches(OSM_TILES).count(), 2, "{csp}");
        assert!(csp.contains("connect-src 'self' https://tile.openstreetmap.org;"));
        assert!(csp.contains("img-src 'self' https://tile.openstreetmap.org data: blob:;"));
        assert_eq!(referrer, "strict-origin-when-cross-origin");
        assert_eq!(sent("/invite").1, "no-referrer");
        assert_eq!(sent("/api/v1/map").0, API_CSP);
    }
}
