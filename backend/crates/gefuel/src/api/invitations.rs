//! `/invitations`: links that let a new person create an account.
//!
//! - No email: the creator gets the link once (`POST /invitations`) and shares
//!   it. The token (32 random bytes) is in the link's fragment
//!   (`/invite#<token>`), which browsers never send to a server, and travels
//!   to the API only in request bodies; only its SHA-256 is stored. It never
//!   appears in a URL the server sees, a log or the audit log.
//! - Admins may always invite; other users only while `invite_new_users` is
//!   `everyone`. Creating one needs the step-up: a new account is a lasting
//!   way in, so a borrowed unlocked phone must not make one.
//! - The public routes (`check`, `accept`, `accept/oidc`) are strictly rate
//!   limited and answer every token that leads to no open invitation (wrong,
//!   used, revoked, expired) the same way: `404 invitation_invalid`.

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    access::CurrentUser,
    api::{
        auth_routes::open_session,
        extract::{ApiJson, ApiPath},
        me::MeResponse,
        oidc::{AuthorizationRedirect, begin_signup},
    },
    auth::{
        AuthMethod, PasswordLogin,
        attempt::{self, Kind},
        password,
        session::{ABSOLUTE_LIFETIME, Token},
        username,
    },
    client_ip::ClientIp,
    db::{self, audit::Action, invitations::Open},
    error::{ApiError, FieldError, ProblemDoc},
    web::AppState,
};

/// Open invitations one user may have at a time.
pub const MAX_OPEN_PER_USER: i64 = 20;
/// Longest note, in characters.
pub const NOTE_MAX: usize = 100;
/// Longest display name, in characters.
pub const DISPLAY_NAME_MAX: usize = 100;

#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateInvitation {
    /// Who it is for (1 to 100 characters, no control characters), so the
    /// list can be told apart. Only the creator and admins see it.
    #[serde(default)]
    pub note: Option<String>,
}

/// A new invitation. The link is shown this once: only a hash of its token
/// is kept.
#[derive(Debug, Serialize, ToSchema)]
pub struct CreatedInvitation {
    pub id: Uuid,
    /// `PUBLIC_URL` + `/invite#` + the token. Share it with the person.
    pub link: String,
    pub note: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
}

/// An open invitation in the list.
#[derive(Debug, Serialize, ToSchema)]
pub struct InvitationInfo {
    pub id: Uuid,
    pub note: Option<String>,
    pub created_by: Uuid,
    /// The creator's username.
    pub created_by_username: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
}

/// The note, trimmed; empty means none.
fn parse_note(note: Option<&str>) -> Result<Option<String>, ApiError> {
    let Some(note) = note.map(str::trim).filter(|note| !note.is_empty()) else {
        return Ok(None);
    };
    if note.chars().count() > NOTE_MAX {
        return Err(ApiError::field("note", "too_long"));
    }
    if crate::text::has_hidden(note) {
        return Err(ApiError::field("note", "invalid"));
    }
    Ok(Some(note.to_owned()))
}

/// Creates an invitation and returns its link, once. Admins may always
/// invite, other users only while `invite_new_users` is `everyone` (else
/// `403 forbidden`). Needs the step-up (password typed, or a sign-in at the
/// provider, within the last 10 minutes). Valid for 7 days, single use. At
/// most 20 open invitations per user.
#[utoipa::path(
    post,
    path = "/invitations",
    tag = "invitations",
    request_body = CreateInvitation,
    responses(
        (status = 201, description = "Created; `link` is shown only now", body = CreatedInvitation),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: only admins may invite; `reauthentication_required`: type the password again first", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`too_many_open_invitations`: revoke one first", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`note`: `too_long`, `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<CreateInvitation>,
) -> Result<Response, ApiError> {
    let note = parse_note(body.note.as_deref())?;
    let profile = db::users::profile(&state.pool, user.id())
        .await?
        .ok_or(ApiError::Unauthorized)?;
    if !profile.can_invite {
        return Err(ApiError::Forbidden);
    }
    if !user.0.recently_authenticated() {
        return Err(ApiError::ReauthenticationRequired);
    }
    let token = Token::generate();
    let mut tx = state.pool.begin().await?;
    // One at a time per user, so the limit holds under concurrent requests.
    db::users::target_for_update(&mut *tx, user.id()).await?;
    if db::invitations::open_count_of(&mut *tx, user.id()).await? >= MAX_OPEN_PER_USER {
        return Err(ApiError::Conflict("too_many_open_invitations"));
    }
    let created =
        db::invitations::create(&mut *tx, &token.hash(), note.as_deref(), user.id()).await?;
    db::audit::record(
        &mut *tx,
        Some(user.id()),
        Action::InvitationCreated,
        Some(("invitation", created.id)),
        json!({ "expires_at": created.expires_at.unix_timestamp() }),
    )
    .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedInvitation {
            id: created.id,
            link: format!("{}/invite#{}", state.config.public_url, token.expose()),
            note,
            expires_at: created.expires_at,
        }),
    )
        .into_response())
}

/// Open invitations, newest first: all of them for admins, one's own for
/// everyone else. The links are not shown again.
#[utoipa::path(
    get,
    path = "/invitations",
    tag = "invitations",
    responses(
        (status = 200, description = "Open invitations", body = Vec<InvitationInfo>),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Vec<InvitationInfo>>, ApiError> {
    let whose = if user.0.is_admin() {
        None
    } else {
        Some(user.id())
    };
    let open = db::invitations::list_open(&state.pool, whose).await?;
    Ok(Json(
        open.into_iter()
            .map(|invitation| InvitationInfo {
                id: invitation.id,
                note: invitation.note,
                created_by: invitation.created_by,
                created_by_username: invitation.creator_username,
                created_at: invitation.created_at,
                expires_at: invitation.expires_at,
            })
            .collect(),
    ))
}

/// Revokes an open invitation: one's own, or (admins) anyone's. Another
/// user's invitation, and one that is used, revoked or expired, gives 404.
#[utoipa::path(
    delete,
    path = "/invitations/{id}",
    tag = "invitations",
    params(("id" = Uuid, Path, description = "Invitation ID from the list")),
    responses(
        (status = 204, description = "Revoked: the link no longer works"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn revoke(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<StatusCode, ApiError> {
    let whose = if user.0.is_admin() {
        None
    } else {
        Some(user.id())
    };
    let mut tx = state.pool.begin().await?;
    let Some(created_by) = db::invitations::revoke(&mut *tx, id, whose).await? else {
        return Err(ApiError::NotFound);
    };
    db::audit::record(
        &mut *tx,
        Some(user.id()),
        Action::InvitationRevoked,
        Some(("invitation", id)),
        json!({ "created_by": created_by }),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// --- Public: the invitation page --------------------------------------------

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct InvitationToken {
    /// The token from the link's fragment.
    pub token: String,
}

/// What the invitation page shows.
#[derive(Debug, Serialize, ToSchema)]
pub struct InvitationPreview {
    /// The display name of the person who sent the invitation.
    pub invited_by: String,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
}

/// The open invitation for a typed token. A token of the wrong shape, and one
/// that leads to no open invitation, get the same answer; refusals are audited
/// at most once a minute per client network (never the token).
async fn open_invitation(
    state: &AppState,
    client: ClientIp,
    typed: &str,
) -> Result<Open, ApiError> {
    let found = match Token::parse(typed.trim()) {
        Some(token) => {
            let mut conn = state.pool.acquire().await?;
            db::invitations::find_open_by_token(&mut conn, &token.hash()).await?
        }
        None => None,
    };
    if let Some(open) = found {
        return Ok(open);
    }
    let network = client.network().to_string();
    if state
        .auth
        .limiters
        .audit_allowed(Action::InvitationRefused.as_str(), network.as_bytes())
    {
        tracing::warn!(client_ip = %client.0, "invitation refused");
        db::audit::record(
            &state.pool,
            None,
            Action::InvitationRefused,
            None,
            json!({}),
        )
        .await?;
    }
    Err(ApiError::InvitationInvalid)
}

/// The invitation page asks whether its link works, and by whom it is.
#[utoipa::path(
    post,
    path = "/invitations/check",
    tag = "invitations",
    request_body = InvitationToken,
    responses(
        (status = 200, description = "The invitation is open", body = InvitationPreview),
        (status = 404, description = "`invitation_invalid`: wrong, used, revoked or expired (the same answer for all)", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit; see `Retry-After`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn check(
    State(state): State<AppState>,
    client: ClientIp,
    ApiJson(body): ApiJson<InvitationToken>,
) -> Result<Json<InvitationPreview>, ApiError> {
    attempt::limit(&state, client, Kind::Invitation).await?;
    let open = open_invitation(&state, client, &body.token).await?;
    Ok(Json(InvitationPreview {
        invited_by: open.invited_by,
        expires_at: open.expires_at,
    }))
}

/// A typed display name, checked: trimmed, at most [`DISPLAY_NAME_MAX`]
/// characters, no control or invisible format characters. Empty means none
/// (`Ok(None)`); the error is the field error code. Shared by sign-up, the
/// provider's `name` claim and `PATCH /me`.
pub(crate) fn check_display_name(typed: Option<&str>) -> Result<Option<String>, &'static str> {
    let Some(name) = typed.map(str::trim).filter(|name| !name.is_empty()) else {
        return Ok(None);
    };
    if name.chars().count() > DISPLAY_NAME_MAX {
        return Err("too_long");
    }
    if crate::text::has_hidden(name) {
        return Err("invalid");
    }
    Ok(Some(name.to_owned()))
}

/// Username and display name of a new account, checked.
pub(crate) struct NewAccount {
    pub username: String,
    /// What was typed, if anything. Sign-up with a password uses the
    /// username when it is `None`; with the provider, its `name` claim comes
    /// first.
    pub typed_display_name: Option<String>,
}

impl NewAccount {
    /// Every rejected field at once.
    fn parse(typed_username: &str, display_name: Option<&str>) -> Result<Self, ApiError> {
        let mut errors = Vec::new();
        let username = username::canonical(typed_username);
        if username.is_none() {
            errors.push(FieldError::new(
                "username",
                if typed_username.trim().is_empty() {
                    "required"
                } else {
                    "invalid"
                },
            ));
        }
        let username = username.filter(|name| {
            if username::is_reserved(name) {
                errors.push(FieldError::new("username", "reserved"));
                return false;
            }
            true
        });
        let typed_display_name = match check_display_name(display_name) {
            Ok(name) => name,
            Err(code) => {
                errors.push(FieldError::new("display_name", code));
                None
            }
        };
        match username {
            Some(username) if errors.is_empty() => Ok(Self {
                username,
                typed_display_name,
            }),
            _ => Err(ApiError::Validation(errors)),
        }
    }

    /// The display name for a password sign-up: the typed one or the username.
    fn display_name(&self) -> &str {
        self.typed_display_name.as_deref().unwrap_or(&self.username)
    }

    /// Refuses a username that is taken (checked again when the account is
    /// created). Only asked after the invitation was found open: whoever
    /// learns which names exist holds a valid invitation.
    async fn check_free(&self, state: &AppState) -> Result<(), ApiError> {
        if db::users::id_by_username(&state.pool, &self.username)
            .await?
            .is_some()
        {
            return Err(ApiError::field("username", "taken"));
        }
        Ok(())
    }
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AcceptInvitation {
    pub token: String,
    /// ASCII letters, digits, `.`, `_`, `-`, 1 to 64 characters; stored in
    /// lower case. A few official-sounding names (`admin`, `support`, …) are
    /// reserved.
    pub username: String,
    /// Shown to others (later: on shared vehicles). Default: the username. At
    /// most 100 characters, no control or invisible format characters.
    #[serde(default)]
    pub display_name: Option<String>,
    /// 12 to 128 characters, not a common password, not the username.
    pub password: String,
}

/// Accepts an invitation with a username and password: creates the account
/// (no admin), uses up the invitation and signs the new user in (new
/// session; a session the browser had before ends). Refused with `403
/// password_login_disabled` while the password form is limited to admins
/// (break-glass): such an account could not sign in; use
/// `POST /invitations/accept/oidc`.
#[utoipa::path(
    post,
    path = "/invitations/accept",
    tag = "invitations",
    request_body = AcceptInvitation,
    responses(
        (status = 200, description = "Account created and signed in; sets the session cookie", body = MeResponse),
        (status = 403, description = "`password_login_disabled`: sign up with single sign-on instead", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`invitation_invalid`: wrong, used, revoked or expired", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`username`: `required`, `invalid`, `reserved` (e.g. `admin`, `support`), `taken`; `display_name`: `too_long`, `invalid`; `password`: `too_short`, `too_long`, `too_common`, `same_as_username`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit; see `Retry-After`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 503, description = "`busy`: too many password checks at once; see `Retry-After`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn accept(
    State(state): State<AppState>,
    client: ClientIp,
    headers: HeaderMap,
    ApiJson(body): ApiJson<AcceptInvitation>,
) -> Result<Response, ApiError> {
    attempt::limit(&state, client, Kind::Invitation).await?;
    open_invitation(&state, client, &body.token).await?;
    let mode = db::instance::password_login(&state.pool).await?;
    if PasswordLogin::effective(&mode, state.oidc.is_some()) == PasswordLogin::BreakGlass {
        return Err(ApiError::PasswordLoginDisabled);
    }
    let account = NewAccount::parse(&body.username, body.display_name.as_deref())?;
    if let Err(rejected) = password::check_new(&body.password, &account.username) {
        return Err(ApiError::field("password", rejected.code()));
    }
    account.check_free(&state).await?;
    let hash = state.auth.hasher.hash(&body.password).await?;

    let Some(token_value) = Token::parse(body.token.trim()) else {
        return Err(ApiError::InvitationInvalid);
    };
    let session = Token::generate();
    let mut tx = state.pool.begin().await?;
    // Checked again under a lock: two accepts at once make one account.
    let Some(invitation) =
        db::invitations::lock_open_by_token(&mut tx, &token_value.hash()).await?
    else {
        return Err(ApiError::InvitationInvalid);
    };
    let Some(user_id) = db::users::create(
        &mut *tx,
        &account.username,
        account.display_name(),
        Some(&hash),
    )
    .await?
    else {
        return Err(ApiError::field("username", "taken"));
    };
    db::invitations::mark_accepted(&mut *tx, invitation.id, user_id).await?;
    db::audit::record(
        &mut *tx,
        Some(user_id),
        Action::InvitationAccepted,
        Some(("invitation", invitation.id)),
        json!({ "via": "password", "invited_by": invitation.created_by }),
    )
    .await?;
    if let Some(previous) = state.auth.cookie.read(&headers) {
        db::sessions::delete_by_token(&mut *tx, &previous.hash()).await?;
    }
    db::login_failures::remember_network(&mut tx, user_id, client.network()).await?;
    let me = open_session(
        &mut tx,
        &session,
        user_id,
        AuthMethod::Password,
        &headers,
        json!({ "method": AuthMethod::Password.as_str(), "via": "invitation" }),
    )
    .await?;
    tx.commit().await?;
    tracing::info!(%user_id, "sign-up with an invitation");
    let cookie = state.auth.cookie.set(&session, ABSOLUTE_LIFETIME);
    Ok(([(header::SET_COOKIE, cookie)], Json(me)).into_response())
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AcceptWithProvider {
    pub token: String,
    /// The same rules as for `POST /invitations/accept`.
    pub username: String,
    /// Default: the `name` the provider sends (if it passes the same
    /// checks), else the username.
    #[serde(default)]
    pub display_name: Option<String>,
}

/// Accepts an invitation through the identity provider: checks the
/// invitation and the username, then answers with the provider's sign-in
/// page (and the flow cookie). After a new sign-in there, the callback
/// creates the account (no password) with that username, links the identity,
/// uses up the invitation and signs the new user in (redirect to `/`); errors
/// return to `/invite?oidc_error=<code>`. An identity that has an account
/// already is refused (`already_linked`).
#[utoipa::path(
    post,
    path = "/invitations/accept/oidc",
    tag = "invitations",
    request_body = AcceptWithProvider,
    responses(
        (status = 200, description = "Go to `authorization_url`; sets the flow cookie", body = AuthorizationRedirect),
        (status = 404, description = "`invitation_invalid`: wrong, used, revoked or expired; `not_found`: single sign-on is not configured", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`username`: `required`, `invalid`, `reserved` (e.g. `admin`, `support`), `taken`; `display_name`: `too_long`, `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "Rate limit; see `Retry-After`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 503, description = "`oidc_unavailable`: the identity provider cannot be reached", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn accept_with_provider(
    State(state): State<AppState>,
    client: ClientIp,
    ApiJson(body): ApiJson<AcceptWithProvider>,
) -> Result<Response, ApiError> {
    if state.oidc.is_none() {
        return Err(ApiError::NotFound);
    }
    attempt::limit(&state, client, Kind::Invitation).await?;
    let invitation = open_invitation(&state, client, &body.token).await?;
    let account = NewAccount::parse(&body.username, body.display_name.as_deref())?;
    account.check_free(&state).await?;
    begin_signup(
        &state,
        invitation.id,
        &account.username,
        account.typed_display_name.as_deref(),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(result: Result<NewAccount, ApiError>) -> Vec<(String, String)> {
        match result {
            Err(ApiError::Validation(errors)) => {
                errors.into_iter().map(|e| (e.field, e.code)).collect()
            }
            Err(other) => panic!("unexpected {other}"),
            Ok(_) => Vec::new(),
        }
    }

    #[test]
    fn new_accounts_follow_the_rules() {
        let account = NewAccount::parse(" Sam ", None).unwrap();
        assert_eq!(account.username, "sam");
        assert_eq!(account.typed_display_name, None);
        assert_eq!(account.display_name(), "sam");
        let account = NewAccount::parse("sam", Some("  Sam K.  ")).unwrap();
        assert_eq!(account.display_name(), "Sam K.");
        assert_eq!(
            codes(NewAccount::parse("", Some(&"x".repeat(101)))),
            [
                ("username".to_owned(), "required".to_owned()),
                ("display_name".to_owned(), "too_long".to_owned())
            ]
        );
        assert_eq!(
            codes(NewAccount::parse("Admin", Some("Sam\u{202e}"))),
            [
                ("username".to_owned(), "reserved".to_owned()),
                ("display_name".to_owned(), "invalid".to_owned())
            ]
        );
        assert_eq!(
            codes(NewAccount::parse("sam", Some("Sam\u{200b}K"))),
            [("display_name".to_owned(), "invalid".to_owned())]
        );
        assert_eq!(
            codes(NewAccount::parse("a b", Some("bell\u{7}"))),
            [
                ("username".to_owned(), "invalid".to_owned()),
                ("display_name".to_owned(), "invalid".to_owned())
            ]
        );
    }

    #[test]
    fn notes_are_short_and_printable() {
        assert_eq!(parse_note(None).unwrap(), None);
        assert_eq!(parse_note(Some("   ")).unwrap(), None);
        assert_eq!(parse_note(Some(" Sam ")).unwrap().as_deref(), Some("Sam"));
        assert!(parse_note(Some(&"x".repeat(101))).is_err());
        assert!(parse_note(Some("a\nb")).is_err());
        assert!(parse_note(Some("Sam\u{2066}x\u{2069}")).is_err());
        assert!(parse_note(Some("\u{feff}Sam")).is_err());
    }
}
