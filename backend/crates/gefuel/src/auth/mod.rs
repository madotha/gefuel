//! Authentication: passwords, sessions, rate limits and login pauses.
//!
//! TOTP (`totp_pending` sessions) and single sign-on (`auth_method = oidc`)
//! come later; the session state and method are already stored, and only
//! `active` sessions become a [`Principal`].

pub mod attempt;
pub mod password;
pub mod session;
pub mod throttle;
pub mod username;

use uuid::Uuid;

use crate::{db, error::ApiError, web::AppState};

use self::{password::Hasher, session::SessionCookie, throttle::Limiters};

/// Authentication state of one app: the hasher with its concurrency limit, the
/// in-memory rate limiters, and the cookie settings.
pub struct Auth {
    pub hasher: Hasher,
    pub limiters: Limiters,
    pub cookie: SessionCookie,
}

impl Auth {
    #[must_use]
    pub fn new(public_url: &str) -> Self {
        Self {
            hasher: Hasher::default(),
            limiters: Limiters::default(),
            cookie: SessionCookie::for_public_url(public_url),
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

/// Session states. Only `Active` sessions are principals; `TotpPending` (a
/// password step waiting for its second factor) arrives with TOTP.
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
    /// A session waiting for its second factor (TOTP, later): it acts for
    /// nobody, is never extended, ends after 5 minutes, and its cookie is left
    /// alone (the TOTP step needs it).
    Pending,
    /// No live session.
    None,
}

/// Looks up the session for a token hash. Records the use of an active one
/// (sliding idle lifetime).
pub async fn lookup(state: &AppState, token_hash: &[u8]) -> Result<Lookup, ApiError> {
    let Some(found) = db::sessions::find(&state.pool, token_hash).await? else {
        return Ok(Lookup::None);
    };
    if found.state != SessionState::Active.as_str() {
        return Ok(Lookup::Pending);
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
    })))
}
