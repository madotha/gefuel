//! `/auth`: password login and logout.

use axum::{
    Extension, Json,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::json;
use utoipa::ToSchema;

use crate::{
    access::CurrentUser,
    api::{extract::ApiJson, me::MeResponse},
    auth::{
        AuthMethod, Principal, SessionState,
        attempt::{self, Kind},
        password::Verified,
        session::{ABSOLUTE_LIFETIME, Token, short_user_agent},
        throttle::username_hash,
        username,
    },
    client_ip::ClientIp,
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

/// Password login. Unknown user, wrong password, disabled account and an
/// account without a password all get the same answer in the same time.
#[utoipa::path(
    post,
    path = "/auth/login",
    tag = "auth",
    request_body = LoginRequest,
    responses(
        (status = 200, description = "Signed in; sets the session cookie (a new session ID every time)", body = MeResponse),
        (status = 401, description = "`invalid_credentials`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit or login pause; see `Retry-After`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 503, description = "`busy`: too many password checks at once; see `Retry-After`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn login(
    State(state): State<AppState>,
    client: ClientIp,
    previous: Option<Extension<Principal>>,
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
    db::login_failures::release(&mut tx, &attempt.key, attempt.network).await?;
    db::login_failures::remember_network(&mut tx, user.id, attempt.network).await?;
    // A generated first-run password is now used: no new one at the next start.
    db::users::mark_password_used(&mut *tx, user.id).await?;
    // A new session ID at every login: whatever session the browser had before
    // is ended, so a planted or old session cannot carry over.
    if let Some(Extension(previous)) = previous
        && let Some(id) = previous.session_id()
    {
        db::sessions::delete(&mut *tx, id).await?;
    }
    db::sessions::purge_expired_of_user(&mut *tx, user.id).await?;
    let session_id = db::sessions::create(
        &mut *tx,
        &token.hash(),
        user.id,
        SessionState::Active.as_str(),
        AuthMethod::Password.as_str(),
        short_user_agent(&headers).as_deref(),
    )
    .await?;
    db::audit::record(
        &mut *tx,
        Some(user.id),
        Action::LoginSucceeded,
        Some(("session", session_id)),
        json!({ "method": AuthMethod::Password.as_str() }),
    )
    .await?;
    let profile = db::users::profile(&mut *tx, user.id)
        .await?
        .ok_or(ApiError::InvalidCredentials)?;
    tx.commit().await?;
    tracing::info!(user_id = %user.id, "login");

    let cookie = state.auth.cookie.set(&token, ABSOLUTE_LIFETIME);
    Ok((
        [(header::SET_COOKIE, cookie)],
        Json(MeResponse::from(profile)),
    )
        .into_response())
}

/// Ends the current session and removes the cookie.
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
    user: CurrentUser,
) -> Result<Response, ApiError> {
    if let Some(id) = user.0.session_id() {
        db::sessions::delete(&state.pool, id).await?;
        db::audit::record(
            &state.pool,
            Some(user.id()),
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
