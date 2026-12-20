//! One password check (login, or the current password at a password change)
//! under the rate limits and pauses.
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
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Login => "login",
            Self::PasswordChange => "password_change",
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

/// An attempt that passed the strict rate limit; see [`limit`].
pub struct Limited {
    client: ClientIp,
    kind: Kind,
}

/// The strict rate limit (per network, per IPv6 /48, overall). Called first,
/// before any database work.
pub async fn limit(state: &AppState, client: ClientIp, kind: Kind) -> Result<Limited, ApiError> {
    let network = client.network();
    if let Err(error) = state.auth.limiters.check_strict(network) {
        let audit_key = network.to_string().into_bytes();
        if state
            .auth
            .limiters
            .audit_allowed(Action::AuthRateLimited.as_str(), &audit_key)
        {
            tracing::warn!(client_ip = %client.0, kind = kind.as_str(), "rate limited");
            db::audit::record(
                &state.pool,
                None,
                Action::AuthRateLimited,
                None,
                json!({ "kind": kind.as_str() }),
            )
            .await?;
        }
        return Err(error);
    }
    Ok(Limited { client, kind })
}

impl Limited {
    /// Checks the pauses and reserves the attempt. `key`: what failures are
    /// counted under; `user_id`: the account the key belongs to, if it exists
    /// (its known networks are exempt from the account-wide pause; also the
    /// audit actor).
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
        let (failures, now) = db::login_failures::counts(&mut tx, &key, network, user_id).await?;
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

    /// The password was wrong: the reservation stays as the failure. Audits it
    /// and, if this failure started a pause, the pause. Returns `answer`.
    pub async fn failed(self, state: &AppState, answer: ApiError) -> ApiError {
        let result: Result<(), ApiError> = async {
            // The typed username is not logged or audited (it may be a password
            // typed into the wrong field); the client IP is logged for tools like
            // fail2ban.
            tracing::warn!(client_ip = %self.client.0, kind = self.kind.as_str(), "password check failed");
            let action = match self.kind {
                Kind::Login => Action::LoginFailed,
                Kind::PasswordChange => Action::PasswordChangeFailed,
            };
            db::audit::record(&state.pool, self.user_id, action, None, json!({})).await?;
            let mut conn = state.pool.acquire().await?;
            let (failures, now) =
                db::login_failures::counts(&mut conn, &self.key, self.network, self.user_id).await?;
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
