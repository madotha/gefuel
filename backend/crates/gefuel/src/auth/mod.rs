//! Authentication: passwords, sessions, TOTP, rate limits and login pauses.
//!
//! Only `active` sessions become a [`Principal`]. A password login of a user
//! with TOTP first creates a `totp_pending` session, which acts for nobody and
//! can only be turned into an active one by `POST /auth/totp`. Single sign-on
//! (`auth_method = oidc`) creates active sessions directly: the identity
//! provider is responsible for its own second factor.

pub mod attempt;
pub mod oidc;
pub mod password;
pub mod session;
pub mod throttle;
pub mod totp;
pub mod username;

use time::OffsetDateTime;
use uuid::Uuid;

use crate::{db, error::ApiError, web::AppState};

use self::{password::Hasher, session::SessionCookie, throttle::Limiters};

/// Authentication state of one app: the hasher with its concurrency limit, the
/// in-memory rate limiters, and the cookie settings.
pub struct Auth {
    pub hasher: Hasher,
    pub limiters: Limiters,
    pub cookie: SessionCookie,
    /// The cookie of a login on its way through the identity provider.
    pub flow_cookie: SessionCookie,
}

impl Auth {
    #[must_use]
    pub fn new(public_url: &str) -> Self {
        Self {
            hasher: Hasher::default(),
            limiters: Limiters::default(),
            cookie: SessionCookie::for_public_url(public_url),
            flow_cookie: SessionCookie::flow_for_public_url(public_url),
        }
    }
}

/// How a session was authenticated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMethod {
    Password,
    Oidc,
}

impl AuthMethod {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::Oidc => "oidc",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "password" => Some(Self::Password),
            "oidc" => Some(Self::Oidc),
            _ => None,
        }
    }
}

/// Who may use the password form (instance setting `password_login`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordLogin {
    /// Everyone with a password.
    All,
    /// Break-glass: only instance admins; everyone else signs in with single
    /// sign-on. In force only while single sign-on is configured, so removing
    /// the provider from the settings cannot lock people out.
    BreakGlass,
}

impl PasswordLogin {
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "all" => Some(Self::All),
            "break_glass" => Some(Self::BreakGlass),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::BreakGlass => "break_glass",
        }
    }

    /// The mode in force: the stored one, but `all` while single sign-on is off.
    #[must_use]
    pub fn effective(stored: &str, oidc_configured: bool) -> Self {
        match Self::parse(stored) {
            Some(Self::BreakGlass) if oidc_configured => Self::BreakGlass,
            _ => Self::All,
        }
    }
}

/// Session states. Only `Active` sessions are principals; `TotpPending` is a
/// password step waiting for its second factor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    Active,
    TotpPending,
}

impl SessionState {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::TotpPending => "totp_pending",
        }
    }
}

/// Who is making the request. API tokens (M3) become a second variant; the
/// endpoints only see `access::CurrentUser` and do not change.
#[derive(Debug, Clone)]
pub enum Principal {
    Session(SessionPrincipal),
}

#[derive(Debug, Clone)]
pub struct SessionPrincipal {
    pub session_id: Uuid,
    pub user_id: Uuid,
    pub username: String,
    pub is_admin: bool,
    pub must_change_password: bool,
    pub auth_method: AuthMethod,
    /// When the password was last typed in this session (login, password
    /// change, `POST /me/reauthenticate`); see [`session::STEP_UP_WINDOW`].
    pub authenticated_at: OffsetDateTime,
    /// The database's clock at the lookup, to compare `authenticated_at` with.
    pub looked_up_at: OffsetDateTime,
}

impl Principal {
    #[must_use]
    pub fn user_id(&self) -> Uuid {
        match self {
            Self::Session(session) => session.user_id,
        }
    }

    #[must_use]
    pub fn is_admin(&self) -> bool {
        match self {
            Self::Session(session) => session.is_admin,
        }
    }

    #[must_use]
    pub fn must_change_password(&self) -> bool {
        match self {
            Self::Session(session) => session.must_change_password,
        }
    }

    /// Step-up: whether the password was typed within the last 10 minutes,
    /// as changing the second factor (and later single sign-on links and
    /// tokens) requires.
    #[must_use]
    pub fn recently_authenticated(&self) -> bool {
        match self {
            Self::Session(session) => {
                session.looked_up_at - session.authenticated_at < session::STEP_UP_WINDOW
            }
        }
    }

    /// How the session was started.
    #[must_use]
    pub fn auth_method(&self) -> AuthMethod {
        match self {
            Self::Session(session) => session.auth_method,
        }
    }

    #[must_use]
    pub fn session_id(&self) -> Option<Uuid> {
        match self {
            Self::Session(session) => Some(session.session_id),
        }
    }
}

/// What a session cookie leads to.
#[derive(Debug, Clone)]
pub enum Lookup {
    /// A live, `active` session of an enabled user.
    Active(Principal),
    /// A session waiting for its second factor: it acts for nobody, is never
    /// extended, ends after 5 minutes, and its cookie is left alone (the TOTP
    /// step needs it).
    Pending(PendingSession),
    /// No live session.
    None,
}

/// A password step waiting for its TOTP code. Put into the request by the
/// access guard; only `POST /auth/totp` takes it.
#[derive(Debug, Clone, Copy)]
pub struct PendingSession {
    pub session_id: Uuid,
    pub user_id: Uuid,
}

/// Looks up the session for a token hash. Records the use of an active one
/// (sliding idle lifetime).
pub async fn lookup(state: &AppState, token_hash: &[u8]) -> Result<Lookup, ApiError> {
    let Some(found) = db::sessions::find(&state.pool, token_hash).await? else {
        return Ok(Lookup::None);
    };
    if found.state != SessionState::Active.as_str() {
        return Ok(Lookup::Pending(PendingSession {
            session_id: found.id,
            user_id: found.user_id,
        }));
    }
    db::sessions::touch(&state.pool, &found).await?;
    let Some(auth_method) = AuthMethod::parse(&found.auth_method) else {
        return Ok(Lookup::None);
    };
    Ok(Lookup::Active(Principal::Session(SessionPrincipal {
        session_id: found.id,
        user_id: found.user_id,
        username: found.username,
        is_admin: found.is_admin,
        must_change_password: found.must_change_password,
        auth_method,
        authenticated_at: found.authenticated_at,
        looked_up_at: found.now,
    })))
}
