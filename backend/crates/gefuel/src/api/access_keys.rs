//! `/me/access-keys`: the keys with which other programs read what the signed-in user sees, and `/widget`, the numbers
//! for a dashboard.
//!
//! - A key is shown once, in the answer that makes it. Only its hash is stored ([`crate::auth::access_key`]).
//! - Making and renewing one needs the step-up, revoking does not: taking access away gives nobody anything.
//! - What a key may ask for is decided in one place, [`crate::auth::access_key::KeyKind::allows`].

use axum::{Json, extract::State, http::StatusCode};
use rust_decimal::{Decimal, prelude::ToPrimitive};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgConnection;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    access::{
        CurrentUser,
        vehicle::{Read, VehicleAccess},
    },
    api::{
        extract::{ApiJson, ApiPath},
        plans, summary,
        vehicles::{date_text, parse_date},
    },
    auth::access_key::{AccessKey, KeyKind},
    db::{
        self,
        access_keys::{Listed, NewKey},
        audit::Action,
    },
    error::{ApiError, FieldError, ProblemDoc},
    push::message::{Language, category},
    web::AppState,
};

/// Keys of one person, those that are over included.
pub const KEYS_MAX: i64 = 20;
const NAME_MAX: usize = 60;
/// How long a key can be valid, in days.
const VALID_DAYS: [i32; 2] = [90, 365];

#[derive(Debug, Serialize, ToSchema)]
pub struct AccessKeyInfo {
    pub id: Uuid,
    pub name: String,
    pub kind: KeyKind,
    /// The only vehicle it reads; `null`: all that the user sees.
    pub vehicle_id: Option<Uuid>,
    /// `null` with a `vehicle_id`: the user does not see that vehicle any more, and neither does the key.
    pub vehicle_name: Option<String>,
    /// The widget also names what is due next.
    pub show_due: bool,
    /// The beginning of the key, to recognise it: `gfl_` and 8 characters.
    #[schema(example = "gfl_1a2b3c4d")]
    pub prefix: String,
    /// How long it is valid from the day it was made or renewed.
    pub valid_days: i32,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
    /// Over: it reads nothing until it is renewed. It is removed 90 days later.
    pub expired: bool,
    /// Written at most every 5 minutes.
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_used_at: Option<OffsetDateTime>,
}

impl AccessKeyInfo {
    fn new(key: Listed) -> Option<Self> {
        Some(Self {
            id: key.id,
            name: key.name,
            kind: KeyKind::parse(&key.kind)?,
            vehicle_id: key.vehicle_id,
            vehicle_name: key.vehicle_name,
            show_due: key.show_due,
            prefix: format!("gfl_{}", key.prefix),
            valid_days: key.valid_days,
            created_at: key.created_at,
            expires_at: key.expires_at,
            expired: key.expired,
            last_used_at: key.last_used_at,
        })
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateAccessKey {
    /// 1 to 60 characters: which program it is for.
    pub name: String,
    pub kind: KeyKind,
    /// The only vehicle it reads. Required for `widget`; left out or `null` with `read`: all that the user sees.
    #[serde(default)]
    pub vehicle_id: Option<Uuid>,
    /// Only for `widget`: it also names what is due next.
    #[serde(default)]
    pub show_due: bool,
    /// 90 or 365.
    pub valid_days: i32,
}

/// The only answer with the key itself.
#[derive(Serialize, ToSchema)]
pub struct NewAccessKey {
    /// Send it as `Authorization: Bearer <key>`. It is not shown again.
    pub key: String,
    pub info: AccessKeyInfo,
}

/// The user's keys, the newest first, those that are over included.
#[utoipa::path(
    get,
    path = "/me/access-keys",
    operation_id = "list_access_keys",
    tag = "me",
    responses(
        (status = 200, description = "The keys, never the secret part", body = Vec<AccessKeyInfo>),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Vec<AccessKeyInfo>>, ApiError> {
    let keys = db::access_keys::list(&state.pool, user.id(), None).await?;
    Ok(Json(
        keys.into_iter().filter_map(AccessKeyInfo::new).collect(),
    ))
}

/// Makes a key with which another program reads what the user sees, and nothing more. Needs the step-up.
#[utoipa::path(
    post,
    path = "/me/access-keys",
    operation_id = "create_access_key",
    tag = "me",
    request_body = CreateAccessKey,
    responses(
        (status = 201, description = "Made; the key is in this answer only", body = NewAccessKey),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`reauthentication_required`: type the password again first; `access_keys_off`: an admin has switched keys off", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`too_many_access_keys`: the user has 20", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`name`: `required`, `too_long`, `invalid`; `vehicle_id`: `required`, `unknown` (not one the user sees); `show_due`: `not_allowed`; `valid_days`: `out_of_range`; `body`: `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<CreateAccessKey>,
) -> Result<(StatusCode, Json<NewAccessKey>), ApiError> {
    let name = body.check()?;
    may_hand_out(&state, &user).await?;
    if let Some(vehicle_id) = body.vehicle_id {
        VehicleAccess::<Read>::load(&state.pool, vehicle_id, &user)
            .await
            .map_err(|error| match error {
                ApiError::NotFound => ApiError::field("vehicle_id", "unknown"),
                other => other,
            })?;
    }
    let key = AccessKey::generate();
    let mut tx = state.pool.begin().await?;
    if db::access_keys::count_locked(&mut tx, user.id()).await? >= KEYS_MAX {
        return Err(ApiError::Conflict("too_many_access_keys"));
    }
    let id = db::access_keys::create(
        &mut *tx,
        user.id(),
        NewKey {
            name,
            kind: body.kind.as_str(),
            vehicle_id: body.vehicle_id,
            show_due: body.show_due,
            prefix: key.prefix(),
            token_hash: &key.hash(),
            valid_days: body.valid_days,
        },
    )
    .await?;
    let detail = json!({
        "kind": body.kind,
        "vehicle_id": body.vehicle_id,
        "valid_days": body.valid_days,
    });
    audit(&mut tx, &user, Action::AccessKeyCreated, id, detail).await?;
    let info = one(&mut tx, &user, id).await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(NewAccessKey {
            key: key.expose().to_owned(),
            info,
        }),
    ))
}

impl CreateAccessKey {
    /// The name without surrounding spaces, or every rejected field at once.
    fn check(&self) -> Result<&str, ApiError> {
        let mut errors = Vec::new();
        let name = self.name.trim();
        if name.is_empty() {
            errors.push(FieldError::new("name", "required"));
        } else if name.chars().count() > NAME_MAX {
            errors.push(FieldError::new("name", "too_long"));
        } else if crate::text::has_hidden(name) {
            errors.push(FieldError::new("name", "invalid"));
        }
        if self.kind == KeyKind::Widget && self.vehicle_id.is_none() {
            errors.push(FieldError::new("vehicle_id", "required"));
        }
        if self.kind != KeyKind::Widget && self.show_due {
            errors.push(FieldError::new("show_due", "not_allowed"));
        }
        if !VALID_DAYS.contains(&self.valid_days) {
            errors.push(FieldError::new("valid_days", "out_of_range"));
        }
        if errors.is_empty() {
            Ok(name)
        } else {
            Err(ApiError::Validation(errors))
        }
    }
}

async fn may_hand_out(state: &AppState, user: &CurrentUser) -> Result<(), ApiError> {
    if !db::instance::access_keys_enabled(&state.pool).await? {
        return Err(ApiError::AccessKeysOff);
    }
    if !user.0.recently_authenticated() {
        return Err(ApiError::ReauthenticationRequired);
    }
    Ok(())
}

async fn one(
    conn: &mut PgConnection,
    user: &CurrentUser,
    id: Uuid,
) -> Result<AccessKeyInfo, ApiError> {
    db::access_keys::list(conn, user.id(), Some(id))
        .await?
        .pop()
        .and_then(AccessKeyInfo::new)
        .ok_or(ApiError::NotFound)
}

async fn audit(
    conn: &mut PgConnection,
    user: &CurrentUser,
    action: Action,
    id: Uuid,
    detail: Value,
) -> Result<(), ApiError> {
    let target = Some(("access_key", id));
    db::audit::record(conn, Some(user.id()), action, target, detail).await?;
    Ok(())
}

/// Makes a key valid for its `valid_days` again, from now on, also when it is over. The key stays the same. Needs the
/// step-up.
#[utoipa::path(
    post,
    path = "/me/access-keys/{key_id}/renew",
    operation_id = "renew_access_key",
    tag = "me",
    params(("key_id" = Uuid, Path, description = "The key")),
    responses(
        (status = 200, description = "Renewed", body = AccessKeyInfo),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`reauthentication_required`: type the password again first; `access_keys_off`: an admin has switched keys off", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such key of the user", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn renew(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(key_id): ApiPath<Uuid>,
) -> Result<Json<AccessKeyInfo>, ApiError> {
    may_hand_out(&state, &user).await?;
    let mut tx = state.pool.begin().await?;
    if !db::access_keys::renew(&mut tx, key_id, user.id()).await? {
        return Err(ApiError::NotFound);
    }
    audit(&mut tx, &user, Action::AccessKeyRenewed, key_id, json!({})).await?;
    let info = one(&mut tx, &user, key_id).await?;
    tx.commit().await?;
    Ok(Json(info))
}

/// Ends a key at once and for good. No step-up, and also while keys are switched off.
#[utoipa::path(
    delete,
    path = "/me/access-keys/{key_id}",
    operation_id = "revoke_access_key",
    tag = "me",
    params(("key_id" = Uuid, Path, description = "The key")),
    responses(
        (status = 204, description = "Revoked"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such key of the user", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn revoke(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(key_id): ApiPath<Uuid>,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.pool.begin().await?;
    if !db::access_keys::delete_own(&mut *tx, key_id, user.id()).await? {
        return Err(ApiError::NotFound);
    }
    audit(&mut tx, &user, Action::AccessKeyRevoked, key_id, json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// A vehicle in a few numbers, flat, so that a dashboard can name each field. What cannot be known is `null`, never 0.
/// Unlike everywhere else in this API, numbers are numbers: dashboards format them themselves.
#[derive(Debug, Serialize, ToSchema)]
pub struct WidgetResponse {
    pub vehicle: String,
    /// The day of the newest fuel stop, as entered.
    #[schema(format = Date)]
    pub last_stop_date: Option<String>,
    /// 0: today.
    pub days_since_last_stop: Option<i64>,
    pub last_litres: Option<f64>,
    /// What was paid at that stop, in `last_currency`.
    pub last_paid: Option<f64>,
    /// Per litre, after a coupon.
    pub last_price_per_l: Option<f64>,
    pub last_currency: Option<String>,
    /// Over the last 12 months, litres.
    pub consumption_l_per_100km: Option<f64>,
    /// Paid for fuel in the 30 days up to today, in `currency`; `null` without any fuel stop.
    pub fuel_30_days: Option<f64>,
    /// Of the vehicle.
    pub currency: String,
    /// What is due next on a day, if the key was made with it: its title, else what it is, in the user's language.
    /// Never what only the owner sees.
    pub next_due_title: Option<String>,
    #[schema(format = Date)]
    pub next_due_date: Option<String>,
    /// Negative: overdue.
    pub next_due_in_days: Option<i64>,
}

fn number(text: &str) -> Option<f64> {
    text.parse::<Decimal>().ok()?.to_f64()
}

/// The numbers of the vehicle that the key is for. Only with a key of the kind `widget`.
#[utoipa::path(
    get,
    path = "/widget",
    operation_id = "show_widget",
    tag = "vehicles",
    responses(
        (status = 200, description = "The numbers", body = WidgetResponse),
        (status = 401, description = "`unauthorized`: no key, or one that is over, revoked or resting", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: signed in, or a key of another kind", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: the vehicle is deleted or not shared with the user any more", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "`too_many_requests`: more than 60 a minute; see `Retry-After`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn widget(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<WidgetResponse>, ApiError> {
    let key = user.0.key().ok_or(ApiError::Forbidden)?;
    let vehicle_id = key.vehicle_id.ok_or(ApiError::Forbidden)?;
    let access = VehicleAccess::<Read>::load(&state.pool, vehicle_id, &user).await?;
    let reader = db::access_keys::reader(&state.pool, &access).await?;
    let vehicle = db::vehicles::get(&state.pool, &access)
        .await?
        .ok_or(ApiError::NotFound)?;
    let summary = summary::load(&state, &access, None, reader.today).await?;
    let due = if key.show_due {
        plans::next_due(&state, &access).await?
    } else {
        None
    };
    let language = Language::new(&reader.language);
    let last = summary.last_stop.as_ref();
    Ok(Json(WidgetResponse {
        vehicle: vehicle.name,
        last_stop_date: last.map(|stop| stop.local_date.clone()),
        days_since_last_stop: last
            .and_then(|stop| parse_date(&stop.local_date))
            .map(|day| (reader.today - day).whole_days().max(0)),
        last_litres: last.and_then(|stop| number(&stop.volume_l)),
        last_paid: last.and_then(|stop| number(&stop.paid_total)),
        last_price_per_l: last.and_then(|stop| number(&stop.paid_price_per_l)),
        last_currency: last.map(|stop| stop.currency.clone()),
        consumption_l_per_100km: summary.averages.l_per_100km.as_deref().and_then(number),
        fuel_30_days: last.and_then(|_| number(&summary.last_30_days.paid_total)),
        currency: summary.currency,
        next_due_title: due.as_ref().map(|due| {
            due.title
                .clone()
                .unwrap_or_else(|| category(language, due.category.as_str()).to_owned())
        }),
        next_due_date: due.as_ref().map(|due| date_text(due.day)),
        next_due_in_days: due.map(|due| (due.day - reader.today).whole_days()),
    }))
}
