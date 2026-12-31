//! Cross-site request checks for state-changing API requests.
//!
//! - A request that is not `GET` or `HEAD` and carries the session cookie must
//!   have `Sec-Fetch-Site: same-origin` or, if that header is missing, an
//!   `Origin` equal to `PUBLIC_URL`.
//! - Stricter than that, without breaking anything: whenever a browser says the
//!   request is cross-site (`Sec-Fetch-Site` other than `same-origin`, or a
//!   foreign `Origin`), it is refused even without a cookie. This also stops
//!   login CSRF (being signed in to someone else's account).
//! - Bodies must be `application/json`. HTML forms cannot send that, and a
//!   cross-site `fetch` with it needs a CORS preflight, which never succeeds:
//!   no CORS headers are ever sent.
//! - One route takes pictures instead, [`PHOTO_ROUTE`]. Neither can a form send these types, nor any page with the method
//!   `PUT` without that preflight.
//! - No CSRF tokens: the checks above need no state in the page.
//! - One route is exempt, [`UNSUBSCRIBE_ROUTE`]: a mail provider calls it for a person (RFC 8058), without a
//!   cookie and with a form as body. It never looks at who is signed in; the token in its path is all that
//!   counts.
//! - Requests with a bearer token and no cookie will be exempt (API tokens, M3):
//!   no browser adds a bearer token by itself.

use axum::{
    extract::{MatchedPath, Request, State},
    http::{HeaderMap, HeaderValue, Method, header},
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::{error::ApiError, web::AppState};

/// Ends the mails of one channel with one click in a mail program.
pub const UNSUBSCRIBE_ROUTE: &str = "/api/v1/channels/unsubscribe/{token}";

/// Takes a picture as its body.
pub const PHOTO_ROUTE: &str = "/api/v1/vehicles/{vehicle_id}/photo";
const PICTURE_TYPES: [&str; 2] = ["image/jpeg", "image/png"];

/// Whether these checks do not apply to the route.
fn is_exempt(method: &Method, route: Option<&str>) -> bool {
    *method == Method::POST && route == Some(UNSUBSCRIBE_ROUTE)
}

/// Why a request was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    CrossSite,
    NotJson,
}

/// The decision for one request; pure, so the unit tests cover every case.
pub fn check(
    method: &Method,
    headers: &HeaderMap,
    public_url: &str,
    has_session_cookie: bool,
    picture: bool,
) -> Result<(), Refusal> {
    if *method == Method::GET || *method == Method::HEAD {
        return Ok(());
    }
    let fetch_site = headers.get("sec-fetch-site").map(HeaderValue::as_bytes);
    let origin = headers.get(header::ORIGIN).map(HeaderValue::as_bytes);
    match (fetch_site, origin) {
        (Some(site), _) if site != b"same-origin" => return Err(Refusal::CrossSite),
        (None, Some(origin)) if origin != public_url.as_bytes() => {
            return Err(Refusal::CrossSite);
        }
        // A browser that sends neither header is too old to trust with a cookie.
        (None, None) if has_session_cookie => return Err(Refusal::CrossSite),
        _ => {}
    }
    check_body_type(headers, picture)
}

/// `application/json` (parameters such as `charset` allowed), or no body at all; with `picture` one of its types as well.
fn check_body_type(headers: &HeaderMap, picture: bool) -> Result<(), Refusal> {
    let ok = if let Some(value) = headers.get(header::CONTENT_TYPE) {
        let essence = value
            .to_str()
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        essence.eq_ignore_ascii_case("application/json")
            || (picture
                && PICTURE_TYPES
                    .iter()
                    .any(|kind| essence.eq_ignore_ascii_case(kind)))
    } else {
        headers
            .get(header::CONTENT_LENGTH)
            .is_none_or(|length| length.as_bytes() == b"0")
            && !headers.contains_key(header::TRANSFER_ENCODING)
    };
    if ok { Ok(()) } else { Err(Refusal::NotJson) }
}

/// Middleware on the whole API.
pub async fn middleware(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let route = request.extensions().get::<MatchedPath>();
    if is_exempt(request.method(), route.map(MatchedPath::as_str)) {
        return next.run(request).await;
    }
    let picture = *request.method() == Method::PUT
        && route.is_some_and(|route| route.as_str() == PHOTO_ROUTE);
    let has_cookie = state.auth.cookie.present(request.headers());
    match check(
        request.method(),
        request.headers(),
        &state.config.public_url,
        has_cookie,
        picture,
    ) {
        Ok(()) => next.run(request).await,
        Err(Refusal::CrossSite) => ApiError::CrossSite.into_response(),
        Err(Refusal::NotJson) => ApiError::UnsupportedMediaType.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://gefuel.example.org";

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.append(*name, HeaderValue::from_str(value).unwrap());
        }
        map
    }

    fn post(pairs: &[(&'static str, &str)], cookie: bool) -> Result<(), Refusal> {
        check(&Method::POST, &headers(pairs), URL, cookie, false)
    }

    const JSON: (&str, &str) = ("content-type", "application/json");

    #[test]
    fn reads_are_never_checked() {
        let cross = headers(&[
            ("sec-fetch-site", "cross-site"),
            ("content-type", "text/plain"),
        ]);
        assert_eq!(check(&Method::GET, &cross, URL, true, false), Ok(()));
        assert_eq!(check(&Method::HEAD, &cross, URL, true, false), Ok(()));
    }

    #[test]
    fn one_route_is_exempt_and_only_its_post() {
        assert!(is_exempt(&Method::POST, Some(UNSUBSCRIBE_ROUTE)));
        for (method, route) in [
            (Method::GET, Some(UNSUBSCRIBE_ROUTE)),
            (Method::DELETE, Some(UNSUBSCRIBE_ROUTE)),
            (Method::POST, Some("/api/v1/channels/unsubscribe")),
            (Method::POST, Some("/api/v1/me/channels/{kind}")),
            (Method::POST, Some("/api/v1/auth/login")),
            (Method::POST, None),
        ] {
            assert!(!is_exempt(&method, route), "{method} {route:?}");
        }
    }

    #[test]
    fn same_origin_passes() {
        assert_eq!(
            post(&[("sec-fetch-site", "same-origin"), JSON], true),
            Ok(())
        );
        assert_eq!(post(&[("origin", URL), JSON], true), Ok(()));
    }

    #[test]
    fn cross_site_is_refused_with_or_without_cookie() {
        for site in ["cross-site", "same-site", "none", ""] {
            for cookie in [true, false] {
                assert_eq!(
                    post(&[("sec-fetch-site", site), JSON], cookie),
                    Err(Refusal::CrossSite),
                    "{site} {cookie}"
                );
            }
        }
        for origin in [
            "https://evil.example",
            "null",
            "https://gefuel.example.org.evil.example",
            "http://gefuel.example.org",
            "https://gefuel.example.org:443",
            "https://GEFUEL.example.org/",
        ] {
            assert_eq!(
                post(&[("origin", origin), JSON], true),
                Err(Refusal::CrossSite),
                "{origin}"
            );
        }
        // Sec-Fetch-Site wins over a matching Origin.
        assert_eq!(
            post(
                &[("sec-fetch-site", "cross-site"), ("origin", URL), JSON],
                true
            ),
            Err(Refusal::CrossSite)
        );
    }

    #[test]
    fn neither_header_needs_no_cookie() {
        assert_eq!(post(&[JSON], true), Err(Refusal::CrossSite));
        assert_eq!(
            post(&[JSON], false),
            Ok(()),
            "non-browser client without a cookie"
        );
    }

    #[test]
    fn bodies_must_be_json() {
        let same = ("sec-fetch-site", "same-origin");
        for kind in [
            "text/plain",
            "application/x-www-form-urlencoded",
            "multipart/form-data; boundary=x",
            "application/json-patch+json",
            "text/json",
            "",
        ] {
            assert_eq!(
                post(&[same, ("content-type", kind)], true),
                Err(Refusal::NotJson),
                "{kind}"
            );
        }
        assert_eq!(
            post(
                &[same, ("content-type", "Application/JSON; charset=utf-8")],
                true
            ),
            Ok(())
        );
        // No content type: only without a body.
        assert_eq!(post(&[same], true), Ok(()));
        assert_eq!(post(&[same, ("content-length", "0")], true), Ok(()));
        assert_eq!(
            post(&[same, ("content-length", "2")], true),
            Err(Refusal::NotJson)
        );
        assert_eq!(
            post(&[same, ("transfer-encoding", "chunked")], true),
            Err(Refusal::NotJson)
        );
    }

    /// The one route that takes pictures: only their two types, and only from the app's own page.
    #[test]
    fn a_picture_is_taken_where_one_is_expected() {
        let put = |kind: &str, site: &str, picture: bool| {
            let pairs = [("sec-fetch-site", site), ("content-type", kind)];
            check(&Method::PUT, &headers(&pairs), URL, true, picture)
        };
        for kind in ["image/jpeg", "Image/PNG"] {
            assert_eq!(put(kind, "same-origin", true), Ok(()));
            assert_eq!(put(kind, "same-origin", false), Err(Refusal::NotJson));
            assert_eq!(put(kind, "cross-site", true), Err(Refusal::CrossSite));
        }
        for kind in [
            "image/webp",
            "image/svg+xml",
            "text/plain",
            "multipart/form-data",
        ] {
            assert_eq!(put(kind, "same-origin", true), Err(Refusal::NotJson));
        }
    }
}
