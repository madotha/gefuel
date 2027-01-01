//! `/me`: the signed-in user's account, password and sessions.

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgConnection;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    access::CurrentUser,
    api::{
        extract::{ApiJson, ApiPath},
        fuel_stops::parse_odometer,
        invitations::check_display_name,
        vehicles::decimal_text,
    },
    auth::{
        SessionState,
        attempt::{self, Attempt, Kind},
        password::{self, Verified},
        session::{ABSOLUTE_LIFETIME, Token, short_user_agent},
        throttle::user_hash,
        username,
    },
    board::{Board, ChangeBoard},
    client_ip::ClientIp,
    config::{Config, DEFAULT_SOURCE_URL},
    currency,
    db::{self, audit::Action, users::Profile},
    error::{ApiError, FieldError, ProblemDoc},
    form_fields::{ChangeFormFields, FormFields},
    history_columns::{self, HistoryColumn},
    version::{self, Release},
    web::AppState,
};

/// Wrong current passwords in one session before it is ended.
pub const MAX_PASSWORD_FAILURES_PER_SESSION: i32 = 10;

/// The signed-in user's own account.
#[derive(Debug, Serialize, ToSchema)]
#[allow(clippy::struct_excessive_bools)] // independent facts of one account, as the API sends them
pub struct MeResponse {
    pub id: Uuid,
    pub username: String,
    pub display_name: String,
    pub is_admin: bool,
    pub must_change_password: bool,
    /// `None`: the instance default.
    pub language: Option<String>,
    /// The theme: `system`, `light` or `dark`.
    pub color_mode: String,
    /// An instance admin, and the first-run setup is not finished: the app
    /// shows the setup wizard.
    pub setup_pending: bool,
    /// May create invitations (`POST /invitations`): an instance admin, or
    /// anyone while the instance lets everyone invite.
    pub can_invite: bool,
    /// Whether owners may share a vehicle by picking a person from the accounts
    /// of this instance (an admin's setting).
    pub share_from_list: bool,
    /// Whether owners may share a vehicle with a link (an admin's setting).
    pub share_by_link: bool,
    /// Whether the page with links to fuel price services is on (an admin's
    /// setting): the app shows neither entry when it is off.
    pub fuel_price_links: bool,
    /// Whether costs other than fuel can be logged (an admin's setting). Off: the app does not offer
    /// them; costs that are there stay.
    pub costs_enabled: bool,
    /// Whether the page for finding fuel stations is on (an admin's setting): the app shows
    /// no entry when it is off.
    pub station_finder: bool,
    /// Whether push messages can be switched on (an admin's setting): the app does not offer them
    /// when it is off.
    pub push_enabled: bool,
    /// Whether to ask `/me/channels`: an admin has switched on reminders by mail, Telegram or Discord, or the user
    /// has such a channel.
    pub reminder_channels: bool,
    /// Whether vehicles can have a photo (an admin's setting): the app neither shows nor offers one when it is off.
    pub photos_enabled: bool,
    /// Keys for other programs can be made, and work.
    pub access_keys_enabled: bool,
    /// The user logs fuel only: the app does not offer costs to them. The API answers the same
    /// either way.
    pub costs_hidden: bool,
    /// IANA name (`Europe/Vienna`): the user's day, and the hours of reminders (09:00 to 20:00). `None`:
    /// not told yet, UTC counts; the app sends the browser's.
    pub time_zone: Option<String>,
    /// How many days before to remind of a plan without its own lead. `None`: 30. For a short interval it
    /// is at most 7 days per month of it.
    pub lead_days: Option<i32>,
    /// How many kilometres before; decimal string. `None`: 1000. At most a fifth of the interval.
    pub lead_km: Option<String>,
    /// What a push message says on the lock screen: `hint` (only that something is due) or `detail`
    /// (vehicle, plan and day).
    pub notify_detail: String,
    /// The vehicle the app opens with: any vehicle the user can see (owned or
    /// shared). `None`: no vehicle, or several and none chosen. Kept by the
    /// server: when the default vehicle is deleted, left or no longer shared with
    /// the user, the only remaining vehicle takes its place if there is exactly
    /// one, else none; a user who sees exactly one vehicle and has no default gets
    /// that one.
    pub default_vehicle_id: Option<Uuid>,
    /// The currency new vehicles get (ISO 4217). `None`: the instance's default.
    pub default_currency: Option<String>,
    /// The instance's default currency: what new vehicles get while
    /// `default_currency` is `None`, so a form can prefill it.
    pub instance_currency: String,
    /// The newest release (`X.Y.Z`) whose list of changes the user has closed; the app
    /// shows a newer list once. New accounts start with the running release.
    /// `None`: none closed yet.
    pub news_seen: Option<String>,
    /// The releases with a list of changes, newest first; the web app has the lists in the
    /// same order. (Its files are public and do not name a version.)
    pub news_releases: Vec<String>,
    /// When the user closed the hint to install the app (or first opened the installed
    /// app); it is not shown again on any device. `None`: not yet.
    #[serde(with = "time::serde::rfc3339::option")]
    pub install_hint_closed_at: Option<OffsetDateTime>,
    /// When the account was made. The app does not suggest installing it on the first day.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// Where the user wants the fields of the forms: only what differs from the standard. The
    /// choice counts for all vehicles.
    pub form_fields: FormFields,
    /// The tiles the user chose for the overview, for all vehicles without a choice of their own (`board` of the vehicle). A server that sends this also knows
    /// `tiles` of `/vehicles/{vehicle_id}/summary`; an older one refuses that parameter.
    pub board: Board,
    /// The columns the user chose for the history as a table, besides the day. The app shows them in its own order. Empty: only the day.
    /// `None`: nothing chosen, the standard counts.
    pub history_columns: Option<Vec<HistoryColumn>>,
    /// The version of the running server. Only here, for signed-in users:
    /// nothing public names it (see `/instance` and `/health`).
    pub app_version: String,
    /// Where the source code of the running version is (`SOURCE_URL`; Gefuel's
    /// own repository unless set). Always `https://`.
    pub source_url: String,
}

impl MeResponse {
    #[must_use]
    pub fn new(profile: Profile, config: &Config) -> Self {
        Self {
            id: profile.id,
            username: profile.username,
            display_name: profile.display_name,
            is_admin: profile.is_admin,
            must_change_password: profile.must_change_password,
            language: profile.language,
            color_mode: profile.color_mode,
            setup_pending: profile.setup_pending,
            can_invite: profile.can_invite,
            share_from_list: profile.share_from_list,
            share_by_link: profile.share_by_link,
            fuel_price_links: profile.fuel_price_links,
            costs_enabled: profile.costs_enabled,
            station_finder: profile.station_finder,
            push_enabled: profile.push_enabled,
            reminder_channels: profile.reminder_channels,
            photos_enabled: profile.photos_enabled,
            access_keys_enabled: profile.access_keys_enabled,
            costs_hidden: profile.costs_hidden,
            time_zone: profile.time_zone,
            lead_days: profile.lead_days,
            lead_km: profile.lead_km.map(decimal_text),
            notify_detail: profile.notify_detail,
            default_vehicle_id: profile.default_vehicle_id,
            default_currency: profile.default_currency,
            instance_currency: profile.instance_currency,
            news_seen: profile.news_seen,
            news_releases: version::NEWS.map(str::to_owned).to_vec(),
            install_hint_closed_at: profile.install_hint_closed_at,
            created_at: profile.created_at,
            form_fields: FormFields::stored(&profile.form_fields),
            board: Board::stored(&profile.board),
            history_columns: history_columns::stored(profile.history_columns.as_deref()),
            app_version: version::FULL.to_owned(),
            source_url: config
                .source_url
                .clone()
                .unwrap_or_else(|| DEFAULT_SOURCE_URL.to_owned()),
        }
    }
}

#[utoipa::path(
    get,
    path = "/me",
    tag = "me",
    responses(
        (status = 200, description = "The account", body = MeResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`password_change_required`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn me(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<MeResponse>, ApiError> {
    let profile = db::users::profile(&state.pool, user.id())
        .await?
        .ok_or(ApiError::Unauthorized)?;
    Ok(Json(MeResponse::new(profile, &state.config)))
}

/// Present (even as `null`) or left out: `None` when left out.
fn present<'de, T, D>(deserializer: D) -> Result<Option<T>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// The fields to change; a field left out stays as it is.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateProfile {
    /// Shown to others. 1 to 100 characters, no control or invisible format
    /// characters; empty means the username. The same rules as at sign-up.
    #[serde(default)]
    pub display_name: Option<String>,
    /// A vehicle the user can see (owned or shared). `null`: none chosen (a user
    /// who sees exactly one vehicle gets that one anyway).
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Uuid>)]
    pub default_vehicle_id: Option<Option<Uuid>>,
    /// ISO 4217 code in capitals, for new vehicles. `null`: the instance's default.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub default_currency: Option<Option<String>>,
    /// The theme: `system` (follow the device), `light` or `dark`.
    #[serde(default)]
    pub color_mode: Option<String>,
    /// The user closed the list of changes of this release (`X.Y.Z`, at most the
    /// running one). An older one than the stored one changes nothing.
    #[serde(default)]
    pub news_seen: Option<String>,
    /// `true`: no hint to install the app any more, on every device. There is no way
    /// back, so `false` is refused.
    #[serde(default)]
    pub install_hint_closed: Option<bool>,
    /// Where fields of the forms stand from now on; what is not named stays.
    #[serde(default)]
    pub form_fields: Option<ChangeFormFields>,
    /// `true`: the app does not offer costs to this user; `false`: it does.
    #[serde(default)]
    pub costs_hidden: Option<bool>,
    /// IANA name, as the browser tells it.
    #[serde(default)]
    pub time_zone: Option<String>,
    /// 0 to 366. `null`: the app's default.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<i64>)]
    pub lead_days: Option<Option<i64>>,
    /// Kilometres, 0 or more, up to 1 decimal. `null`: the app's default.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    pub lead_km: Option<Option<String>>,
    /// `hint` or `detail`.
    #[serde(default)]
    pub notify_detail: Option<String>,
    /// Every column of the history besides the day, each once; it replaces the whole list, and an empty one is a choice, too.
    /// `null`: the standard.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<Vec<HistoryColumn>>, max_items = 24)]
    pub history_columns: Option<Option<Vec<String>>>,
}

/// The release in `news_seen`: not newer than this server, or a list the user has never
/// seen would stay hidden after the next update.
fn check_news_seen(typed: &str) -> Result<(), &'static str> {
    let release = Release::parse(typed).ok_or("invalid")?;
    if Release::parse(version::running()).is_some_and(|running| release > running) {
        return Err("out_of_range");
    }
    Ok(())
}

/// The columns of the history as they are stored; `None`: left out, `Some(None)`: the standard.
#[allow(clippy::option_option)]
fn check_history_columns(
    body: &UpdateProfile,
    errors: &mut Vec<FieldError>,
) -> Option<Option<String>> {
    let ids = body.history_columns.as_ref()?;
    match ids.as_deref().map(history_columns::choose).transpose() {
        Ok(chosen) => Some(chosen.map(|columns| json!(columns).to_string())),
        Err(code) => {
            errors.push(FieldError::new("history_columns", code));
            None
        }
    }
}

/// The longest lead, in days.
const LEAD_DAYS_MAX: i64 = 366;

/// The checked fields about reminders; `None`: left out.
#[allow(clippy::option_option)] // left out, or emptied
struct Reminding {
    time_zone: Option<String>,
    lead_days: Option<Option<i32>>,
    lead_km: Option<Option<Decimal>>,
    notify_detail: Option<String>,
}

impl Reminding {
    async fn check(
        state: &AppState,
        body: &UpdateProfile,
        errors: &mut Vec<FieldError>,
    ) -> Result<Self, ApiError> {
        if let Some(name) = &body.time_zone
            && !db::users::is_time_zone(&state.pool, name).await?
        {
            errors.push(FieldError::new("time_zone", "unknown"));
        }
        let lead_days = body.lead_days.map(|typed| {
            let days = typed.filter(|days| (0..=LEAD_DAYS_MAX).contains(days));
            if days != typed {
                errors.push(FieldError::new("lead_days", "out_of_range"));
            }
            days.and_then(|days| i32::try_from(days).ok())
        });
        let lead_km = body.lead_km.as_ref().map(|typed| {
            let km = typed.as_deref().map(parse_odometer).transpose();
            km.unwrap_or_else(|code| {
                errors.push(FieldError::new("lead_km", code));
                None
            })
        });
        if let Some(detail) = &body.notify_detail
            && !NOTIFY_DETAILS.contains(&detail.as_str())
        {
            errors.push(FieldError::new("notify_detail", "unknown"));
        }
        Ok(Self {
            notify_detail: body.notify_detail.clone(),
            time_zone: body.time_zone.clone(),
            lead_days,
            lead_km,
        })
    }

    async fn store(self, conn: &mut PgConnection, user_id: Uuid) -> Result<(), sqlx::Error> {
        if let Some(name) = &self.time_zone {
            db::users::set_time_zone(&mut *conn, user_id, name).await?;
        }
        if let Some(days) = self.lead_days {
            db::users::set_lead_days(&mut *conn, user_id, days).await?;
        }
        if let Some(km) = self.lead_km {
            db::users::set_lead_km(&mut *conn, user_id, km).await?;
        }
        if let Some(detail) = &self.notify_detail {
            db::users::set_notify_detail(&mut *conn, user_id, detail).await?;
        }
        Ok(())
    }
}

/// The values `color_mode` takes (also the database's `CHECK`).
const COLOR_MODES: [&str; 3] = ["system", "light", "dark"];
/// The values `notify_detail` takes.
const NOTIFY_DETAILS: [&str; 2] = ["hint", "detail"];

/// Changes the signed-in user's display name (the username stays), default
/// vehicle, default currency, theme, the list of changes they have seen, the closed hint to
/// install the app, where the fields of the forms stand, whether costs are offered, the time zone, how early
/// to remind, what a push message says and the columns of the history; fields left out stay. Needs no step-up:
/// it only changes how the name is shown and how the app looks and what it opens
/// with. Not audited: it is a display preference.
#[utoipa::path(
    patch,
    path = "/me",
    operation_id = "update_me",
    tag = "me",
    request_body = UpdateProfile,
    responses(
        (status = 200, description = "The account as it is now", body = MeResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`password_change_required`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`display_name`: `too_long`, `invalid`; `default_vehicle_id`: `unknown` (no vehicle the user can see, or an archived one); `default_currency`: `unknown_currency`; `color_mode`: `unknown` (not `system`, `light` or `dark`); `news_seen`: `invalid`, `out_of_range` (newer than the running release); `install_hint_closed`: `invalid` (`false`); `form_fields`: `invalid` (a place that this field cannot have); `time_zone`: `unknown`; `lead_days`: `out_of_range`; `lead_km`: `invalid`, `out_of_range`, `too_many_decimals`; `notify_detail`: `unknown`; `history_columns`: `too_many` (more than 24), `unknown` (a column this server does not know), `duplicate`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<UpdateProfile>,
) -> Result<Json<MeResponse>, ApiError> {
    let mut errors = Vec::new();
    let typed_name = match body
        .display_name
        .as_deref()
        .map(|name| check_display_name(Some(name)))
    {
        None => None,
        Some(Ok(typed)) => Some(typed),
        Some(Err(code)) => {
            errors.push(FieldError::new("display_name", code));
            None
        }
    };
    if let Some(Some(code)) = &body.default_currency
        && !currency::is_known(code)
    {
        errors.push(FieldError::new("default_currency", "unknown_currency"));
    }
    if let Some(mode) = &body.color_mode
        && !COLOR_MODES.contains(&mode.as_str())
    {
        errors.push(FieldError::new("color_mode", "unknown"));
    }
    if let Some(Err(code)) = body.news_seen.as_deref().map(check_news_seen) {
        errors.push(FieldError::new("news_seen", code));
    }
    if body.install_hint_closed == Some(false) {
        errors.push(FieldError::new("install_hint_closed", "invalid"));
    }
    let history_columns = check_history_columns(&body, &mut errors);
    let reminding = Reminding::check(&state, &body, &mut errors).await?;
    if !errors.is_empty() {
        return Err(ApiError::Validation(errors));
    }

    let mut tx = state.pool.begin().await?;
    let profile = db::users::profile(&mut *tx, user.id())
        .await?
        .ok_or(ApiError::Unauthorized)?;
    if let Some(Some(vehicle_id)) = body.default_vehicle_id
        && !db::vehicles::can_be_default(&mut *tx, vehicle_id, user.id()).await?
    {
        return Err(ApiError::field("default_vehicle_id", "unknown"));
    }
    if let Some(typed) = typed_name {
        let display_name = typed.unwrap_or_else(|| profile.username.clone());
        if display_name != profile.display_name {
            db::users::set_display_name(&mut *tx, user.id(), &display_name).await?;
            db::audit::record(
                &mut *tx,
                Some(user.id()),
                Action::DisplayNameChanged,
                Some(("user", user.id())),
                json!({ "from": profile.display_name, "to": display_name }),
            )
            .await?;
        }
    }
    if let Some(currency) = &body.default_currency {
        db::users::set_default_currency(&mut *tx, user.id(), currency.as_deref()).await?;
    }
    if let Some(mode) = &body.color_mode {
        db::users::set_color_mode(&mut *tx, user.id(), mode).await?;
    }
    if let Some(release) = &body.news_seen {
        db::users::set_news_seen(&mut *tx, user.id(), release).await?;
    }
    if body.install_hint_closed == Some(true) {
        db::users::close_install_hint(&mut *tx, user.id()).await?;
    }
    if let Some(hidden) = body.costs_hidden {
        db::users::set_costs_hidden(&mut *tx, user.id(), hidden).await?;
    }
    reminding.store(&mut tx, user.id()).await?;
    if let Some(columns) = history_columns {
        db::users::set_history_columns(&mut *tx, user.id(), columns.as_deref()).await?;
    }
    if let Some(change) = body.form_fields {
        let stored = db::users::lock_form_fields(&mut *tx, user.id())
            .await?
            .ok_or(ApiError::Unauthorized)?;
        let mut fields = FormFields::stored(&stored);
        fields
            .change(change)
            .map_err(|code| ApiError::field("form_fields", code))?;
        let fields = serde_json::to_string(&fields).map_err(ApiError::internal)?;
        db::users::set_form_fields(&mut *tx, user.id(), &fields).await?;
    }
    if let Some(vehicle_id) = body.default_vehicle_id {
        db::users::set_default_vehicle(&mut *tx, user.id(), vehicle_id).await?;
        db::vehicles::settle_default_vehicle(&mut *tx, user.id()).await?;
    }
    let profile = db::users::profile(&mut *tx, user.id())
        .await?
        .ok_or(ApiError::Unauthorized)?;
    tx.commit().await?;
    Ok(Json(MeResponse::new(profile, &state.config)))
}

/// Chooses the tiles of the overview and their order, for all vehicles of the signed-in user that have no choice
/// of their own (`PATCH /vehicles/{vehicle_id}/board`); `"tiles": null` goes back to the standard. Not audited: it is a display preference.
#[utoipa::path(
    patch,
    path = "/me/board",
    operation_id = "update_board",
    tag = "me",
    request_body = ChangeBoard,
    responses(
        (status = 200, description = "The account as it is now", body = MeResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`password_change_required`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`tiles`: `too_many` (more than 16), `unknown` (a tile this server does not know), `duplicate`; `body`: `invalid`; nothing was changed", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn update_board(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<ChangeBoard>,
) -> Result<Json<MeResponse>, ApiError> {
    let change = body
        .check()
        .map_err(|code| ApiError::field("tiles", code))?;
    if let Some(board) = change {
        let board = board.unwrap_or_default();
        db::users::set_board(&state.pool, user.id(), &board.to_stored().to_string()).await?;
    }
    let profile = db::users::profile(&state.pool, user.id())
        .await?
        .ok_or(ApiError::Unauthorized)?;
    Ok(Json(MeResponse::new(profile, &state.config)))
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangePassword {
    /// Required, unless the account has no password yet (sign-in through the
    /// provider only): then it is not needed (and ignored), but the step-up is.
    #[serde(default)]
    pub current_password: Option<String>,
    pub new_password: String,
    /// Instance admins only: a new username at the same time (first-run setup:
    /// another name than `admin`). Same rules as at login: ASCII letters,
    /// digits, `.`, `_`, `-`, 1 to 64 characters, stored in lower case.
    #[serde(default)]
    pub new_username: Option<String>,
    /// Revoke the keys of other programs, too. Left out: yes.
    #[serde(default)]
    pub revoke_access_keys: Option<bool>,
}

/// Needs the current password, or, for an account without one (it signs in
/// through the identity provider only), the step-up (a sign-in at the provider
/// within the last 10 minutes; else `403 reauthentication_required`) instead:
/// that sets a first password, so the account can also sign in with it (and
/// the second factor, if on) while the provider is down. Ends every session of the user, including other
/// devices, and starts a new one for this browser (new ID). The new password:
/// 12 to 128 characters, not a common password, not the (new) username. Wrong
/// current passwords are paused like logins; after 10 in one session the
/// session ends (401). Instance admins may change their username in the same
/// step (`new_username`); for other users that field is refused.
#[utoipa::path(
    post,
    path = "/me/password",
    tag = "me",
    request_body = ChangePassword,
    responses(
        (status = 204, description = "Changed; sets the cookie of a new session"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`reauthentication_required`: an account without a password needs a recent sign-in at the provider first", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`current_password`: `required`, `incorrect`; `new_password`: `too_short`, `too_long`, `too_common`, `same_as_username`, `unchanged`; `new_username`: `invalid`, `taken`, `not_allowed`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "`too_many_requests`: rate limit or pause; see `Retry-After`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 503, description = "`busy`: too many password checks at once; see `Retry-After`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn change_password(
    State(state): State<AppState>,
    user: CurrentUser,
    client: ClientIp,
    headers: HeaderMap,
    ApiJson(body): ApiJson<ChangePassword>,
) -> Result<Response, ApiError> {
    let profile = db::users::profile(&state.pool, user.id())
        .await?
        .ok_or(ApiError::Unauthorized)?;
    // Rules first: they need no password check and reveal nothing.
    let new_username = match body.new_username.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(_) if !profile.is_admin => return Err(ApiError::field("new_username", "not_allowed")),
        Some(typed) => match username::canonical(typed) {
            None => return Err(ApiError::field("new_username", "invalid")),
            Some(name) if name == profile.username => None,
            Some(name) => Some(name),
        },
    };
    let username = new_username.as_deref().unwrap_or(&profile.username);
    if let Err(rejected) = password::check_new(&body.new_password, username) {
        return Err(ApiError::field("new_password", rejected.code()));
    }
    // Only admins get here; for them "taken" reveals nothing new. Checked
    // again when renaming (a concurrent rename).
    if let Some(name) = &new_username
        && db::users::id_by_username(&state.pool, name)
            .await?
            .is_some()
    {
        return Err(ApiError::field("new_username", "taken"));
    }
    if body.current_password.as_deref() == Some(body.new_password.as_str()) {
        return Err(ApiError::field("new_password", "unchanged"));
    }
    // The strict rate limit comes before any password work.
    let limited = attempt::limit_user(&state, client, Kind::PasswordChange, user.id()).await?;
    let stored = db::users::password_hash(&state.pool, user.id()).await?;
    let (hash, attempt) =
        match authorize_new_password(&state, &user, limited, &body, stored.as_deref()).await? {
            Authorized::Go(hash, attempt) => (hash, attempt),
            Authorized::Refused(response) => return Ok(response),
        };

    let token = Token::generate();
    let mut tx = state.pool.begin().await?;
    // A concurrent change (or a login rehash) in between: refuse, the user
    // retries with the password that is now current.
    let current = db::users::password_hash_for_update(&mut *tx, user.id()).await?;
    if current != stored {
        return Err(ApiError::field("current_password", "incorrect"));
    }
    if let Some(attempt) = &attempt {
        db::login_failures::release(&mut tx, &attempt.key, attempt.network).await?;
    }
    if let Some(name) = &new_username {
        if !db::users::rename(&mut *tx, user.id(), name).await? {
            return Err(ApiError::field("new_username", "taken"));
        }
        db::audit::record(
            &mut *tx,
            Some(user.id()),
            Action::UsernameChanged,
            Some(("user", user.id())),
            json!({ "from": profile.username, "to": name }),
        )
        .await?;
    }
    db::users::set_password(&mut *tx, user.id(), &hash).await?;
    // Every other device signs in again; this one gets a new session and keeps its push messages.
    let session = user.0.session().ok_or(ApiError::Unauthorized)?;
    db::sessions::delete_others_of_user(&mut *tx, user.id(), session.session_id).await?;
    let keys_revoked = if body.revoke_access_keys.unwrap_or(true) {
        db::access_keys::delete_all_of_user(&mut *tx, user.id()).await?
    } else {
        0
    };
    let session_id = db::sessions::create(
        &mut tx,
        &token.hash(),
        user.id(),
        SessionState::Active.as_str(),
        session.auth_method.as_str(),
        short_user_agent(&headers).as_deref(),
    )
    .await?;
    db::push::follow_session(&mut *tx, session.session_id, session_id).await?;
    db::sessions::delete(&mut *tx, session.session_id).await?;
    db::audit::record(
        &mut *tx,
        Some(user.id()),
        Action::PasswordChanged,
        Some(("session", session_id)),
        password_detail(stored.is_none(), keys_revoked),
    )
    .await?;
    tx.commit().await?;

    Ok((
        StatusCode::NO_CONTENT,
        [(
            header::SET_COOKIE,
            state.auth.cookie.set(&token, ABSOLUTE_LIFETIME),
        )],
    )
        .into_response())
}

fn password_detail(first: bool, keys_revoked: u64) -> Value {
    let mut detail = json!({});
    if first {
        detail["first_password"] = json!(true);
    }
    if keys_revoked > 0 {
        detail["access_keys_revoked"] = json!(keys_revoked);
    }
    detail
}

/// Whether a new password may be set: the current one was typed (counted and
/// paused like logins), or the account has none yet and the step-up is fresh.
enum Authorized {
    /// The new password's hash, and the counted attempt (none without a
    /// password to guess).
    Go(String, Option<Attempt>),
    Refused(Response),
}

async fn authorize_new_password(
    state: &AppState,
    user: &CurrentUser,
    limited: attempt::Limited,
    body: &ChangePassword,
    stored: Option<&str>,
) -> Result<Authorized, ApiError> {
    // No password yet (sign-in through the provider only): the step-up stands
    // in for the current password. Nothing is guessed, so nothing is counted.
    if stored.is_none() {
        if !user.0.recently_authenticated() {
            return Err(ApiError::ReauthenticationRequired);
        }
        let hash = state.auth.hasher.hash(&body.new_password).await?;
        return Ok(Authorized::Go(hash, None));
    }
    let Some(current_password) = body.current_password.as_deref() else {
        return Err(ApiError::field("current_password", "required"));
    };
    // Guessing the current password here is paused like logins, counted per
    // user; too many wrong guesses end the session.
    let attempt = limited
        .begin(state, user_hash(user.id()), Some(user.id()))
        .await?;
    let verified = attempt
        .unless_error(
            state,
            state.auth.hasher.verify(current_password, stored).await,
        )
        .await?;
    if verified == Verified::No {
        return Ok(Authorized::Refused(
            wrong_password(state, user, attempt, "current_password").await,
        ));
    }
    let hash = attempt
        .unless_error(state, state.auth.hasher.hash(&body.new_password).await)
        .await?;
    Ok(Authorized::Go(hash, Some(attempt)))
}

/// Wrong password typed by a signed-in user (at a password change, a step-up,
/// switching TOTP off): counted for the pauses and audited; the answer names
/// `field` as `incorrect`. After [`MAX_PASSWORD_FAILURES_PER_SESSION`] in one
/// session, the session ends (401, and the cookie is removed).
pub async fn wrong_password(
    state: &AppState,
    user: &CurrentUser,
    attempt: Attempt,
    field: &str,
) -> Response {
    let answer = attempt
        .failed(state, ApiError::field(field, "incorrect"))
        .await;
    let Some(session_id) = user.0.session_id() else {
        return answer.into_response();
    };
    let ended: Result<bool, ApiError> = async {
        let count = db::sessions::add_password_failure(&state.pool, session_id).await?;
        if count < MAX_PASSWORD_FAILURES_PER_SESSION {
            return Ok(false);
        }
        db::sessions::delete(&state.pool, session_id).await?;
        db::audit::record(
            &state.pool,
            Some(user.id()),
            Action::SessionEnded,
            Some(("session", session_id)),
            json!({ "reason": "password_failures" }),
        )
        .await?;
        Ok(true)
    }
    .await;
    match ended {
        Ok(true) => {
            let mut response = ApiError::Unauthorized.into_response();
            response
                .headers_mut()
                .append(header::SET_COOKIE, state.auth.cookie.clear());
            response
        }
        Ok(false) => answer.into_response(),
        Err(error) => error.into_response(),
    }
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Reauthenticate {
    pub password: String,
}

/// Step-up: the password typed again. For the next 10 minutes this session may
/// change the second factor. Wrong passwords are counted and paused like a
/// wrong current password at a password change (also towards the 10 that end
/// the session).
#[utoipa::path(
    post,
    path = "/me/reauthenticate",
    tag = "me",
    request_body = Reauthenticate,
    responses(
        (status = 204, description = "Confirmed"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`password`: `incorrect`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "`too_many_requests`: rate limit or pause; see `Retry-After`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 503, description = "`busy`: too many password checks at once; see `Retry-After`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn reauthenticate(
    State(state): State<AppState>,
    user: CurrentUser,
    client: ClientIp,
    ApiJson(body): ApiJson<Reauthenticate>,
) -> Result<Response, ApiError> {
    let attempt = attempt::limit_user(&state, client, Kind::PasswordCheck, user.id())
        .await?
        .begin(&state, user_hash(user.id()), Some(user.id()))
        .await?;
    let stored = db::users::password_hash(&state.pool, user.id()).await?;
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
    if verified == Verified::No {
        return Ok(wrong_password(&state, &user, attempt, "password").await);
    }
    let session_id = user.0.session_id().ok_or(ApiError::Unauthorized)?;
    let mut tx = state.pool.begin().await?;
    attempt.succeeded(&mut tx).await?;
    db::sessions::reauthenticated(&mut *tx, session_id).await?;
    db::audit::record(
        &mut *tx,
        Some(user.id()),
        Action::Reauthenticated,
        Some(("session", session_id)),
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// One of the user's sessions (device and last use).
#[derive(Debug, Serialize, ToSchema)]
pub struct SessionInfo {
    pub id: Uuid,
    /// The session this request was made with.
    pub current: bool,
    pub auth_method: String,
    /// When this session began. A password typed again for a step-up does not move it; a changed password or second
    /// factor starts a new session.
    #[serde(with = "time::serde::rfc3339")]
    pub signed_in_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub last_seen_at: OffsetDateTime,
    pub user_agent: Option<String>,
}

#[utoipa::path(
    get,
    path = "/me/sessions",
    tag = "me",
    responses(
        (status = 200, description = "Most recently used first", body = Vec<SessionInfo>),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn sessions(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Vec<SessionInfo>>, ApiError> {
    let current = user.0.session_id();
    let list = db::sessions::list_of_user(&state.pool, user.id()).await?;
    Ok(Json(
        list.into_iter()
            .map(|session| SessionInfo {
                current: Some(session.id) == current,
                id: session.id,
                auth_method: session.auth_method,
                signed_in_at: session.created_at,
                last_seen_at: session.last_seen_at,
                user_agent: session.user_agent,
            })
            .collect(),
    ))
}

/// Signs out every device of the user but this one, with their push messages.
#[utoipa::path(
    delete,
    path = "/me/sessions",
    tag = "me",
    responses(
        (status = 204, description = "Only the session of this request is left; also when there was no other"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn revoke_other_sessions(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<StatusCode, ApiError> {
    let current = user.0.session_id().ok_or(ApiError::Unauthorized)?;
    let mut tx = state.pool.begin().await?;
    let ended = db::sessions::delete_others_of_user(&mut *tx, user.id(), current).await?;
    if ended > 0 {
        db::audit::record(
            &mut *tx,
            Some(user.id()),
            Action::OtherSessionsRevoked,
            Some(("session", current)),
            json!({ "sessions_ended": ended }),
        )
        .await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Signs out one of the user's own sessions ("lost phone"). Someone else's
/// session ID gives 404, exactly like an unknown one.
#[utoipa::path(
    delete,
    path = "/me/sessions/{id}",
    tag = "me",
    params(("id" = Uuid, Path, description = "Session ID from the list")),
    responses(
        (status = 204, description = "Signed out (removes the cookie if it was this session)"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn revoke_session(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Response, ApiError> {
    if !db::sessions::delete_own(&state.pool, id, user.id()).await? {
        return Err(ApiError::NotFound);
    }
    db::audit::record(
        &state.pool,
        Some(user.id()),
        Action::SessionRevoked,
        Some(("session", id)),
        json!({}),
    )
    .await?;
    if user.0.session_id() == Some(id) {
        return Ok((
            StatusCode::NO_CONTENT,
            [(header::SET_COOKIE, state.auth.cookie.clear())],
        )
            .into_response());
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}
