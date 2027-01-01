//! Single sign-on: signing in through the identity provider, and linking an
//! identity of the provider to one's account (`/auth/oidc`, `/me/oidc`).
//!
//! - `POST /auth/oidc/start` and `POST /me/oidc/link` are ordinary same-origin
//!   JSON requests (the cross-site check applies). They store the flow
//!   (`state`, nonce, PKCE verifier, where to go next) and set the flow
//!   cookie, then the page sends the browser to the provider.
//! - `GET /auth/oidc/callback` is the provider's redirect back: a top-level
//!   navigation from another site, so it carries no `Origin` and
//!   `Sec-Fetch-Site: cross-site`, like any link. It is protected by the
//!   `state` (256 random bits, single use, 10 minutes) together with the flow
//!   cookie (`SameSite=Lax`, sent on such a navigation): the state must belong
//!   to a flow this browser started. A callback link made for another browser
//!   finds nothing (no login CSRF). It answers with a redirect into the app.
//! - A login through the provider does not ask for Gefuel's TOTP. It counts
//!   as step-up only if the provider says the person signed in there just now
//!   (`auth_time`): a silent sign-in with an old session at the provider does
//!   not.
//! - An identity is linked only by its user, in the settings (with step-up and
//!   a new sign-in at the provider); never by matching email addresses.
//! - A user can confirm who they are at the provider instead of typing the
//!   password (`POST /me/oidc/reauthenticate`): needed by users without one.
//! - A person with an invitation can create their account through the
//!   provider (`POST /invitations/accept/oidc`, purpose `signup`): the flow
//!   keeps the invitation and the chosen username; the callback creates the
//!   account and links the identity. With `OIDC_SIGNUP=open`, a sign-in with
//!   an identity that is linked to nobody creates an account too.

use axum::{
    Extension, Json,
    extract::{Query, State, rejection::QueryRejection},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    access::CurrentUser,
    api::{
        auth_routes::open_session,
        extract::{ApiJson, ApiPath},
        invitations::{check_display_name, use_up},
    },
    auth::username,
    auth::{
        AuthMethod, PasswordLogin, Principal, SessionState,
        attempt::{self, Kind},
        oidc::{Freshness, OidcError, Verified},
        session::{ABSOLUTE_LIFETIME, Token, short_user_agent},
    },
    client_ip::ClientIp,
    config::OidcSignup,
    db::{self, audit::Action},
    error::{ApiError, ProblemDoc},
    web::AppState,
};

/// Where to send the browser: the provider's sign-in page.
#[derive(Debug, Serialize, ToSchema)]
pub struct AuthorizationRedirect {
    pub authorization_url: String,
}

/// What a flow is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Purpose {
    /// Sign in (no one is signed in yet, or someone else is).
    Login,
    /// Link an identity to the signed-in user.
    Link,
    /// The signed-in user confirms who they are (step-up).
    Reauth,
    /// A person with an invitation creates their account.
    Signup,
}

impl Purpose {
    fn as_str(self) -> &'static str {
        match self {
            Self::Login => "login",
            Self::Link => "link",
            Self::Reauth => "reauth",
            Self::Signup => "signup",
        }
    }

    fn parse(stored: &str) -> Self {
        match stored {
            "link" => Self::Link,
            "reauth" => Self::Reauth,
            "signup" => Self::Signup,
            _ => Self::Login,
        }
    }

    /// Linking, step-up and sign-up need a new sign-in at the provider: the
    /// person at the keyboard proves who they are, not an old session at the
    /// provider (a shared computer).
    fn freshness(self) -> Freshness {
        match self {
            Self::Login => Freshness::Any,
            Self::Link | Self::Reauth | Self::Signup => Freshness::NewSignIn,
        }
    }
}

/// Starts a flow: stores it and answers with the provider's address and the
/// flow cookie.
async fn begin(
    state: &AppState,
    return_to: &'static str,
    purpose: Purpose,
    user_id: Option<Uuid>,
    signup: Option<db::oidc::Signup<'_>>,
) -> Result<Response, ApiError> {
    let oidc = state.oidc.as_ref().ok_or(ApiError::NotFound)?;
    let started = oidc.start(purpose.freshness()).await.map_err(|error| {
        tracing::warn!(%error, "single sign-on: provider unavailable");
        ApiError::OidcUnavailable
    })?;
    let browser = Token::generate();
    db::oidc::create_flow(
        &state.pool,
        &db::oidc::NewFlow {
            state_hash: &sha256(started.state.expose()),
            browser_hash: &browser.hash(),
            nonce: started.nonce.expose(),
            pkce_verifier: started.pkce_verifier.expose(),
            return_to,
            purpose: purpose.as_str(),
            user_id,
            signup,
        },
    )
    .await?;
    let cookie = state.auth.flow_cookie.set(
        &browser,
        time::Duration::minutes(i64::from(db::oidc::FLOW_LIFETIME_MINUTES)),
    );
    Ok((
        [(header::SET_COOKIE, cookie)],
        Json(AuthorizationRedirect {
            authorization_url: started.url,
        }),
    )
        .into_response())
}

fn sha256(value: &str) -> Vec<u8> {
    Sha256::digest(value.as_bytes()).to_vec()
}

/// Starts a sign-in through the identity provider. The answer names the
/// provider's sign-in page; the browser goes there (a top-level navigation)
/// and comes back to `GET /auth/oidc/callback`. Sets the flow cookie (10
/// minutes).
#[utoipa::path(
    post,
    path = "/auth/oidc/start",
    tag = "auth",
    responses(
        (status = 200, description = "Go to `authorization_url`; sets the flow cookie", body = AuthorizationRedirect),
        (status = 404, description = "`not_found`: single sign-on is not configured", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit; see `Retry-After`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 503, description = "`oidc_unavailable`: the identity provider cannot be reached", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn start(State(state): State<AppState>, client: ClientIp) -> Result<Response, ApiError> {
    if state.oidc.is_none() {
        return Err(ApiError::NotFound);
    }
    // Each start makes a request to the provider: limited like a login.
    attempt::limit(&state, client, Kind::Oidc).await?;
    begin(&state, "/", Purpose::Login, None, None).await
}

/// Starts a sign-up through the provider with an invitation (checked by the
/// caller, along with the username). The callback creates the account; until
/// then the invitation stays open. Errors return to `/invite`.
pub(crate) async fn begin_signup(
    state: &AppState,
    invitation_id: Uuid,
    username: &str,
    display_name: Option<&str>,
) -> Result<Response, ApiError> {
    begin(
        state,
        "/invite",
        Purpose::Signup,
        None,
        Some(db::oidc::Signup {
            invitation_id,
            username,
            display_name,
        }),
    )
    .await
}

/// What the provider sends back. Unknown parameters (such as
/// `session_state`) are ignored.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CallbackQuery {
    /// The authorization code (success).
    pub code: Option<String>,
    /// The `state` of the flow.
    pub state: Option<String>,
    /// Set by the provider when the sign-in did not happen (e.g. `access_denied`).
    pub error: Option<String>,
    /// The provider's issuer (RFC 9207); must be the configured one when present.
    pub iss: Option<String>,
}

/// Why a callback did not sign anyone in; the app shows a text for it
/// (`?oidc_error=<code>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refused {
    /// No live flow with this state for this browser (expired, used, made
    /// for another browser, or the cookie is missing).
    InvalidState,
    /// The provider says the sign-in did not happen (cancelled, refused).
    Denied,
    /// The code was refused or the ID token did not pass a check.
    Failed,
    /// The provider cannot be reached.
    Unavailable,
    /// The identity is not linked to any (enabled) account.
    NotLinked,
    /// Linking: the identity belongs to another account.
    AlreadyLinked,
    /// Linking or step-up: the session that started it has ended.
    SignedOut,
    /// Step-up: the provider vouched for an identity that is not one of the
    /// user's.
    OtherIdentity,
    /// Sign-up: the invitation was used, revoked or expired meanwhile.
    InvitationInvalid,
    /// Sign-up: someone took the username meanwhile.
    UsernameTaken,
}

impl Refused {
    fn code(self) -> &'static str {
        match self {
            Self::InvalidState => "invalid_state",
            Self::Denied => "denied",
            Self::Failed => "failed",
            Self::Unavailable => "unavailable",
            Self::NotLinked => "not_linked",
            Self::AlreadyLinked => "already_linked",
            Self::SignedOut => "signed_out",
            Self::OtherIdentity => "other_identity",
            Self::InvitationInvalid => "invitation_invalid",
            Self::UsernameTaken => "username_taken",
        }
    }
}

/// The end of a callback: where the browser goes, and the session cookie of
/// a new session, if any.
struct Outcome {
    location: String,
    session: Option<Token>,
}

/// The provider's redirect back after the sign-in. Always answers with a
/// redirect into the app and removes the flow cookie: to `/` (or the page the
/// flow started from) when signed in, with `?oidc=linked` after linking, and
/// with `?oidc=reauthenticated` after a step-up, and with `?oidc_error=<code>`
/// when not (`invalid_state`, `denied`, `failed`, `unavailable`, `not_linked`,
/// `already_linked`, `signed_out`, `other_identity`; a sign-up with an
/// invitation also `invitation_invalid`, `username_taken`, and returns to
/// `/invite`). A sign-in or sign-up gets a new session (new ID) and no TOTP
/// step; linking replaces the current session with a new one (same step-up
/// time).
#[utoipa::path(
    get,
    path = "/auth/oidc/callback",
    tag = "auth",
    params(CallbackQuery),
    responses(
        (status = 303, description = "Into the app (see the description); may set the session cookie, always removes the flow cookie"),
        (status = 404, description = "`not_found`: single sign-on is not configured", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn callback(
    State(state): State<AppState>,
    client: ClientIp,
    principal: Option<Extension<Principal>>,
    headers: HeaderMap,
    query: Result<Query<CallbackQuery>, QueryRejection>,
) -> Result<Response, ApiError> {
    if state.oidc.is_none() {
        return Err(ApiError::NotFound);
    }
    let principal = principal.map(|Extension(principal)| principal);
    // Without a flow, the page to report to depends on whether someone is
    // signed in (a link that went wrong) or not (a login).
    let fallback = if principal.is_some() {
        "/settings"
    } else {
        "/login"
    };
    let outcome = match handle_callback(&state, client, principal, &headers, query).await {
        Ok(outcome) => outcome,
        Err(Failure::Refused(return_to, refused)) => Outcome {
            location: format!(
                "{}?oidc_error={}",
                if return_to == "/" {
                    "/login"
                } else {
                    return_to
                },
                refused.code()
            ),
            session: None,
        },
        Err(Failure::NoFlow(refused)) => Outcome {
            location: format!("{fallback}?oidc_error={}", refused.code()),
            session: None,
        },
        Err(Failure::Error(error)) => return Err(error),
    };
    let location = format!("{}{}", state.config.public_url, outcome.location);
    let mut response = (
        StatusCode::SEE_OTHER,
        [
            (
                header::LOCATION,
                HeaderValue::from_str(&location).map_err(ApiError::internal)?,
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        ],
    )
        .into_response();
    let headers = response.headers_mut();
    headers.append(header::SET_COOKIE, state.auth.flow_cookie.clear());
    if let Some(token) = &outcome.session {
        headers.append(
            header::SET_COOKIE,
            state.auth.cookie.set(token, ABSOLUTE_LIFETIME),
        );
    }
    Ok(response)
}

enum Failure {
    /// The flow was found (and is used up); report on its page.
    Refused(&'static str, Refused),
    /// No flow.
    NoFlow(Refused),
    Error(ApiError),
}

impl From<ApiError> for Failure {
    fn from(error: ApiError) -> Self {
        Self::Error(error)
    }
}

impl From<sqlx::Error> for Failure {
    fn from(error: sqlx::Error) -> Self {
        Self::Error(error.into())
    }
}

/// Longest `code` and `state` accepted (they are opaque, but not unbounded).
const MAX_PARAMETER: usize = 2048;

/// The fixed list of pages a flow may return to.
fn return_path(stored: &str) -> &'static str {
    match stored {
        "/settings" => "/settings",
        "/setup" => "/setup",
        "/admin" => "/admin",
        "/invite" => "/invite",
        _ => "/",
    }
}

/// A callback without a flow (a forged, replayed or stale link): logged and
/// audited at most once a minute per network, so a flood of such requests
/// does not fill the audit log.
async fn refused_without_flow(
    state: &AppState,
    client: ClientIp,
    user_id: Option<Uuid>,
) -> Result<Outcome, Failure> {
    let network = client.network().to_string();
    if state
        .auth
        .limiters
        .audit_allowed(Action::OidcLoginFailed.as_str(), network.as_bytes())
    {
        return refused(state, user_id, Failure::NoFlow(Refused::InvalidState)).await;
    }
    Err(Failure::NoFlow(Refused::InvalidState))
}

async fn refused(
    state: &AppState,
    user_id: Option<Uuid>,
    failure: Failure,
) -> Result<Outcome, Failure> {
    let reason = match &failure {
        Failure::Refused(_, refused) | Failure::NoFlow(refused) => refused.code(),
        Failure::Error(_) => return Err(failure),
    };
    tracing::warn!(reason, "single sign-on refused");
    db::audit::record(
        &state.pool,
        user_id,
        Action::OidcLoginFailed,
        None,
        json!({ "reason": reason }),
    )
    .await?;
    Err(failure)
}

#[allow(clippy::too_many_lines)] // one flow, read top to bottom
async fn handle_callback(
    state: &AppState,
    client: ClientIp,
    principal: Option<Principal>,
    headers: &HeaderMap,
    query: Result<Query<CallbackQuery>, QueryRejection>,
) -> Result<Outcome, Failure> {
    // No strict rate limit here: every callback that reaches the provider
    // uses up a flow, and starting one is limited. The general limit applies.
    let oidc = state.oidc.as_ref().ok_or(ApiError::NotFound)?;
    let principal_user = principal.as_ref().map(Principal::user_id);
    let Ok(Query(query)) = query else {
        return refused_without_flow(state, client, principal_user).await;
    };
    // The flow: this state, started by this browser, still live. Taken now,
    // so it cannot be used twice, whatever happens next.
    let flow = match (&query.state, state.auth.flow_cookie.read(headers)) {
        (Some(state_param), Some(browser)) if state_param.len() <= MAX_PARAMETER => {
            db::oidc::take_flow(&state.pool, &sha256(state_param), &browser.hash()).await?
        }
        _ => None,
    };
    let Some(flow) = flow else {
        return refused_without_flow(state, client, principal_user).await;
    };
    let return_to = return_path(&flow.return_to);
    let purpose = Purpose::parse(&flow.purpose);
    let fail = |refused: Refused| Failure::Refused(return_to, refused);
    let actor = flow.user_id.or(principal_user);

    if query.error.is_some() {
        return refused(state, actor, fail(Refused::Denied)).await;
    }
    let Some(code) = query.code.filter(|code| code.len() <= MAX_PARAMETER) else {
        return refused(state, actor, fail(Refused::Failed)).await;
    };
    let verified = match oidc
        .finish(
            &code,
            query.iss.as_deref(),
            &flow.pkce_verifier,
            &flow.nonce,
            purpose.freshness(),
        )
        .await
    {
        Ok(verified) => verified,
        Err(error) => {
            tracing::warn!(%error, "single sign-on: callback failed");
            let reason = match error {
                OidcError::Unavailable(_) => Refused::Unavailable,
                OidcError::Exchange(_) | OidcError::InvalidToken(_) => Refused::Failed,
            };
            return refused(state, actor, fail(reason)).await;
        }
    };

    let user_id = match (purpose, flow.user_id) {
        (Purpose::Login, _) => {
            return sign_in(state, client, headers, &verified, return_to).await;
        }
        (Purpose::Signup, _) => {
            let signup = match (flow.invitation_id, flow.signup_username.as_deref()) {
                (Some(invitation_id), Some(username)) => db::oidc::Signup {
                    invitation_id,
                    username,
                    display_name: flow.signup_display_name.as_deref(),
                },
                _ => return refused(state, None, fail(Refused::Failed)).await,
            };
            return sign_up(state, client, headers, &verified, &signup, return_to).await;
        }
        (_, Some(user_id)) => user_id,
        (_, None) => return refused(state, None, fail(Refused::Failed)).await,
    };
    // The user who started the link or step-up must still be the one asking.
    let Some(principal) = principal.filter(|p| p.user_id() == user_id) else {
        return refused(state, Some(user_id), fail(Refused::SignedOut)).await;
    };
    if purpose == Purpose::Reauth {
        reauthenticate(state, &principal, &verified, return_to).await
    } else {
        link(state, &principal, headers, &verified, return_to).await
    }
}

/// A sign-in with a linked identity: a new active session, no TOTP step. Its
/// step-up time is the provider's `auth_time` (none: no step-up).
async fn sign_in(
    state: &AppState,
    client: ClientIp,
    headers: &HeaderMap,
    verified: &Verified,
    return_to: &'static str,
) -> Result<Outcome, Failure> {
    let identity = &verified.identity;
    let linked = db::oidc::find_identity(&state.pool, &identity.issuer, &identity.subject).await?;
    // Never by email or name: an identity that is not linked signs nobody in,
    // unless everyone the provider knows may have an account (`OIDC_SIGNUP=open`).
    let linked = match linked {
        Some(linked) if !linked.disabled => linked,
        None if state.config.oidc.as_ref().map(|oidc| oidc.signup) == Some(OidcSignup::Open) => {
            return sign_up_open(state, client, headers, verified, return_to).await;
        }
        _ => {
            return refused(state, None, Failure::Refused(return_to, Refused::NotLinked)).await;
        }
    };
    let token = Token::generate();
    let mut tx = state.pool.begin().await?;
    // A new session ID at every login (no session fixation).
    if let Some(previous) = state.auth.cookie.read(headers) {
        db::sessions::replace_by_token(&mut *tx, &previous.hash(), linked.user_id).await?;
    }
    db::sessions::purge_expired_of_user(&mut *tx, linked.user_id).await?;
    db::oidc::touch_identity(&mut *tx, linked.identity_id, verified.label.as_deref()).await?;
    db::login_failures::remember_network(&mut tx, linked.user_id, client.network()).await?;
    open_session(
        &state.config,
        &mut tx,
        &token,
        linked.user_id,
        AuthMethod::Oidc,
        headers,
        json!({ "method": AuthMethod::Oidc.as_str() }),
    )
    .await?;
    db::sessions::set_authenticated_at(
        &mut *tx,
        &token.hash(),
        verified.auth_time.unwrap_or(OffsetDateTime::UNIX_EPOCH),
    )
    .await?;
    tx.commit().await?;
    tracing::info!(user_id = %linked.user_id, "login (single sign-on)");
    Ok(Outcome {
        location: return_to.to_owned(),
        session: Some(token),
    })
}

/// Finishes a sign-up with an invitation: creates the account (no password)
/// with the username chosen on the invitation page, links the identity, uses
/// up the invitation and signs the new user in, all in one transaction.
async fn sign_up(
    state: &AppState,
    client: ClientIp,
    headers: &HeaderMap,
    verified: &Verified,
    signup: &db::oidc::Signup<'_>,
    return_to: &'static str,
) -> Result<Outcome, Failure> {
    let identity = &verified.identity;
    let fail = |refused: Refused| Failure::Refused(return_to, refused);
    let mut tx = state.pool.begin().await?;
    // An identity that has an account already is refused (`already_linked`):
    // the person signs in with that account instead of making a second one.
    if db::oidc::find_identity(&mut *tx, &identity.issuer, &identity.subject)
        .await?
        .is_some()
    {
        drop(tx);
        return refused(state, None, fail(Refused::AlreadyLinked)).await;
    }
    let Some(invitation) = db::invitations::lock_open_by_id(&mut tx, signup.invitation_id).await?
    else {
        drop(tx);
        return refused(state, None, fail(Refused::InvitationInvalid)).await;
    };
    // Typed on the invitation page; else the provider's `name` if it passes
    // the same checks; else the username.
    let display_name = signup
        .display_name
        .map(str::to_owned)
        .or_else(|| check_display_name(verified.name.as_deref()).ok().flatten())
        .unwrap_or_else(|| signup.username.to_owned());
    let Some(user_id) = db::users::create(&mut *tx, signup.username, &display_name, None).await?
    else {
        drop(tx);
        return refused(state, None, fail(Refused::UsernameTaken)).await;
    };
    if db::oidc::link(
        &mut *tx,
        user_id,
        &identity.issuer,
        &identity.subject,
        verified.label.as_deref(),
    )
    .await?
    .is_none()
    {
        drop(tx);
        return refused(state, None, fail(Refused::AlreadyLinked)).await;
    }
    use_up(&mut tx, &invitation, user_id, "oidc").await?;
    let token = new_oidc_session(state, &mut tx, client, headers, verified, user_id).await?;
    tx.commit().await?;
    tracing::info!(%user_id, "sign-up with an invitation (single sign-on)");
    Ok(Outcome {
        location: "/".to_owned(),
        session: Some(token),
    })
}

/// `OIDC_SIGNUP=open`: an identity that is linked to nobody gets a new
/// account (no password, no admin) at its first sign-in. The username comes
/// from the provider's `preferred_username` or email (made valid, with a
/// number appended while it is taken); the display name from its `name`.
async fn sign_up_open(
    state: &AppState,
    client: ClientIp,
    headers: &HeaderMap,
    verified: &Verified,
    return_to: &'static str,
) -> Result<Outcome, Failure> {
    let identity = &verified.identity;
    let base = username::suggest(verified.label.as_deref());
    let mut tx = state.pool.begin().await?;
    let mut created = None;
    for attempt in 1..=MAX_USERNAME_ATTEMPTS {
        // A reserved name (`admin`, `support`, …) gets a number right away.
        let candidate = if attempt == 1 && !username::is_reserved(&base) {
            base.clone()
        } else {
            format!("{base}-{}", attempt.max(2))
        };
        let display_name = verified.name.as_deref().unwrap_or(&candidate).to_owned();
        if let Some(id) = db::users::create(&mut *tx, &candidate, &display_name, None).await? {
            created = Some(id);
            break;
        }
    }
    let Some(user_id) = created else {
        drop(tx);
        return refused(
            state,
            None,
            Failure::Refused(return_to, Refused::UsernameTaken),
        )
        .await;
    };
    if db::oidc::link(
        &mut *tx,
        user_id,
        &identity.issuer,
        &identity.subject,
        verified.label.as_deref(),
    )
    .await?
    .is_none()
    {
        // Linked by a concurrent sign-in of the same person: sign in again.
        drop(tx);
        return refused(state, None, Failure::Refused(return_to, Refused::Failed)).await;
    }
    db::audit::record(
        &mut *tx,
        Some(user_id),
        Action::UserSignedUp,
        Some(("user", user_id)),
        json!({ "via": "oidc" }),
    )
    .await?;
    let token = new_oidc_session(state, &mut tx, client, headers, verified, user_id).await?;
    tx.commit().await?;
    tracing::info!(%user_id, "sign-up (single sign-on, open)");
    Ok(Outcome {
        location: return_to.to_owned(),
        session: Some(token),
    })
}

/// Usernames tried for an account made at the first sign-in (`name`,
/// `name-2`, ...).
const MAX_USERNAME_ATTEMPTS: u32 = 20;

/// The session of a new account made through the provider: the cookie's old
/// session ends, the network becomes known, the step-up time is the
/// provider's `auth_time`.
async fn new_oidc_session(
    state: &AppState,
    tx: &mut sqlx::PgConnection,
    client: ClientIp,
    headers: &HeaderMap,
    verified: &Verified,
    user_id: Uuid,
) -> Result<Token, ApiError> {
    let token = Token::generate();
    if let Some(previous) = state.auth.cookie.read(headers) {
        db::sessions::replace_by_token(&mut *tx, &previous.hash(), user_id).await?;
    }
    db::login_failures::remember_network(&mut *tx, user_id, client.network()).await?;
    db::oidc::touch_identity_of(&mut *tx, user_id).await?;
    open_session(
        &state.config,
        &mut *tx,
        &token,
        user_id,
        AuthMethod::Oidc,
        headers,
        json!({ "method": AuthMethod::Oidc.as_str() }),
    )
    .await?;
    db::sessions::set_authenticated_at(
        &mut *tx,
        &token.hash(),
        verified.auth_time.unwrap_or(OffsetDateTime::UNIX_EPOCH),
    )
    .await?;
    Ok(token)
}

/// Links the identity to the signed-in user and replaces their session with a
/// new one (new ID, the old step-up time). An identity that is the user's
/// already changes nothing (only its label).
async fn link(
    state: &AppState,
    principal: &Principal,
    headers: &HeaderMap,
    verified: &Verified,
    return_to: &'static str,
) -> Result<Outcome, Failure> {
    let identity = &verified.identity;
    let label = verified.label.as_deref();
    let user_id = principal.user_id();
    let linked_location = format!("{return_to}?oidc=linked");
    let mut tx = state.pool.begin().await?;
    match db::oidc::find_identity(&mut *tx, &identity.issuer, &identity.subject).await? {
        Some(linked) if linked.user_id != user_id => {
            drop(tx);
            return refused(
                state,
                Some(user_id),
                Failure::Refused(return_to, Refused::AlreadyLinked),
            )
            .await;
        }
        Some(linked) => {
            db::oidc::touch_label(&mut *tx, linked.identity_id, label).await?;
            tx.commit().await?;
            return Ok(Outcome {
                location: linked_location,
                session: None,
            });
        }
        None => {
            if db::oidc::link(
                &mut *tx,
                user_id,
                &identity.issuer,
                &identity.subject,
                label,
            )
            .await?
            .is_none()
            {
                drop(tx);
                return refused(
                    state,
                    Some(user_id),
                    Failure::Refused(return_to, Refused::AlreadyLinked),
                )
                .await;
            }
        }
    }
    let session = principal.session().ok_or(ApiError::Unauthorized)?;
    let token = Token::generate();
    let session_id = db::sessions::create(
        &mut tx,
        &token.hash(),
        user_id,
        SessionState::Active.as_str(),
        session.auth_method.as_str(),
        short_user_agent(headers).as_deref(),
    )
    .await?;
    db::push::follow_session(&mut *tx, session.session_id, session_id).await?;
    db::sessions::delete(&mut *tx, session.session_id).await?;
    // Linking is no step-up: the new session keeps the old one's time.
    db::sessions::set_authenticated_at(&mut *tx, &token.hash(), session.authenticated_at).await?;
    db::audit::record(
        &mut *tx,
        Some(user_id),
        Action::OidcLinked,
        Some(("session", session_id)),
        json!({ "issuer": identity.issuer }),
    )
    .await?;
    tx.commit().await?;
    Ok(Outcome {
        location: linked_location,
        session: Some(token),
    })
}

/// A step-up through the provider: the identity it vouched for (after a new
/// sign-in there) must be one of the user's. Then the session counts as
/// freshly authenticated.
async fn reauthenticate(
    state: &AppState,
    principal: &Principal,
    verified: &Verified,
    return_to: &'static str,
) -> Result<Outcome, Failure> {
    let identity = &verified.identity;
    let user_id = principal.user_id();
    let linked = db::oidc::find_identity(&state.pool, &identity.issuer, &identity.subject).await?;
    let Some(linked) = linked.filter(|linked| linked.user_id == user_id) else {
        return refused(
            state,
            Some(user_id),
            Failure::Refused(return_to, Refused::OtherIdentity),
        )
        .await;
    };
    let session = principal.session().ok_or(ApiError::Unauthorized)?;
    let mut tx = state.pool.begin().await?;
    db::sessions::reauthenticated(&mut *tx, session.session_id).await?;
    db::oidc::touch_label(&mut *tx, linked.identity_id, verified.label.as_deref()).await?;
    tx.commit().await?;
    Ok(Outcome {
        location: format!("{return_to}?oidc=reauthenticated"),
        session: None,
    })
}

/// One of the user's linked identities.
#[derive(Debug, Serialize, ToSchema)]
pub struct LinkedIdentity {
    pub id: Uuid,
    /// The provider (its issuer URL).
    pub issuer: String,
    /// `preferred_username` or `email` from the provider, for display only
    /// (never used to find an account).
    pub display_label: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub linked_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub last_login_at: Option<OffsetDateTime>,
}

/// Single sign-on as the signed-in user sees it.
#[derive(Debug, Serialize, ToSchema)]
pub struct SingleSignOn {
    /// Whether single sign-on is configured on this instance.
    pub enabled: bool,
    /// The name for the button (`OIDC_NAME`), if configured.
    pub provider_name: Option<String>,
    /// Oldest first.
    pub identities: Vec<LinkedIdentity>,
    /// Whether the account has a password (else single sign-on is its only
    /// way in, and its last identity cannot be removed).
    pub has_password: bool,
}

#[utoipa::path(
    get,
    path = "/me/oidc",
    operation_id = "me_oidc_status",
    tag = "me",
    responses(
        (status = 200, description = "Single sign-on of the account", body = SingleSignOn),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn status(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<SingleSignOn>, ApiError> {
    let identities = db::oidc::list_of_user(&state.pool, user.id()).await?;
    let has_password = db::users::password_hash(&state.pool, user.id())
        .await?
        .is_some();
    Ok(Json(SingleSignOn {
        enabled: state.oidc.is_some(),
        provider_name: state
            .oidc
            .as_ref()
            .and_then(|oidc| oidc.name().map(str::to_owned)),
        identities: identities
            .into_iter()
            .map(|identity| LinkedIdentity {
                id: identity.id,
                issuer: identity.issuer,
                display_label: identity.display_label,
                linked_at: identity.created_at,
                last_login_at: identity.last_login_at,
            })
            .collect(),
        has_password,
    }))
}

/// Where the app continues after linking.
#[derive(Debug, Clone, Copy, Default, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LinkReturn {
    #[default]
    Settings,
    /// The first-run setup wizard.
    Setup,
    /// The administration page (users, invitations).
    Admin,
}

impl LinkReturn {
    fn path(self) -> &'static str {
        match self {
            Self::Settings => "/settings",
            Self::Setup => "/setup",
            Self::Admin => "/admin",
        }
    }
}

#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StartLink {
    /// Default `settings`.
    #[serde(default)]
    pub return_to: LinkReturn,
}

/// Starts linking an identity of the provider to the signed-in account: like
/// `POST /auth/oidc/start`, but the callback links instead of signing in (and
/// returns to `/settings?oidc=linked`, or to the setup wizard). Needs the
/// step-up (password typed, or a sign-in at the provider, within the last 10
/// minutes), and asks the provider for a new sign-in.
#[utoipa::path(
    post,
    path = "/me/oidc/link",
    tag = "me",
    request_body = StartLink,
    responses(
        (status = 200, description = "Go to `authorization_url`; sets the flow cookie", body = AuthorizationRedirect),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`reauthentication_required`: type the password again first", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: single sign-on is not configured", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit; see `Retry-After`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 503, description = "`oidc_unavailable`: the identity provider cannot be reached", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn start_link(
    State(state): State<AppState>,
    user: CurrentUser,
    client: ClientIp,
    ApiJson(body): ApiJson<StartLink>,
) -> Result<Response, ApiError> {
    if state.oidc.is_none() {
        return Err(ApiError::NotFound);
    }
    if !user.0.recently_authenticated() {
        return Err(ApiError::ReauthenticationRequired);
    }
    attempt::limit_user(&state, client, Kind::Oidc, user.id()).await?;
    begin(
        &state,
        body.return_to.path(),
        Purpose::Link,
        Some(user.id()),
        None,
    )
    .await
}

/// Step-up through the provider instead of the password: starts a flow that
/// asks the provider for a new sign-in. If it vouches for one of the user's
/// linked identities, the callback marks the session as freshly authenticated
/// and returns to the page with `?oidc=reauthenticated`.
#[utoipa::path(
    post,
    path = "/me/oidc/reauthenticate",
    tag = "me",
    request_body = StartLink,
    responses(
        (status = 200, description = "Go to `authorization_url`; sets the flow cookie", body = AuthorizationRedirect),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: single sign-on is not configured", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`no_linked_identity`: the account has no identity of the provider", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit; see `Retry-After`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 503, description = "`oidc_unavailable`: the identity provider cannot be reached", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn start_reauthenticate(
    State(state): State<AppState>,
    user: CurrentUser,
    client: ClientIp,
    ApiJson(body): ApiJson<StartLink>,
) -> Result<Response, ApiError> {
    if state.oidc.is_none() {
        return Err(ApiError::NotFound);
    }
    if db::oidc::list_of_user(&state.pool, user.id())
        .await?
        .is_empty()
    {
        return Err(ApiError::Conflict("no_linked_identity"));
    }
    attempt::limit_user(&state, client, Kind::Oidc, user.id()).await?;
    begin(
        &state,
        body.return_to.path(),
        Purpose::Reauth,
        Some(user.id()),
        None,
    )
    .await
}

/// Removes a linked identity. Needs the step-up. The last one cannot be
/// removed while it is the account's only way in: no password, or password
/// login limited to admins (break-glass) and the user is no admin. The user's other sessions
/// that began at the provider end.
#[utoipa::path(
    delete,
    path = "/me/oidc/{id}",
    tag = "me",
    params(("id" = Uuid, Path, description = "Identity ID from `GET /me/oidc`")),
    responses(
        (status = 204, description = "Removed"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`reauthentication_required`: type the password again first", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`last_sign_in_method`: the account could not sign in any more", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn unlink(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<StatusCode, ApiError> {
    if !user.0.recently_authenticated() {
        return Err(ApiError::ReauthenticationRequired);
    }
    let mut tx = state.pool.begin().await?;
    let count = db::oidc::count_of_user_for_update(&mut tx, user.id()).await?;
    let has_password = db::users::password_hash(&mut *tx, user.id())
        .await?
        .is_some();
    let mode = db::instance::password_login(&mut *tx).await?;
    let password_works = has_password
        && (user.0.is_admin()
            || PasswordLogin::effective(&mode, state.oidc.is_some()) == PasswordLogin::All);
    let owned = db::oidc::list_of_user(&mut *tx, user.id())
        .await?
        .iter()
        .any(|identity| identity.id == id);
    if !owned {
        return Err(ApiError::NotFound);
    }
    if count <= 1 && !password_works {
        return Err(ApiError::Conflict("last_sign_in_method"));
    }
    db::oidc::unlink(&mut *tx, id, user.id()).await?;
    let sessions_ended =
        db::sessions::delete_other_oidc_of_user(&mut *tx, user.id(), user.0.session_id()).await?;
    db::audit::record(
        &mut *tx,
        Some(user.id()),
        Action::OidcUnlinked,
        Some(("auth_identity", id)),
        json!({ "sessions_ended": sessions_ended }),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
