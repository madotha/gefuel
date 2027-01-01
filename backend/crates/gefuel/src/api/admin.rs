//! `/admin`: instance administration. Only instance admins (checked by the
//! access layer for the whole prefix, and again by [`AdminUser`]).

use axum::{
    Json,
    extract::{Query, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    access::AdminUser,
    api::{
        extract::{ApiJson, ApiPath},
        instance::LANGUAGES,
    },
    auth::{PasswordLogin, throttle::totp_hash},
    channels::ChannelKind,
    currency,
    db::{
        self,
        audit::Action,
        instance::{Sharing, Switches},
    },
    error::{ApiError, FieldError, ProblemDoc},
    maps::MapPicture,
    web::AppState,
};

const PAGE_SIZE: i64 = 100;

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub struct AuditQuery {
    /// Cursor: the `next_cursor` of the previous page.
    pub before: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AuditEntry {
    pub id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    pub at: OffsetDateTime,
    pub actor_user_id: Option<Uuid>,
    pub action: String,
    pub target_type: Option<String>,
    pub target_id: Option<Uuid>,
    /// Details of the action (never secrets).
    #[schema(value_type = Object)]
    pub detail: serde_json::Value,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AuditPage {
    /// Newest first.
    pub entries: Vec<AuditEntry>,
    /// Pass as `before` for the next page; `null` on the last page.
    pub next_cursor: Option<Uuid>,
}

/// The audit log: logins, failures, pauses, password and session changes,
/// admin actions. 100 entries per page, newest first.
#[utoipa::path(
    get,
    path = "/audit-log",
    tag = "admin",
    params(AuditQuery),
    responses(
        (status = 200, description = "One page of entries", body = AuditPage),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: not an instance admin", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn audit_log(
    State(state): State<AppState>,
    _admin: AdminUser,
    query: Result<Query<AuditQuery>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<AuditPage>, ApiError> {
    let Query(query) = query.map_err(|_| ApiError::field("before", "invalid"))?;
    let rows = db::audit::page(&state.pool, query.before, PAGE_SIZE + 1).await?;
    let more = rows.len() > usize::try_from(PAGE_SIZE).unwrap_or(usize::MAX);
    let entries: Vec<AuditEntry> = rows
        .into_iter()
        .take(usize::try_from(PAGE_SIZE).unwrap_or(usize::MAX))
        .map(|row| AuditEntry {
            id: row.id,
            at: row.at,
            actor_user_id: row.actor_user_id,
            action: row.action,
            target_type: row.target_type,
            target_id: row.target_id,
            detail: row.detail,
        })
        .collect();
    let next_cursor = if more {
        entries.last().map(|entry| entry.id)
    } else {
        None
    };
    Ok(Json(AuditPage {
        entries,
        next_cursor,
    }))
}

/// All instance settings (admins only).
#[derive(Debug, Serialize, ToSchema)]
#[allow(clippy::struct_excessive_bools)] // independent switches
pub struct InstanceSettings {
    pub instance_name: String,
    /// Language for people who have not picked one (`de` or `en`).
    pub default_language: String,
    /// ISO 4217 code, proposed for new vehicles.
    pub default_currency: String,
    /// `all`, or `break_glass` (only admins may use the password form).
    pub password_login: String,
    /// `admins` or `everyone`: who may invite people without an account.
    pub invite_new_users: String,
    /// Owners may share a vehicle by picking a person from the accounts of this
    /// instance.
    pub share_from_list: bool,
    /// Owners may share a vehicle with a link.
    pub share_by_link: bool,
    /// The page with links to fuel price services is on for everyone.
    pub fuel_price_links: bool,
    /// Costs other than fuel can be logged. Off: the app does not offer them and the API takes no
    /// new ones; those that are there stay, count and can be changed.
    pub costs_enabled: bool,
    /// The page for finding fuel stations is on for everyone.
    pub station_finder: bool,
    /// Everyone can switch on push messages for their devices. Off: none are sent.
    pub push_enabled: bool,
    /// People can get their reminders by mail, too. It works once `mail_configured` is true.
    pub mail_reminders: bool,
    /// The settings of the mail server are there (`SMTP_HOST` and more).
    pub mail_configured: bool,
    pub telegram_reminders: bool,
    /// The bot is there (`TELEGRAM_BOT_TOKEN`).
    pub telegram_configured: bool,
    pub discord_reminders: bool,
    /// Always true: Discord needs no settings.
    pub discord_configured: bool,
    /// Vehicles can have a photo. Off: none is shown and none is taken; those that are there stay stored.
    pub photos_enabled: bool,
    /// Everyone can make keys with which other programs read what they see. Off: no new ones, and those that are
    /// there rest.
    pub access_keys_enabled: bool,
    /// How many keys there are that are not over, of all people.
    pub access_key_count: i64,
    /// The picture behind the stations on the map, as it counts now.
    pub map_picture: MapPicture,
    /// It comes from the environment (`MAP_PICTURE`) and cannot be changed here.
    pub map_picture_fixed: bool,
    /// When the first-run setup was finished; `null` while it is not.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub setup_completed_at: Option<OffsetDateTime>,
}

impl InstanceSettings {
    fn new(settings: db::instance::Settings, state: &AppState) -> Self {
        Self {
            instance_name: settings.instance_name,
            default_language: settings.default_language,
            default_currency: settings.default_currency,
            password_login: settings.password_login,
            invite_new_users: settings.invite_new_users,
            share_from_list: settings.share_from_list,
            share_by_link: settings.share_by_link,
            fuel_price_links: settings.fuel_price_links,
            costs_enabled: settings.costs_enabled,
            station_finder: settings.station_finder,
            push_enabled: settings.push_enabled,
            mail_reminders: settings.mail_reminders,
            mail_configured: state.channels.is_configured(ChannelKind::Mail),
            telegram_reminders: settings.telegram_reminders,
            telegram_configured: state.channels.is_configured(ChannelKind::Telegram),
            discord_reminders: settings.discord_reminders,
            discord_configured: state.channels.is_configured(ChannelKind::Discord),
            photos_enabled: settings.photos_enabled,
            access_keys_enabled: settings.access_keys_enabled,
            access_key_count: settings.access_key_count,
            map_picture: state.map_picture.set(&settings.map_picture),
            map_picture_fixed: state.map_picture.fixed().is_some(),
            setup_completed_at: settings.setup_completed_at,
        }
    }
}

#[utoipa::path(
    get,
    path = "/instance",
    tag = "admin",
    responses(
        (status = 200, description = "The settings", body = InstanceSettings),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: not an instance admin", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn instance_settings(
    State(state): State<AppState>,
    _admin: AdminUser,
) -> Result<Json<InstanceSettings>, ApiError> {
    let settings = db::instance::settings(&state.pool).await?;
    Ok(Json(InstanceSettings::new(settings, &state)))
}

/// The settings of the setup wizard (step 2) and the administration.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateInstanceSettings {
    /// 1 to 100 characters (surrounding spaces are removed), no control characters.
    pub instance_name: String,
    /// One of the languages in `GET /instance` (`de`, `en`).
    pub default_language: String,
    /// ISO 4217 code in capitals, e.g. `CHF`.
    pub default_currency: String,
    /// Owners may share a vehicle by picking a person from the accounts of this
    /// instance: every owner then sees the display names of all accounts. Left
    /// out: stays. A change needs the step-up.
    #[serde(default)]
    pub share_from_list: Option<bool>,
    /// Owners may share a vehicle with a link. Switched off, the open links to
    /// vehicles end for good. Left out: stays. A change needs the step-up.
    #[serde(default)]
    pub share_by_link: Option<bool>,
    /// The page with links to fuel price services (`/prices`, with its entries
    /// in the app) is on for everyone. Left out: stays. No step-up: it only
    /// hides links.
    #[serde(default)]
    pub fuel_price_links: Option<bool>,
    /// Costs other than fuel can be logged. Left out: stays. No step-up: nothing is deleted or
    /// hidden.
    #[serde(default)]
    pub costs_enabled: Option<bool>,
    /// The page for finding fuel stations (`/stations`, with its entries in the app) is on for
    /// everyone. Left out: stays. No step-up: the endpoints it asks are there either way.
    #[serde(default)]
    pub station_finder: Option<bool>,
    /// People can switch on push messages for their devices. Off: none are sent; the devices stay
    /// stored. Left out: stays. No step-up.
    #[serde(default)]
    pub push_enabled: Option<bool>,
    /// People can get their reminders by mail, Telegram or Discord. Off: none are sent and none can
    /// be added; the channels stay stored. Left out: stays. No step-up.
    #[serde(default)]
    pub mail_reminders: Option<bool>,
    #[serde(default)]
    pub telegram_reminders: Option<bool>,
    #[serde(default)]
    pub discord_reminders: Option<bool>,
    /// Vehicles can have a photo. Off: none is shown and none is taken; those that are there stay stored, and
    /// their owners can remove them with `DELETE`. Left out: stays. No step-up.
    #[serde(default)]
    pub photos_enabled: Option<bool>,
    /// Other programs can read with a key. Off: no new keys, and those that are there rest until it is on
    /// again. Left out: stays. No step-up: a key shows nobody more than they see.
    #[serde(default)]
    pub access_keys_enabled: Option<bool>,
    /// The picture behind the stations on the map. Left out: stays. With `osm` every user's
    /// browser asks `OpenStreetMap`'s server for the picture: say so before.
    #[serde(default)]
    pub map_picture: Option<MapPicture>,
}

/// Longest instance name, in characters.
pub const INSTANCE_NAME_MAX: usize = 100;

impl UpdateInstanceSettings {
    /// The cleaned values, or every rejected field at once.
    fn validate(&self) -> Result<(String, &str, &str), ApiError> {
        let mut errors = Vec::new();
        let name = self.instance_name.trim();
        if name.is_empty() {
            errors.push(FieldError::new("instance_name", "required"));
        } else if name.chars().count() > INSTANCE_NAME_MAX {
            errors.push(FieldError::new("instance_name", "too_long"));
        } else if crate::text::has_hidden(name) {
            errors.push(FieldError::new("instance_name", "invalid"));
        }
        if !LANGUAGES.contains(&self.default_language.as_str()) {
            errors.push(FieldError::new("default_language", "unsupported"));
        }
        if !currency::is_known(&self.default_currency) {
            errors.push(FieldError::new("default_currency", "unknown_currency"));
        }
        if errors.is_empty() {
            Ok((
                name.to_owned(),
                &self.default_language,
                &self.default_currency,
            ))
        } else {
            Err(ApiError::Validation(errors))
        }
    }

    /// The switches as they shall be: what is left out stays.
    fn switches(&self, before: Switches) -> Switches {
        Switches {
            fuel_price_links: self.fuel_price_links.unwrap_or(before.fuel_price_links),
            costs_enabled: self.costs_enabled.unwrap_or(before.costs_enabled),
            station_finder: self.station_finder.unwrap_or(before.station_finder),
            push_enabled: self.push_enabled.unwrap_or(before.push_enabled),
            mail_reminders: self.mail_reminders.unwrap_or(before.mail_reminders),
            telegram_reminders: self.telegram_reminders.unwrap_or(before.telegram_reminders),
            discord_reminders: self.discord_reminders.unwrap_or(before.discord_reminders),
            photos_enabled: self.photos_enabled.unwrap_or(before.photos_enabled),
            access_keys_enabled: self
                .access_keys_enabled
                .unwrap_or(before.access_keys_enabled),
        }
    }
}

/// Saves the settings. Changing how vehicles can be shared (`share_from_list`,
/// `share_by_link`) needs the step-up; people who have access to a vehicle
/// keep it. Switching the links off revokes the open ones for good.
#[utoipa::path(
    put,
    path = "/instance",
    tag = "admin",
    request_body = UpdateInstanceSettings,
    responses(
        (status = 200, description = "Saved; the settings now", body = InstanceSettings),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: not an instance admin; `reauthentication_required`: to change how vehicles are shared, type the password again first", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`instance_name`: `required`, `too_long`, `invalid`; `default_language`: `unsupported`; `default_currency`: `unknown_currency`; `map_picture`: `fixed` (set by the environment)", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn update_instance_settings(
    State(state): State<AppState>,
    admin: AdminUser,
    ApiJson(body): ApiJson<UpdateInstanceSettings>,
) -> Result<Json<InstanceSettings>, ApiError> {
    let (name, language, currency) = body.validate()?;
    let before_picture = state.map_picture.refresh(&state.pool).await?;
    let picture = body
        .map_picture
        .filter(|picture| *picture != before_picture);
    if picture.is_some() && state.map_picture.fixed().is_some() {
        return Err(ApiError::field("map_picture", "fixed"));
    }
    let mut tx = state.pool.begin().await?;
    let before = db::instance::sharing_for_update(&mut *tx).await?;
    let before_switches = db::instance::switches_for_update(&mut *tx).await?;
    let sharing = Sharing {
        from_list: body.share_from_list.unwrap_or(before.from_list),
        by_link: body.share_by_link.unwrap_or(before.by_link),
    };
    if sharing != before && !admin.0.0.recently_authenticated() {
        return Err(ApiError::ReauthenticationRequired);
    }
    let switches = body.switches(before_switches);
    let settings = db::instance::update_basics(
        &mut *tx,
        &name,
        language,
        currency,
        sharing,
        switches,
        picture.map(MapPicture::as_str),
    )
    .await?;
    let mut detail = json!({
        "instance_name": settings.instance_name,
        "default_language": settings.default_language,
        "default_currency": settings.default_currency,
    });
    if sharing != before {
        detail["share_from_list"] = json!(sharing.from_list);
        detail["share_by_link"] = json!(sharing.by_link);
    }
    if switches.fuel_price_links != before_switches.fuel_price_links {
        detail["fuel_price_links"] = json!(switches.fuel_price_links);
    }
    if switches.costs_enabled != before_switches.costs_enabled {
        detail["costs_enabled"] = json!(switches.costs_enabled);
    }
    if switches.station_finder != before_switches.station_finder {
        detail["station_finder"] = json!(switches.station_finder);
    }
    if switches.push_enabled != before_switches.push_enabled {
        detail["push_enabled"] = json!(switches.push_enabled);
    }
    for (name, before, now) in [
        (
            "mail_reminders",
            before_switches.mail_reminders,
            switches.mail_reminders,
        ),
        (
            "telegram_reminders",
            before_switches.telegram_reminders,
            switches.telegram_reminders,
        ),
        (
            "discord_reminders",
            before_switches.discord_reminders,
            switches.discord_reminders,
        ),
        (
            "photos_enabled",
            before_switches.photos_enabled,
            switches.photos_enabled,
        ),
        (
            "access_keys_enabled",
            before_switches.access_keys_enabled,
            switches.access_keys_enabled,
        ),
    ] {
        if now != before {
            detail[name] = json!(now);
        }
    }
    if let Some(picture) = picture {
        detail["map_picture"] = json!(picture);
    }
    if before.by_link && !sharing.by_link {
        let revoked = db::invitations::revoke_all_to_vehicles(&mut *tx).await?;
        detail["invitations_revoked"] = json!(revoked);
    }
    db::audit::record(
        &mut *tx,
        Some(admin.0.id()),
        Action::InstanceSettingsChanged,
        None,
        detail,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(InstanceSettings::new(settings, &state)))
}

/// Finishes the first-run setup wizard (sets `setup_completed_at`). Calling it
/// again changes nothing.
#[utoipa::path(
    post,
    path = "/setup/complete",
    tag = "admin",
    responses(
        (status = 200, description = "Finished; the settings now", body = InstanceSettings),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: not an instance admin", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn complete_setup(
    State(state): State<AppState>,
    admin: AdminUser,
) -> Result<Json<InstanceSettings>, ApiError> {
    let mut tx = state.pool.begin().await?;
    if db::instance::complete_setup(&mut *tx).await? {
        db::audit::record(
            &mut *tx,
            Some(admin.0.id()),
            Action::SetupCompleted,
            None,
            json!({}),
        )
        .await?;
    }
    let settings = db::instance::settings(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(InstanceSettings::new(settings, &state)))
}

/// Removes another user's TOTP (lost phone and no recovery codes left) and
/// ends all their sessions. The user signs in with the password alone until
/// they set it up again. Audited. Needs the admin's password typed within the
/// last 10 minutes (`POST /me/reauthenticate`). An admin's own TOTP is
/// switched off in their settings (password and code), so a borrowed admin
/// session cannot remove it; another enabled admin's TOTP is refused too
/// (`409 target_is_admin`: remove the role first, or use `gefuel admin
/// reset-totp` on the host). Also revokes the user's open invitations.
#[utoipa::path(
    delete,
    path = "/users/{id}/totp",
    tag = "admin",
    params(("id" = Uuid, Path, description = "User ID")),
    responses(
        (status = 204, description = "The user has no TOTP now (also when they had none)"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: not an instance admin; `reauthentication_required`: type the password again first", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`own_account`: use the settings for your own TOTP; `target_is_admin`: remove the admin role first", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn reset_user_totp(
    State(state): State<AppState>,
    admin: AdminUser,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<StatusCode, ApiError> {
    let admin_id = admin.0.id();
    if !admin.0.0.recently_authenticated() {
        return Err(ApiError::ReauthenticationRequired);
    }
    if id == admin_id {
        return Err(ApiError::Conflict("own_account"));
    }
    let mut tx = state.pool.begin().await?;
    let (_, target) = super::users::begin_change(&mut tx, admin_id, id).await?;
    super::users::refuse_admin_target(&target)?;
    let removed = db::totp::remove(&mut tx, id).await?;
    // Pauses from wrong codes no longer mean anything.
    db::login_failures::forget(&mut *tx, &[totp_hash(id)]).await?;
    if removed {
        // Whoever has the lost phone may have a session too.
        let sessions_ended = db::sessions::delete_all_of_user(&mut *tx, id).await?;
        let invitations_revoked = db::invitations::revoke_all_of(&mut *tx, id).await?;
        db::audit::record(
            &mut *tx,
            Some(admin_id),
            Action::TotpReset,
            Some(("user", id)),
            json!({
                "via": "admin",
                "sessions_ended": sessions_ended,
                "invitations_revoked": invitations_revoked,
            }),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The password-login mode.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PasswordLoginMode {
    /// Everyone with a password may use the password form.
    All,
    /// Only instance admins (break-glass, for when the identity provider is
    /// down); everyone else signs in with single sign-on.
    BreakGlass,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdatePasswordLogin {
    pub password_login: PasswordLoginMode, // repo-check: allow (a type, no value)
    /// Switch to `break_glass` although users without a linked identity would
    /// then be unable to sign in (see `users_without_single_sign_on`).
    #[serde(default)]
    pub confirm: bool,
}

/// Limits the password form to admins (`break_glass`) or opens it to everyone
/// again (`all`). Needs the admin's step-up. `break_glass` is refused while
/// single sign-on is not configured, and while no enabled admin has a password
/// (nobody could get in if the provider were down). While enabled users who
/// are no admin have no linked identity, switching to `break_glass` needs
/// `confirm: true` (else `409 users_without_single_sign_on` with their number
/// in `affected_users`). Sessions that are open stay open. From the host,
/// `gefuel admin enable-password-login` always switches back to `all`.
#[utoipa::path(
    put,
    path = "/instance/password-login",
    tag = "admin",
    request_body = UpdatePasswordLogin,
    responses(
        (status = 200, description = "Saved; the settings now", body = InstanceSettings),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: not an instance admin; `reauthentication_required`: type the password again first", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`oidc_not_configured`, `no_break_glass_admin`, `users_without_single_sign_on` (see `affected_users`; send `confirm: true`)", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`body`: `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn set_password_login(
    State(state): State<AppState>,
    admin: AdminUser,
    ApiJson(body): ApiJson<UpdatePasswordLogin>,
) -> Result<Json<InstanceSettings>, ApiError> {
    if !admin.0.0.recently_authenticated() {
        return Err(ApiError::ReauthenticationRequired);
    }
    let mode = match body.password_login {
        PasswordLoginMode::All => PasswordLogin::All,
        PasswordLoginMode::BreakGlass => PasswordLogin::BreakGlass,
    };
    let mut tx = state.pool.begin().await?;
    let before = db::instance::password_login_for_update(&mut *tx).await?;
    if mode == PasswordLogin::BreakGlass {
        if state.oidc.is_none() {
            return Err(ApiError::Conflict("oidc_not_configured"));
        }
        if db::instance::break_glass_admins(&mut *tx).await? == 0 {
            return Err(ApiError::Conflict("no_break_glass_admin"));
        }
        if before != mode.as_str() && !body.confirm {
            let count = db::oidc::users_without_identity(&mut *tx).await?;
            if count > 0 {
                return Err(ApiError::UsersWithoutSingleSignOn { count });
            }
        }
    }
    let settings = db::instance::set_password_login(&mut *tx, mode.as_str()).await?;
    if before != mode.as_str() {
        db::audit::record(
            &mut *tx,
            Some(admin.0.id()),
            Action::PasswordLoginChanged,
            None,
            json!({ "to": mode.as_str(), "via": "admin" }),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(InstanceSettings::new(settings, &state)))
}

/// Who may invite people who have no account yet.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum InviteNewUsers {
    /// Only instance admins (the default).
    Admins,
    /// Every signed-in user.
    Everyone,
}

impl InviteNewUsers {
    fn as_str(self) -> &'static str {
        match self {
            Self::Admins => "admins",
            Self::Everyone => "everyone",
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateInviteNewUsers {
    pub invite_new_users: InviteNewUsers,
}

/// Lets every user invite new people (`everyone`) or only admins (`admins`).
/// Back to `admins`, the open invitations of users who are no admin stop
/// working (and come back if it is switched again before they expire). Needs
/// the admin's step-up; audited.
#[utoipa::path(
    put,
    path = "/instance/invite-new-users",
    tag = "admin",
    request_body = UpdateInviteNewUsers,
    responses(
        (status = 200, description = "Saved; the settings now", body = InstanceSettings),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: not an instance admin; `reauthentication_required`: type the password again first", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`body`: `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn set_invite_new_users(
    State(state): State<AppState>,
    admin: AdminUser,
    ApiJson(body): ApiJson<UpdateInviteNewUsers>,
) -> Result<Json<InstanceSettings>, ApiError> {
    if !admin.0.0.recently_authenticated() {
        return Err(ApiError::ReauthenticationRequired);
    }
    let value = body.invite_new_users.as_str();
    let mut tx = state.pool.begin().await?;
    let before = db::instance::settings(&mut *tx).await?.invite_new_users;
    let settings = db::instance::set_invite_new_users(&mut *tx, value).await?;
    if before != value {
        db::audit::record(
            &mut *tx,
            Some(admin.0.id()),
            Action::InstanceSettingsChanged,
            None,
            json!({ "invite_new_users": value }),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Json(InstanceSettings::new(settings, &state)))
}
