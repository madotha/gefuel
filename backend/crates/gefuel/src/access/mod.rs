//! Authorization: the one place that decides who may call what.
//!
//! - Every `/api/v1` route is in one of three routers: `public` (a short,
//!   explicit list), `authenticated`, `admin` (under `/api/v1/admin/`).
//! - [`guard`], a layer on the whole API, finds the principal and refuses
//!   anything not in the public list without one (401), anything under
//!   `/api/v1/admin/` for non-admins (403), and anything but changing the
//!   password and logging out for a session that must change its password
//!   (403 `password_change_required`). A route added without thinking about
//!   access is therefore closed, not open.
//! - A session waiting for its TOTP code (`totp_pending`) is no principal, so
//!   it is refused everywhere but on public routes and [`PENDING_SESSION_ROUTES`]
//!   (logout, to end it); the guard hands it to the handlers as
//!   `auth::PendingSession`, and only `POST /auth/totp` and logout use it.
//! - Handlers get access through extractor types, so the check is also in the
//!   function signature: [`CurrentUser`], [`AdminUser`], and
//!   [`vehicle::VehicleAccess`] for everything below `/vehicles/{vehicle_id}`.
//! - The test `tests/server/access.rs` walks every route of the `OpenAPI` document and
//!   compares the public list against a fixed list.

pub mod vehicle;

use std::{
    collections::BTreeSet,
    future::{Future, ready},
    sync::Arc,
};

use axum::{
    extract::{FromRequestParts, MatchedPath, Request, State},
    http::{Method, header, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::{
    auth::{self, Lookup, Principal, access_key, throttle::Requester},
    client_ip::ClientIp,
    error::ApiError,
    web::AppState,
};

/// All API routes live below this prefix.
pub const API_PREFIX: &str = "/api/v1";
/// Admin routes: only instance admins.
pub const ADMIN_PREFIX: &str = "/api/v1/admin/";
/// The tiles of the map have rate limits of their own.
const TILE_ROUTE: &str = "/api/v1/map/{z}/{x}/{y}";
/// What a session with `must_change_password` may still call.
pub const PASSWORD_CHANGE_ROUTES: &[(&str, &str)] = &[
    ("POST", "/api/v1/me/password"),
    ("POST", "/api/v1/auth/logout"),
];

/// What a session waiting for its TOTP code may call besides the public
/// routes: logout ("Back" on the code step ends the password step).
pub const PENDING_SESSION_ROUTES: &[(&str, &str)] = &[("POST", "/api/v1/auth/logout")];

/// The routes that need no principal, as (method, full route template). Built
/// from the `public` router, so the list and the routes cannot drift apart.
#[derive(Debug, Clone, Default)]
pub struct Policy {
    public: BTreeSet<(String, String)>,
}

impl Policy {
    #[must_use]
    pub fn new(public: impl IntoIterator<Item = (String, String)>) -> Self {
        Self {
            public: public.into_iter().collect(),
        }
    }

    /// The public list, for the tests and the documentation.
    pub fn public(&self) -> impl Iterator<Item = (&str, &str)> {
        self.public.iter().map(|(m, p)| (m.as_str(), p.as_str()))
    }

    fn is_public(&self, method: &Method, route: &str) -> bool {
        // HEAD is answered by GET routes and changes nothing either.
        let method = if *method == Method::HEAD {
            "GET"
        } else {
            method.as_str()
        };
        self.public
            .iter()
            .any(|(m, p)| m.as_str() == method && p.as_str() == route)
    }

    /// The decision for one request. `route` is the matched route template;
    /// `None` when no route matched (the request ends as a 404 without
    /// running any handler).
    pub fn decide(
        &self,
        method: &Method,
        route: Option<&str>,
        principal: Option<&Principal>,
    ) -> Result<(), ApiError> {
        let Some(route) = route else {
            return Ok(());
        };
        if self.is_public(method, route) {
            return Ok(());
        }
        let principal = principal.ok_or(ApiError::Unauthorized)?;
        if let Principal::Key(key) = principal {
            return if key.kind.allows(method, route) {
                Ok(())
            } else {
                Err(ApiError::Forbidden)
            };
        }
        if principal.must_change_password()
            && !PASSWORD_CHANGE_ROUTES
                .iter()
                .any(|(m, p)| *m == method.as_str() && *p == route)
        {
            return Err(ApiError::PasswordChangeRequired);
        }
        // Only with a key.
        if route == access_key::WIDGET_ROUTE {
            return Err(ApiError::Forbidden);
        }
        if route.starts_with(ADMIN_PREFIX) && !principal.is_admin() {
            return Err(ApiError::Forbidden);
        }
        Ok(())
    }
}

/// State of the [`guard`] layer.
#[derive(Clone)]
pub struct GuardState {
    pub app: AppState,
    pub policy: Arc<Policy>,
}

/// The layer on the whole API (after the cross-site check): client IP, session
/// lookup, general rate limit, then [`Policy::decide`]. Puts the [`Principal`]
/// and the [`ClientIp`] into the request. A cookie that does not lead to a live
/// session is removed in the response.
pub async fn guard(State(guard): State<GuardState>, mut request: Request, next: Next) -> Response {
    let state = &guard.app;
    let client = ClientIp::resolve(&request, &state.config.trusted_proxies);
    request.extensions_mut().insert(client);
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map(|path| path.as_str().to_owned());
    let limiters = &state.auth.limiters;
    let tile = route.as_deref() == Some(TILE_ROUTE);
    // Before any database work: made-up cookies must not buy unlimited lookups.
    let within = if tile {
        limiters.check_tiles_network(client.network())
    } else {
        limiters.check_network(client.network())
    };
    if let Err(error) = within {
        return error.into_response();
    }

    let cookie = state.auth.cookie;
    let key = access_key::from_headers(request.headers(), cookie.present(request.headers()));
    let lookup = match (key, cookie.read(request.headers())) {
        (Err(error), _) => Err(error),
        (Ok(Some(key)), _) => auth::lookup_key(state, &key).await,
        (Ok(None), Some(token)) => auth::lookup(state, &token.hash()).await,
        (Ok(None), None) => Ok(Lookup::None),
    };
    let lookup = match lookup {
        Ok(lookup) => lookup,
        Err(error) => return error.into_response(),
    };
    let stale_cookie = matches!(lookup, Lookup::None) && cookie.present(request.headers());
    let (principal, pending) = match lookup {
        Lookup::Active(principal) => (Some(principal), None),
        Lookup::Pending(pending) => (None, Some(pending)),
        Lookup::None => (None, None),
    };

    let requester = principal
        .as_ref()
        .and_then(Principal::session_id)
        .map_or(Requester::Network(client.network()), Requester::Session);
    let pending_allowed = pending.is_some()
        && route.as_deref().is_some_and(|route| {
            PENDING_SESSION_ROUTES
                .iter()
                .any(|(m, p)| *m == request.method().as_str() && *p == route)
        });
    let within = if let Some(key) = principal.as_ref().and_then(Principal::key) {
        limiters.check_access_key(key.key_id)
    } else if tile {
        limiters.check_tiles(requester)
    } else {
        limiters.check_general(requester)
    };
    let decision = within.and_then(|()| {
        if pending_allowed {
            return Ok(());
        }
        guard
            .policy
            .decide(request.method(), route.as_deref(), principal.as_ref())
    });

    let mut response = match decision {
        Ok(()) => {
            if let Some(principal) = principal {
                request.extensions_mut().insert(principal);
            }
            // Acts for nobody: only the TOTP step and logout read it.
            if let Some(pending) = pending {
                request.extensions_mut().insert(pending);
            }
            next.run(request).await
        }
        Err(error) => error.into_response(),
    };
    if stale_cookie && !response.headers().contains_key(header::SET_COOKIE) {
        response
            .headers_mut()
            .append(header::SET_COOKIE, cookie.clear());
    }
    response
}

/// A signed-in user. Handlers that take it cannot run without a principal.
#[derive(Debug, Clone)]
pub struct CurrentUser(pub Principal);

impl CurrentUser {
    #[must_use]
    pub fn id(&self) -> uuid::Uuid {
        self.0.user_id()
    }

    fn from_parts(parts: &Parts) -> Result<Self, ApiError> {
        let principal = parts
            .extensions
            .get::<Principal>()
            .cloned()
            .ok_or(ApiError::Unauthorized)?;
        // The guard enforces this already; checked again so an extractor never
        // hands out a principal that may only change its password.
        if principal.must_change_password() {
            let allowed = parts.extensions.get::<MatchedPath>().is_some_and(|route| {
                PASSWORD_CHANGE_ROUTES
                    .iter()
                    .any(|(m, p)| *m == parts.method.as_str() && *p == route.as_str())
            });
            if !allowed {
                return Err(ApiError::PasswordChangeRequired);
            }
        }
        Ok(Self(principal))
    }
}

impl<S: Send + Sync> FromRequestParts<S> for CurrentUser {
    type Rejection = ApiError;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        ready(Self::from_parts(parts))
    }
}

/// A signed-in instance admin.
#[derive(Debug, Clone)]
pub struct AdminUser(pub CurrentUser);

impl<S: Send + Sync> FromRequestParts<S> for AdminUser {
    type Rejection = ApiError;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        ready(CurrentUser::from_parts(parts).and_then(|user| {
            if user.0.is_admin() {
                Ok(Self(user))
            } else {
                Err(ApiError::Forbidden)
            }
        }))
    }
}

impl<S: Send + Sync> FromRequestParts<S> for ClientIp {
    type Rejection = ApiError;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        ready(
            parts
                .extensions
                .get::<Self>()
                .copied()
                .ok_or_else(|| ApiError::Internal("client IP not resolved".into())),
        )
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::auth::{AuthMethod, SessionPrincipal};

    fn principal(admin: bool, must_change: bool) -> Principal {
        Principal::Session(SessionPrincipal {
            session_id: Uuid::nil(),
            user_id: Uuid::nil(),
            username: "u".to_owned(),
            is_admin: admin,
            must_change_password: must_change,
            auth_method: AuthMethod::Password,
            authenticated_at: time::OffsetDateTime::UNIX_EPOCH,
            looked_up_at: time::OffsetDateTime::UNIX_EPOCH,
        })
    }

    fn policy() -> Policy {
        Policy::new([("GET".to_owned(), "/api/v1/health".to_owned())])
    }

    fn code(result: Result<(), ApiError>) -> &'static str {
        result.err().map_or("ok", |error| error.code())
    }

    #[test]
    fn deny_by_default() {
        let policy = policy();
        let get = Method::GET;
        // A route nobody listed is closed without a principal.
        assert_eq!(
            code(policy.decide(&get, Some("/api/v1/new-thing"), None)),
            "unauthorized"
        );
        assert_eq!(
            code(policy.decide(&get, Some("/api/v1/health"), None)),
            "ok"
        );
        assert_eq!(
            code(policy.decide(&Method::HEAD, Some("/api/v1/health"), None)),
            "ok"
        );
        // Public is per method.
        assert_eq!(
            code(policy.decide(&Method::POST, Some("/api/v1/health"), None)),
            "unauthorized"
        );
        // No route: a 404 follows, no handler runs.
        assert_eq!(code(policy.decide(&get, None, None)), "ok");
    }

    #[test]
    fn admin_routes_need_an_admin() {
        let policy = policy();
        let route = Some("/api/v1/admin/anything");
        let user = principal(false, false);
        let admin = principal(true, false);
        assert_eq!(
            code(policy.decide(&Method::GET, route, None)),
            "unauthorized"
        );
        assert_eq!(
            code(policy.decide(&Method::GET, route, Some(&user))),
            "forbidden"
        );
        assert_eq!(code(policy.decide(&Method::GET, route, Some(&admin))), "ok");
        // The prefix, not a look-alike.
        assert_eq!(
            code(policy.decide(&Method::GET, Some("/api/v1/administrators"), Some(&user))),
            "ok"
        );
    }

    #[test]
    fn must_change_password_allows_only_two_routes() {
        let policy = policy();
        let pending = principal(true, true);
        let p = Some(&pending);
        assert_eq!(
            code(policy.decide(&Method::POST, Some("/api/v1/me/password"), p)),
            "ok"
        );
        assert_eq!(
            code(policy.decide(&Method::POST, Some("/api/v1/auth/logout"), p)),
            "ok"
        );
        assert_eq!(
            code(policy.decide(&Method::GET, Some("/api/v1/me"), p)),
            "password_change_required"
        );
        assert_eq!(
            code(policy.decide(&Method::GET, Some("/api/v1/admin/audit-log"), p)),
            "password_change_required"
        );
        // Public routes stay public.
        assert_eq!(
            code(policy.decide(&Method::GET, Some("/api/v1/health"), p)),
            "ok"
        );
    }
}
