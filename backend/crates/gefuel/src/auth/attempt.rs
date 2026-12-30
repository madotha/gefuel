//! One password or second-factor check (login, the current password at a
//! password change or a step-up, a TOTP or recovery code) under the rate
//! limits and pauses.
//!
//! 1. The strict rate limit (in memory).
//! 2. Under an advisory lock on the key: if a pause is in force, refuse;
//!    otherwise record the attempt as a failure *before* the password is
//!    checked (a reservation). Concurrent attempts therefore all count, and a
//!    burst cannot slip past the pause.
//! 3. On success the caller removes the reservation (and the failures from
//!    that network) in its own transaction; on failure the row stays.

use ipnet::IpNet;
use serde_json::json;
use uuid::Uuid;

use crate::{
    auth::throttle::{pause, retry_after},
    client_ip::ClientIp,
    db::{self, audit::Action},
    error::ApiError,
    web::AppState,
};

/// Which check this is; part of the audit detail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Login,
    PasswordChange,
    /// The password typed again for a step-up or to switch TOTP off.
    PasswordCheck,
    /// A TOTP or recovery code (login, switching TOTP off, confirming an enrolment).
    Totp,
    /// A sign-in through the identity provider (start and callback; only the
    /// strict rate limit applies, there is nothing to guess).
    Oidc,
    /// The public invitation endpoints (only the strict rate limit applies:
    /// a token has 256 random bits).
    Invitation,
}

impl Kind {
    /// The account whose known networks are exempt from the account-wide
    /// pause. None for codes: whoever reaches the code step has the password
    /// already, so the exemption would only help an attacker who has it.
    fn exempt_networks_of(self, user_id: Option<Uuid>) -> Option<Uuid> {
        if self == Self::Totp { None } else { user_id }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Login => "login",
            Self::PasswordChange => "password_change",
            Self::PasswordCheck => "password_check",
            Self::Totp => "totp",
            Self::Oidc => "oidc",
            Self::Invitation => "invitation",
        }
    }
}

/// An attempt that passed the limits and is recorded as a failure until the
/// caller says otherwise.
pub struct Attempt {
    pub key: Vec<u8>,
    pub network: IpNet,
    reservation: Uuid,
    client: ClientIp,
    kind: Kind,
    user_id: Option<Uuid>,
}

/// An attempt that passed the strict rate limit; see [`limit`] and [`limit_user`]. Copied when
/// one request checks two things (password and code): the limit counts once.
#[derive(Clone, Copy)]
pub struct Limited {
    client: ClientIp,
    kind: Kind,
}

/// The strict rate limit for a request without a session: per network, per IPv6 /48, and the budget of
/// everybody. When strangers have used that up, a network somebody signed in from lately goes on with a
/// reserve. Called first, before any other database work.
///
/// The database is asked only then, and only for a network that has not used up its own 10 a minute: one
/// look into an index, less than the attempt itself would cost. How long to wait is told to both kinds of
/// networks alike.
pub async fn limit(state: &AppState, client: ClientIp, kind: Kind) -> Result<Limited, ApiError> {
    let limiters = &state.auth.limiters;
    let network = client.network();
    let mut result = limiters.check_strict_network(network);
    if result.is_ok() {
        result = limiters.check_strict_global();
        if result.is_err()
            && db::login_failures::is_known_network(&state.pool, network).await?
            && limiters.check_strict_known().is_ok()
        {
            result = Ok(());
        }
    }
    limited(state, client, kind, None, result).await
}

/// The same for somebody who is signed in, or has typed the right password and now the code: per network and
/// per IPv6 /48 as for everybody, but then a budget that no stranger can use up.
pub async fn limit_user(
    state: &AppState,
    client: ClientIp,
    kind: Kind,
    user_id: Uuid,
) -> Result<Limited, ApiError> {
    let limiters = &state.auth.limiters;
    let result = limiters
        .check_strict_network(client.network())
        .and_then(|()| limiters.check_strict_user(user_id));
    limited(state, client, kind, Some(user_id), result).await
}

/// Notes a refusal, at most once a minute per account, or per network when nobody is known.
async fn limited(
    state: &AppState,
    client: ClientIp,
    kind: Kind,
    user_id: Option<Uuid>,
    result: Result<(), ApiError>,
) -> Result<Limited, ApiError> {
    let Err(error) = result else {
        return Ok(Limited { client, kind });
    };
    let audit_key = user_id.map_or_else(
        || client.network().to_string().into_bytes(),
        |id| id.as_bytes().to_vec(),
    );
    if state
        .auth
        .limiters
        .audit_allowed(Action::AuthRateLimited.as_str(), &audit_key)
    {
        let user = user_id.map(tracing::field::display);
        tracing::warn!(client_ip = %client.0, user_id = user, kind = kind.as_str(), "rate limited");
        db::audit::record(
            &state.pool,
            user_id,
            Action::AuthRateLimited,
            None,
            json!({ "kind": kind.as_str() }),
        )
        .await?;
    }
    Err(error)
}

impl Limited {
    /// The same request, checking something else (for the audit entries).
    #[must_use]
    pub fn checking(self, kind: Kind) -> Self {
        Self { kind, ..self }
    }

    /// Checks the pauses and reserves the attempt. `key`: what failures are
    /// counted under; `user_id`: the account the key belongs to, if it exists
    /// (its known networks are exempt from the account-wide pause, except for
    /// codes; also the audit actor).
    pub async fn begin(
        self,
        state: &AppState,
        key: Vec<u8>,
        user_id: Option<Uuid>,
    ) -> Result<Attempt, ApiError> {
        let Self { client, kind } = self;
        let network = client.network();
        let mut tx = state.pool.begin().await?;
        db::login_failures::lock(&mut tx, &key).await?;
        let (failures, now) =
            db::login_failures::counts(&mut tx, &key, network, kind.exempt_networks_of(user_id))
                .await?;
        if let Some((until, scope)) = pause(failures, now) {
            tx.commit().await?;
            let mut audit_key = key.clone();
            audit_key.extend_from_slice(network.to_string().as_bytes());
            if state
                .auth
                .limiters
                .audit_allowed(Action::AuthRefusedPaused.as_str(), &audit_key)
            {
                db::audit::record(
                    &state.pool,
                    user_id,
                    Action::AuthRefusedPaused,
                    None,
                    json!({ "kind": kind.as_str(), "scope": scope.as_str() }),
                )
                .await?;
            }
            return Err(ApiError::TooManyRequests {
                retry_after_secs: retry_after(until, now),
            });
        }
        let reservation = db::login_failures::reserve(&mut tx, &key, network).await?;
        tx.commit().await?;
        Ok(Attempt {
            key,
            network,
            reservation,
            client,
            kind,
            user_id,
        })
    }
}

impl Attempt {
    /// The check passed: the reservation and the failures from this network
    /// no longer count ("in a row").
    pub async fn succeeded(&self, conn: &mut sqlx::PgConnection) -> Result<(), sqlx::Error> {
        db::login_failures::release(conn, &self.key, self.network).await
    }

    /// Passes `result` through; on an error (such as `busy`: no password was
    /// checked) the reservation is removed, so it does not count as a failure.
    pub async fn unless_error<T>(
        &self,
        state: &AppState,
        result: Result<T, ApiError>,
    ) -> Result<T, ApiError> {
        if result.is_err() {
            match state.pool.acquire().await {
                Ok(mut conn) => {
                    if let Err(error) =
                        db::login_failures::cancel(&mut conn, self.reservation).await
                    {
                        tracing::error!(%error, "could not remove a login reservation");
                    }
                }
                Err(error) => tracing::error!(%error, "could not remove a login reservation"),
            }
        }
        result
    }

    /// Nothing was checked after all: the reservation is removed, so it does
    /// not count as a failure. Returns `answer`.
    pub async fn abandoned(&self, state: &AppState, answer: ApiError) -> ApiError {
        match self.unless_error(state, Err::<(), _>(answer)).await {
            Err(answer) => answer,
            Ok(()) => unreachable!("an error passes through"),
        }
    }

    /// The password or code was wrong: the reservation stays as the failure. Audits it
    /// and, if this failure started a pause, the pause. Returns `answer`.
    pub async fn failed(self, state: &AppState, answer: ApiError) -> ApiError {
        let result: Result<(), ApiError> = async {
            // The typed username is not logged or audited (it may be a password
            // typed into the wrong field); the client IP is logged for tools like
            // fail2ban.
            tracing::warn!(client_ip = %self.client.0, kind = self.kind.as_str(), "credential check failed");
            let action = match self.kind {
                Kind::Login => Action::LoginFailed,
                Kind::PasswordChange => Action::PasswordChangeFailed,
                Kind::PasswordCheck => Action::PasswordCheckFailed,
                Kind::Totp => Action::TotpFailed,
                Kind::Oidc => Action::OidcLoginFailed,
                Kind::Invitation => Action::InvitationRefused,
            };
            db::audit::record(&state.pool, self.user_id, action, None, json!({})).await?;
            let mut conn = state.pool.acquire().await?;
            let (failures, now) = db::login_failures::counts(
                &mut conn,
                &self.key,
                self.network,
                self.kind.exempt_networks_of(self.user_id),
            )
            .await?;
            if let Some((until, scope)) = pause(failures, now) {
                let seconds = retry_after(until, now);
                tracing::warn!(client_ip = %self.client.0, scope = scope.as_str(), seconds, "paused");
                db::audit::record(
                    &mut *conn,
                    self.user_id,
                    Action::LoginPaused,
                    None,
                    json!({ "kind": self.kind.as_str(), "scope": scope.as_str(), "seconds": seconds }),
                )
                .await?;
            }
            Ok(())
        }
        .await;
        match result {
            Ok(()) => answer,
            Err(error) => error,
        }
    }
}
