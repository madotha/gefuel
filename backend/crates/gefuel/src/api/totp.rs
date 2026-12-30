//! `/me/totp`: the signed-in user's second factor (status, set-up, switching
//! it off), and the code check shared with the TOTP login step.

use axum::{
    Json,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    access::CurrentUser,
    api::{extract::ApiJson, me::wrong_password},
    auth::{
        attempt::{self, Attempt, Kind},
        password::Verified,
        throttle::{totp_hash, user_hash},
        totp::{self, Code},
    },
    client_ip::ClientIp,
    db::{self, audit::Action},
    error::{ApiError, ProblemDoc},
    web::AppState,
};

/// A code from the authenticator app (6 digits) or one of the recovery codes.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TotpCode {
    /// Spaces and hyphens are ignored; recovery codes are not case-sensitive.
    pub code: String,
}

/// Which second factor was accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Factor {
    Totp,
    RecoveryCode,
}

impl Factor {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Totp => "totp",
            Self::RecoveryCode => "recovery_code",
        }
    }
}

/// The outcome of a code check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checked {
    /// Accepted; `failed_codes`: wrong codes since the last accepted one
    /// (the count starts again now).
    Accepted { factor: Factor, failed_codes: i32 },
    /// Wrong, replayed, malformed, or (TOTP) not decryptable: count it with
    /// [`code_failed`].
    Wrong,
    /// A TOTP code while TOTP codes are refused after too many wrong ones
    /// (not checked, not counted); a recovery code still works.
    Locked,
    /// The user has no confirmed authenticator (any more).
    NotEnabled,
}

/// Checks a typed code against the user's confirmed authenticator, in the
/// caller's transaction (the row stays locked until it ends, so the same code
/// cannot pass twice at once). A TOTP code counts only for a step later than
/// the last one used; a recovery code is used up.
pub async fn check_code(
    state: &AppState,
    conn: &mut PgConnection,
    user_id: Uuid,
    typed: &str,
) -> Result<Checked, ApiError> {
    let Some(credential) = db::totp::find_for_update(&mut *conn, user_id).await? else {
        return Ok(Checked::NotEnabled);
    };
    if !credential.confirmed() {
        return Ok(Checked::NotEnabled);
    }
    let key = state.config.secret_key.expose();
    let factor = match totp::parse_code(typed) {
        Code::Totp(code) => {
            if credential.failed_codes >= totp::LOCK_AFTER_FAILED_CODES {
                return Ok(Checked::Locked);
            }
            let Some(secret) = totp::decrypt(key, user_id, &credential.secret_enc) else {
                // SECRET_KEY was changed (or the row damaged): the authenticator
                // cannot work any more; a reset is needed.
                tracing::error!(%user_id, "TOTP secret cannot be decrypted; was SECRET_KEY changed?");
                return Ok(Checked::Wrong);
            };
            let now = totp::step_of(totp::now_unix());
            let Some(step) =
                totp::matching_step(secret.expose(), &code, now, credential.last_step())
            else {
                return Ok(Checked::Wrong);
            };
            let step = i64::try_from(step).map_err(ApiError::internal)?;
            db::totp::use_step(&mut *conn, user_id, step).await?;
            Factor::Totp
        }
        Code::Recovery(normal) => {
            let hash = totp::recovery_hash(key, user_id, &normal);
            if !db::totp::use_recovery_code(&mut *conn, user_id, &hash).await? {
                return Ok(Checked::Wrong);
            }
            Factor::RecoveryCode
        }
        Code::Malformed => return Ok(Checked::Wrong),
    };
    db::totp::clear_failures(&mut *conn, user_id).await?;
    Ok(Checked::Accepted {
        factor,
        failed_codes: credential.failed_codes,
    })
}

/// A wrong code: counted for the account (towards refusing TOTP codes after
/// 100, kept until a code is accepted) and as a failed attempt (the pauses).
/// Call after the check's transaction ended. Returns `answer`.
pub async fn code_failed(
    state: &AppState,
    attempt: Attempt,
    user_id: Uuid,
    answer: ApiError,
) -> ApiError {
    match db::totp::count_failure(&state.pool, user_id).await {
        Ok(Some(count)) if count == totp::LOCK_AFTER_FAILED_CODES => {
            tracing::warn!(%user_id, "TOTP codes refused after too many wrong ones");
            if let Err(error) = db::audit::record(
                &state.pool,
                Some(user_id),
                Action::TotpLocked,
                Some(("user", user_id)),
                json!({}),
            )
            .await
            {
                return error.into();
            }
        }
        Ok(_) => {}
        Err(error) => return error.into(),
    }
    attempt.failed(state, answer).await
}

/// The answer to a TOTP code while they are refused.
#[must_use]
pub fn locked() -> ApiError {
    ApiError::field("code", "locked")
}

/// After the second factor changed: every other session of the user ends.
async fn end_other_sessions(conn: &mut PgConnection, user: &CurrentUser) -> Result<u64, ApiError> {
    Ok(match user.0.session_id() {
        Some(keep) => db::sessions::delete_others_of_user(&mut *conn, user.id(), keep).await?,
        None => db::sessions::delete_all_of_user(&mut *conn, user.id()).await?,
    })
}

/// Whether TOTP is on for the signed-in user.
#[derive(Debug, Serialize, ToSchema)]
pub struct TotpStatus {
    pub enabled: bool,
    /// Unused recovery codes (0 while TOTP is off).
    pub recovery_codes_left: i64,
}

#[utoipa::path(
    get,
    path = "/me/totp",
    operation_id = "me_totp_status",
    tag = "me",
    responses(
        (status = 200, description = "Status of the second factor", body = TotpStatus),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn status(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<TotpStatus>, ApiError> {
    let enabled = db::totp::is_enabled(&state.pool, user.id()).await?;
    let recovery_codes_left = if enabled {
        db::totp::recovery_codes_left(&state.pool, user.id()).await?
    } else {
        0
    };
    Ok(Json(TotpStatus {
        enabled,
        recovery_codes_left,
    }))
}

/// A new secret, to be put into an authenticator app and confirmed with a code.
#[derive(Debug, Serialize, ToSchema)]
pub struct TotpSetup {
    /// The secret in base 32, for typing into the app by hand.
    pub secret: String,
    /// `otpauth://` Key URI: a tap on it opens the authenticator app on the
    /// same phone; the QR code holds the same text.
    pub otpauth_uri: String,
    /// The QR code of `otpauth_uri`: one string per row, `1` dark and `0`
    /// light modules, without the quiet zone. Drawn by the app itself.
    pub qr_rows: Vec<String>,
}

/// Starts setting up TOTP with a new secret (a set-up that was started but not
/// confirmed is replaced). Needs the password typed within the last 10
/// minutes (`POST /me/reauthenticate`). TOTP is on only after
/// `POST /me/totp/confirm`.
#[utoipa::path(
    post,
    path = "/me/totp/setup",
    tag = "me",
    responses(
        (status = 200, description = "The new secret; it is shown only now", body = TotpSetup),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`reauthentication_required`: type the password again first", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`totp_already_enabled`: switch it off first", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn setup(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<TotpSetup>, ApiError> {
    if !user.0.recently_authenticated() {
        return Err(ApiError::ReauthenticationRequired);
    }
    let profile = db::users::profile(&state.pool, user.id())
        .await?
        .ok_or(ApiError::Unauthorized)?;
    let secret = totp::new_secret();
    let stored = totp::encrypt(state.config.secret_key.expose(), user.id(), &secret);
    if !db::totp::start(&state.pool, user.id(), &stored).await? {
        return Err(ApiError::Conflict("totp_already_enabled"));
    }
    let instance = db::instance::public_settings(&state.pool).await?;
    let otpauth_uri =
        totp::otpauth_uri(&instance.instance_name, &profile.username, secret.expose());
    Ok(Json(TotpSetup {
        secret: totp::secret_base32(secret.expose()),
        qr_rows: totp::qr_rows(&otpauth_uri),
        otpauth_uri,
    }))
}

/// The recovery codes, shown once.
#[derive(Debug, Serialize, ToSchema)]
pub struct RecoveryCodes {
    /// 10 codes; each can be used once instead of a TOTP code. Only their
    /// hashes are stored: this is the only time they can be seen.
    pub recovery_codes: Vec<String>,
}

/// Confirms the set-up with a code from the app: TOTP is on from now, and the
/// answer holds the 10 recovery codes. Every other session of the user ends.
/// Needs the password typed within the last 10 minutes.
#[utoipa::path(
    post,
    path = "/me/totp/confirm",
    tag = "me",
    request_body = TotpCode,
    responses(
        (status = 200, description = "TOTP is on", body = RecoveryCodes),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`reauthentication_required`: type the password again first", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`totp_not_started` (no set-up running) or `totp_already_enabled`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`code`: `incorrect`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "`too_many_requests`: rate limit; see `Retry-After`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn confirm(
    State(state): State<AppState>,
    user: CurrentUser,
    client: ClientIp,
    ApiJson(body): ApiJson<TotpCode>,
) -> Result<Json<RecoveryCodes>, ApiError> {
    if !user.0.recently_authenticated() {
        return Err(ApiError::ReauthenticationRequired);
    }
    // Guessing here gains nothing (the user made the secret), but every code
    // check is rate limited.
    let id = user.id();
    attempt::limit_user(&state, client, Kind::Totp, id).await?;
    let mut tx = state.pool.begin().await?;
    let credential = db::totp::find_for_update(&mut tx, id)
        .await?
        .ok_or(ApiError::Conflict("totp_not_started"))?;
    if credential.confirmed() {
        return Err(ApiError::Conflict("totp_already_enabled"));
    }
    let secret = totp::decrypt(state.config.secret_key.expose(), id, &credential.secret_enc)
        .ok_or(ApiError::Conflict("totp_not_started"))?;
    let Code::Totp(code) = totp::parse_code(&body.code) else {
        return Err(ApiError::field("code", "incorrect"));
    };
    let now = totp::step_of(totp::now_unix());
    let step = totp::matching_step(secret.expose(), &code, now, None)
        .ok_or_else(|| ApiError::field("code", "incorrect"))?;
    db::totp::confirm(
        &mut *tx,
        id,
        i64::try_from(step).map_err(ApiError::internal)?,
    )
    .await?;
    let codes = new_recovery_codes(&mut tx, state.config.secret_key.expose(), id).await?;
    let sessions_ended = end_other_sessions(&mut tx, &user).await?;
    db::audit::record(
        &mut *tx,
        Some(id),
        Action::TotpEnabled,
        Some(("user", id)),
        json!({ "sessions_ended": sessions_ended }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(codes))
}

/// Makes 10 new recovery codes and stores their hashes in place of the old ones.
async fn new_recovery_codes(
    conn: &mut PgConnection,
    secret_key: &[u8; 32],
    user_id: Uuid,
) -> Result<RecoveryCodes, ApiError> {
    let codes = totp::new_recovery_codes();
    let hashes: Vec<Vec<u8>> = codes
        .iter()
        .map(|code| totp::recovery_hash(secret_key, user_id, &code.expose().replace('-', "")))
        .collect();
    db::totp::replace_recovery_codes(conn, user_id, &hashes).await?;
    Ok(RecoveryCodes {
        recovery_codes: codes.iter().map(|code| code.expose().clone()).collect(),
    })
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DisableTotp {
    pub password: String,
    /// A TOTP code or a recovery code.
    pub code: String,
}

/// Switches TOTP off; needs the password and a code (or a recovery code).
/// Wrong passwords and wrong codes are paused like logins. Every other
/// session of the user ends.
#[utoipa::path(
    post,
    path = "/me/totp/disable",
    tag = "me",
    request_body = DisableTotp,
    responses(
        (status = 204, description = "TOTP is off; the recovery codes are deleted"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`totp_not_enabled`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`password`: `incorrect`; `code`: `incorrect`, or `locked` (TOTP codes refused after 100 wrong ones: use a recovery code)", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "`too_many_requests`: rate limit or pause; see `Retry-After`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 503, description = "`busy`: too many password checks at once; see `Retry-After`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn disable(
    State(state): State<AppState>,
    user: CurrentUser,
    client: ClientIp,
    ApiJson(body): ApiJson<DisableTotp>,
) -> Result<Response, ApiError> {
    let id = user.id();
    let limited = attempt::limit_user(&state, client, Kind::PasswordCheck, id).await?;
    if !db::totp::is_enabled(&state.pool, id).await? {
        return Err(ApiError::Conflict("totp_not_enabled"));
    }
    // The password, counted like the current password at a password change.
    let password_attempt = limited.begin(&state, user_hash(id), Some(id)).await?;
    let stored = db::users::password_hash(&state.pool, id).await?;
    let verified = password_attempt
        .unless_error(
            &state,
            state
                .auth
                .hasher
                .verify(&body.password, stored.as_deref())
                .await,
        )
        .await?;
    if verified == Verified::No {
        return Ok(wrong_password(&state, &user, password_attempt, "password").await);
    }
    {
        let mut conn = state.pool.acquire().await?;
        password_attempt.succeeded(&mut conn).await?;
    }
    // Then the code, counted like the TOTP step of a login.
    let code_attempt = limited
        .checking(Kind::Totp)
        .begin(&state, totp_hash(id), Some(id))
        .await?;
    let mut tx = state.pool.begin().await?;
    let factor = match check_code(&state, &mut tx, id, &body.code).await? {
        Checked::Accepted { factor, .. } => factor,
        Checked::Wrong => {
            drop(tx);
            return Err(code_failed(
                &state,
                code_attempt,
                id,
                ApiError::field("code", "incorrect"),
            )
            .await);
        }
        Checked::Locked => {
            drop(tx);
            return Err(code_attempt.abandoned(&state, locked()).await);
        }
        Checked::NotEnabled => {
            drop(tx);
            return Err(code_attempt
                .abandoned(&state, ApiError::Conflict("totp_not_enabled"))
                .await);
        }
    };
    code_attempt.succeeded(&mut tx).await?;
    db::totp::remove(&mut tx, id).await?;
    let sessions_ended = end_other_sessions(&mut tx, &user).await?;
    db::audit::record(
        &mut *tx,
        Some(id),
        Action::TotpDisabled,
        Some(("user", id)),
        json!({ "second_factor": factor.as_str(), "sessions_ended": sessions_ended }),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// Replaces the recovery codes with 10 new ones (the old ones stop working).
/// Needs the password typed within the last 10 minutes and a current code
/// (TOTP or an unused recovery code).
#[utoipa::path(
    post,
    path = "/me/totp/recovery-codes",
    tag = "me",
    request_body = TotpCode,
    responses(
        (status = 200, description = "The new recovery codes, shown only now", body = RecoveryCodes),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`reauthentication_required`: type the password again first", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`totp_not_enabled`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`code`: `incorrect` or `locked`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "`too_many_requests`: rate limit or pause; see `Retry-After`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn renew_recovery_codes(
    State(state): State<AppState>,
    user: CurrentUser,
    client: ClientIp,
    ApiJson(body): ApiJson<TotpCode>,
) -> Result<Json<RecoveryCodes>, ApiError> {
    if !user.0.recently_authenticated() {
        return Err(ApiError::ReauthenticationRequired);
    }
    let id = user.id();
    let code_attempt = attempt::limit_user(&state, client, Kind::Totp, id)
        .await?
        .begin(&state, totp_hash(id), Some(id))
        .await?;
    let mut tx = state.pool.begin().await?;
    match check_code(&state, &mut tx, id, &body.code).await? {
        Checked::Accepted { .. } => {}
        Checked::Wrong => {
            drop(tx);
            return Err(code_failed(
                &state,
                code_attempt,
                id,
                ApiError::field("code", "incorrect"),
            )
            .await);
        }
        Checked::Locked => {
            drop(tx);
            return Err(code_attempt.abandoned(&state, locked()).await);
        }
        Checked::NotEnabled => {
            drop(tx);
            return Err(code_attempt
                .abandoned(&state, ApiError::Conflict("totp_not_enabled"))
                .await);
        }
    }
    code_attempt.succeeded(&mut tx).await?;
    let codes = new_recovery_codes(&mut tx, state.config.secret_key.expose(), id).await?;
    db::audit::record(
        &mut *tx,
        Some(id),
        Action::TotpRecoveryCodesRenewed,
        Some(("user", id)),
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(codes))
}
