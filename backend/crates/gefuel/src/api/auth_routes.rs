//! `/auth`: password login, the TOTP step, and logout.

use axum::{
    Extension, Json,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgConnection;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    api::{
        extract::ApiJson,
        me::MeResponse,
        totp::{Checked, TotpCode, check_code, code_failed, locked},
    },
    auth::{
        AuthMethod, PasswordLogin, PendingSession, Principal, SessionState,
        attempt::{self, Kind},
        password::Verified,
        session::{
            ABSOLUTE_LIFETIME, PENDING_CODE_ATTEMPTS, PENDING_LIFETIME, Token, short_user_agent,
        },
        throttle::{totp_hash, username_hash},
        username,
    },
    client_ip::ClientIp,
    config::Config,
    db::{self, audit::Action},
    error::{ApiError, ProblemDoc},
    web::AppState,
};

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

/// The password was right; the login needs the second factor next.
#[derive(Debug, Serialize, ToSchema)]
pub struct SecondFactorRequired {
    /// The factor to send to `POST /auth/totp`: always `totp`.
    pub second_factor: String,
}

/// Password login. Unknown user, wrong password, disabled account and an
/// account without a password all get the same answer in the same time. While
/// password login is limited to admins (break-glass), other users get `403
/// password_login_disabled` (only after the right password). With TOTP on, the right password gives `202` and a session that can only call
/// `POST /auth/totp`, for 5 minutes.
#[utoipa::path(
    post,
    path = "/auth/login",
    tag = "auth",
    request_body = LoginRequest,
    responses(
        (status = 200, description = "Signed in; sets the session cookie (a new session ID every time)", body = MeResponse),
        (status = 202, description = "Password right, TOTP on: sets the cookie of a session that waits 5 minutes for `POST /auth/totp`", body = SecondFactorRequired),
        (status = 401, description = "`invalid_credentials`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`password_login_disabled`: the password is right, but password login is limited to instance admins (break-glass); sign in with single sign-on", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit or login pause; see `Retry-After`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 503, description = "`busy`: too many password checks at once; see `Retry-After`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn login(
    State(state): State<AppState>,
    client: ClientIp,
    headers: HeaderMap,
    ApiJson(body): ApiJson<LoginRequest>,
) -> Result<Response, ApiError> {
    // The strict rate limit comes before any database work.
    let limited = attempt::limit(&state, client, Kind::Login).await?;
    // A name that breaks the username rules cannot exist; it is still checked
    // against the dummy hash and counted, so it answers like any other.
    let user = match username::canonical(&body.username) {
        Some(name) => db::users::find_for_login(&state.pool, &name).await?,
        None => None,
    };
    let attempt = limited
        .begin(
            &state,
            username_hash(&body.username),
            user.as_ref().map(|user| user.id),
        )
        .await?;

    let stored = user.as_ref().and_then(|user| user.password_hash.clone());
    let verified = attempt
        .unless_error(
            &state,
            state
                .auth
                .hasher
                .verify(&body.password, stored.as_deref())
                .await,
        )
        .await?;
    let (user, stored) = match (user, stored) {
        (Some(user), Some(stored)) if verified != Verified::No && !user.disabled => (user, stored),
        _ => return Err(attempt.failed(&state, ApiError::InvalidCredentials).await),
    };
    // Break-glass: only admins may use the password form. Checked after the
    // password (so the answer tells nothing about accounts to someone who
    // does not know it); not counted as a failure, nothing was guessed wrong.
    if !password_form_allowed(&state, user.is_admin).await? {
        audit_password_form_refused(&state, user.id).await?;
        return Err(attempt
            .abandoned(&state, ApiError::PasswordLoginDisabled)
            .await);
    }
    // The new hash is optional: when the hasher is busy, it is redone next time.
    let rehashed = if verified == Verified::YesRehash {
        state.auth.hasher.hash(&body.password).await.ok()
    } else {
        None
    };

    let token = Token::generate();
    let mut tx = state.pool.begin().await?;
    // The password may have changed while it was being checked: the old one
    // must not open a session any more.
    let current = db::users::password_hash_for_update(&mut *tx, user.id).await?;
    if current.as_deref() != Some(stored.as_str()) {
        drop(tx);
        return Err(attempt.failed(&state, ApiError::InvalidCredentials).await);
    }
    if let Some(new_hash) = &rehashed {
        db::users::replace_hash(&mut *tx, user.id, &stored, new_hash).await?;
    }
    attempt.succeeded(&mut tx).await?;
    // A generated first-run password is now used: no new one at the next start.
    db::users::mark_password_used(&mut *tx, user.id).await?;
    // A new session ID at every login: whatever session the browser had before
    // (signed in, or waiting for its code) is ended, so a planted or old
    // session cannot carry over.
    if let Some(previous) = state.auth.cookie.read(&headers) {
        db::sessions::replace_by_token(&mut *tx, &previous.hash(), user.id).await?;
    }
    db::sessions::purge_expired_of_user(&mut *tx, user.id).await?;

    // A password login of a user with TOTP waits for the code. (Single sign-on
    // logins do not: the identity provider owns its second factor.)
    if db::totp::is_enabled(&mut *tx, user.id).await? {
        let session_id = db::sessions::create(
            &mut tx,
            &token.hash(),
            user.id,
            SessionState::TotpPending.as_str(),
            AuthMethod::Password.as_str(),
            short_user_agent(&headers).as_deref(),
        )
        .await?;
        db::audit::record(
            &mut *tx,
            Some(user.id),
            Action::LoginTotpRequired,
            Some(("session", session_id)),
            json!({}),
        )
        .await?;
        tx.commit().await?;
        let cookie = state.auth.cookie.set(&token, PENDING_LIFETIME);
        return Ok((
            StatusCode::ACCEPTED,
            [(header::SET_COOKIE, cookie)],
            Json(SecondFactorRequired {
                second_factor: "totp".to_owned(),
            }),
        )
            .into_response());
    }

    // Only a complete login makes a network known.
    db::login_failures::remember_network(&mut tx, user.id, attempt.network).await?;
    let profile = open_session(
        &state.config,
        &mut tx,
        &token,
        user.id,
        AuthMethod::Password,
        &headers,
        json!({ "method": AuthMethod::Password.as_str() }),
    )
    .await?;
    tx.commit().await?;
    tracing::info!(user_id = %user.id, "login");
    Ok(signed_in(&state, &token, profile))
}

/// Whether the password form is open to this user: always for admins, for
/// others unless it is limited to admins (break-glass).
async fn password_form_allowed(state: &AppState, is_admin: bool) -> Result<bool, ApiError> {
    if is_admin {
        return Ok(true);
    }
    let stored = db::instance::password_login(&state.pool).await?;
    Ok(PasswordLogin::effective(&stored, state.oidc.is_some()) == PasswordLogin::All)
}

/// Audits a refusal of the password form (break-glass), at most once a minute
/// per user.
async fn audit_password_form_refused(state: &AppState, user_id: Uuid) -> Result<(), ApiError> {
    if state
        .auth
        .limiters
        .audit_allowed(Action::PasswordLoginRefused.as_str(), user_id.as_bytes())
    {
        db::audit::record(
            &state.pool,
            Some(user_id),
            Action::PasswordLoginRefused,
            None,
            json!({}),
        )
        .await?;
    }
    Ok(())
}

/// Creates the active session at the end of a login and audits it, in the
/// caller's transaction. Returns the account for the answer.
pub(crate) async fn open_session(
    config: &Config,
    conn: &mut PgConnection,
    token: &Token,
    user_id: Uuid,
    method: AuthMethod,
    headers: &HeaderMap,
    detail: Value,
) -> Result<MeResponse, ApiError> {
    let session_id = db::sessions::create(
        &mut *conn,
        &token.hash(),
        user_id,
        SessionState::Active.as_str(),
        method.as_str(),
        short_user_agent(headers).as_deref(),
    )
    .await?;
    db::audit::record(
        &mut *conn,
        Some(user_id),
        Action::LoginSucceeded,
        Some(("session", session_id)),
        detail,
    )
    .await?;
    let profile = db::users::profile(&mut *conn, user_id)
        .await?
        .ok_or(ApiError::InvalidCredentials)?;
    Ok(MeResponse::new(profile, config))
}

/// The answer to a complete login: the account and the session cookie.
fn signed_in(state: &AppState, token: &Token, me: MeResponse) -> Response {
    let cookie = state.auth.cookie.set(token, ABSOLUTE_LIFETIME);
    ([(header::SET_COOKIE, cookie)], Json(me)).into_response()
}

/// A complete login with TOTP.
#[derive(Debug, Serialize, ToSchema)]
pub struct TotpLoginResponse {
    #[serde(flatten)]
    pub me: MeResponse,
    /// Wrong codes typed for this account since its last accepted second
    /// factor. Shown to the user when above 0: someone who knows the password
    /// may have tried.
    pub failed_code_attempts: i32,
}

/// The second step of a login with TOTP: a code from the authenticator app, or
/// one of the recovery codes. Only the session the password step created may
/// call it, within 5 minutes and for 3 wrong codes; success replaces it with a
/// new, signed-in session (new ID). Wrong and replayed codes are counted and
/// paused like wrong passwords (per account and network, and per account,
/// from every network). After 100 wrong codes since the last accepted one,
/// TOTP codes are refused until a recovery code or a reset.
#[utoipa::path(
    post,
    path = "/auth/totp",
    tag = "auth",
    request_body = TotpCode,
    responses(
        (status = 200, description = "Signed in; sets the cookie of a new session", body = TotpLoginResponse),
        (status = 401, description = "`unauthorized`: no password step waiting (or its 5 minutes are over); `totp_attempts_used_up`: the third wrong code ended the password step; `totp_reset`: TOTP was switched off meanwhile. Sign in again in every case", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`code`: `incorrect` (wrong, already used or too old), or `locked` (TOTP codes refused after 100 wrong ones: use a recovery code)", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit or pause; see `Retry-After`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn login_totp(
    State(state): State<AppState>,
    client: ClientIp,
    pending: Option<Extension<PendingSession>>,
    headers: HeaderMap,
    ApiJson(body): ApiJson<TotpCode>,
) -> Result<Response, ApiError> {
    let Some(Extension(pending)) = pending else {
        attempt::limit(&state, client, Kind::Totp).await?;
        return Err(ApiError::Unauthorized);
    };
    let user_id = pending.user_id;
    // The password was right: strangers must not stand between it and the code.
    let limited = attempt::limit_user(&state, client, Kind::Totp, user_id).await?;
    let attempt = limited
        .begin(&state, totp_hash(user_id), Some(user_id))
        .await?;
    let mut tx = state.pool.begin().await?;
    let (factor, failed_codes) = match check_code(&state, &mut tx, user_id, &body.code).await? {
        Checked::Accepted {
            factor,
            failed_codes,
        } => (factor, failed_codes),
        Checked::Wrong => {
            drop(tx);
            let failures = db::sessions::add_code_failure(&state.pool, pending.session_id).await?;
            if failures.is_none_or(|count| count >= PENDING_CODE_ATTEMPTS) {
                db::sessions::delete(&state.pool, pending.session_id).await?;
                let answer = ApiError::SignInAgain("totp_attempts_used_up");
                let error = code_failed(&state, attempt, user_id, answer).await;
                return Ok(ended(&state, error));
            }
            let answer = ApiError::field("code", "incorrect");
            return Err(code_failed(&state, attempt, user_id, answer).await);
        }
        Checked::Locked => {
            drop(tx);
            return Err(attempt.abandoned(&state, locked()).await);
        }
        Checked::NotEnabled => {
            // Switched off or reset while the password step waited: nothing to
            // check, nothing counted; the password step is over.
            drop(tx);
            db::sessions::delete(&state.pool, pending.session_id).await?;
            let error = attempt
                .abandoned(&state, ApiError::SignInAgain("totp_reset"))
                .await;
            return Ok(ended(&state, error));
        }
    };
    // The waiting session is used up here; if it ended meanwhile, nothing
    // happened (the transaction, and with it the used code, is rolled back).
    if db::sessions::take_pending(&mut *tx, pending.session_id)
        .await?
        .is_none()
    {
        drop(tx);
        return attempt
            .unless_error(&state, Err::<Response, _>(ApiError::Unauthorized))
            .await;
    }
    attempt.succeeded(&mut tx).await?;
    db::login_failures::remember_network(&mut tx, user_id, attempt.network).await?;
    let recovery_codes_left = db::totp::recovery_codes_left(&mut *tx, user_id).await?;
    let token = Token::generate();
    let me = open_session(
        &state.config,
        &mut tx,
        &token,
        user_id,
        AuthMethod::Password,
        &headers,
        json!({
            "method": AuthMethod::Password.as_str(),
            "second_factor": factor.as_str(),
            "recovery_codes_left": recovery_codes_left,
            "failed_code_attempts": failed_codes,
        }),
    )
    .await?;
    tx.commit().await?;
    tracing::info!(%user_id, "login");
    let cookie = state.auth.cookie.set(&token, ABSOLUTE_LIFETIME);
    Ok((
        [(header::SET_COOKIE, cookie)],
        Json(TotpLoginResponse {
            me,
            failed_code_attempts: failed_codes,
        }),
    )
        .into_response())
}

/// An error answer that also removes the session cookie (the session is gone).
fn ended(state: &AppState, error: ApiError) -> Response {
    let mut response = error.into_response();
    response
        .headers_mut()
        .append(header::SET_COOKIE, state.auth.cookie.clear());
    response
}

/// Ends the current session and removes the cookie. Also ends a password step
/// waiting for its TOTP code ("Back" on the code step).
#[utoipa::path(
    post,
    path = "/auth/logout",
    tag = "auth",
    responses(
        (status = 204, description = "Signed out; removes the session cookie"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn logout(
    State(state): State<AppState>,
    principal: Option<Extension<Principal>>,
    pending: Option<Extension<PendingSession>>,
) -> Result<Response, ApiError> {
    let (session_id, user_id) = match (principal, pending) {
        (Some(Extension(principal)), _) => (principal.session_id(), principal.user_id()),
        (None, Some(Extension(pending))) => (Some(pending.session_id), pending.user_id),
        (None, None) => return Err(ApiError::Unauthorized),
    };
    if let Some(id) = session_id {
        db::sessions::delete(&state.pool, id).await?;
        db::audit::record(
            &state.pool,
            Some(user_id),
            Action::Logout,
            Some(("session", id)),
            json!({}),
        )
        .await?;
    }
    Ok((
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, state.auth.cookie.clear())],
    )
        .into_response())
}
