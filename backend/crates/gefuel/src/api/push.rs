//! `/me/push`: the devices of the signed-in user that get push messages.
//!
//! - Only the user's own, by their user ID. The address of a subscription is taken in and never given out.
//! - A device belongs to the session that switched it on: signing out there, or ending that session, ends
//!   the messages.

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use base64::{
    Engine,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    access::CurrentUser,
    api::{
        extract::{ApiJson, ApiPath},
        instance::LANGUAGES,
    },
    auth::session::short_user_agent,
    db::{
        self,
        audit::Action,
        push::{Device, NewDevice},
    },
    error::{ApiError, FieldError, ProblemDoc},
    push::{
        Subscription,
        service::{Endpoint, Outcome},
    },
    web::AppState,
};

/// Browsers write the keys with or without padding.
const KEYS: GeneralPurpose = GeneralPurpose::new(
    &base64::alphabet::URL_SAFE,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

#[derive(Debug, Serialize, ToSchema)]
pub struct PushDevice {
    pub id: Uuid,
    /// The browser, shortened, as in the list of sessions.
    pub user_agent: Option<String>,
    /// It was switched on or confirmed with this session.
    pub current: bool,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// The last reminder its push service took.
    #[serde(with = "time::serde::rfc3339::option")]
    pub last_sent_at: Option<OffsetDateTime>,
    /// Its push service refused several messages in a row: nothing is sent until it is switched on again.
    pub paused: bool,
}

impl From<Device> for PushDevice {
    fn from(device: Device) -> Self {
        Self {
            id: device.id,
            user_agent: device.user_agent,
            current: device.current,
            created_at: device.created_at,
            last_sent_at: device.last_sent_at,
            paused: device.paused_at.is_some(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PushSettings {
    /// An admin's setting. Off: nothing is sent and no device can be added.
    pub enabled: bool,
    /// `applicationServerKey` for `PushManager.subscribe` (base64url). A subscription with another key gets
    /// nothing.
    pub public_key: String,
    /// The newest first; at most 20.
    pub devices: Vec<PushDevice>,
}

async fn settings(state: &AppState, user: &CurrentUser) -> Result<PushSettings, ApiError> {
    let devices = db::push::list(&state.pool, user.id(), user.0.session_id()).await?;
    Ok(PushSettings {
        enabled: db::instance::push_enabled(&state.pool).await?,
        public_key: state.push.public_key(),
        devices: devices.into_iter().map(PushDevice::from).collect(),
    })
}

/// The user's devices with push messages, and what a browser needs to subscribe.
#[utoipa::path(
    get,
    path = "/me/push",
    operation_id = "show_push",
    tag = "me",
    responses(
        (status = 200, description = "The devices", body = PushSettings),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn show(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<PushSettings>, ApiError> {
    Ok(Json(settings(&state, &user).await?))
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PushKeys {
    /// base64url, 65 bytes.
    pub p256dh: String,
    /// base64url, 16 bytes.
    pub auth: String,
}

/// The browser's subscription (`PushSubscription.toJSON()`), and the language of the app there.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewPushDevice {
    /// `https`, at one of the push services of Apple, Google, Mozilla and Microsoft.
    #[schema(max_length = 1024)]
    pub endpoint: String,
    pub keys: PushKeys,
    /// `de` or `en`: the language of the messages.
    pub language: String,
}

impl NewPushDevice {
    fn check(&self) -> Result<Subscription, ApiError> {
        let mut errors = Vec::new();
        if !LANGUAGES.contains(&self.language.as_str()) {
            errors.push(FieldError::new("language", "unsupported"));
        }
        let endpoint = Endpoint::parse(&self.endpoint)
            .map_err(|code| errors.push(FieldError::new("endpoint", code)))
            .ok();
        let decode = |text: &str| KEYS.decode(text).unwrap_or_default();
        let (public, auth) = (decode(&self.keys.p256dh), decode(&self.keys.auth));
        if crate::push::crypto::BrowserKeys::new(&public, &auth).is_none() {
            errors.push(FieldError::new("keys", "invalid"));
        }
        endpoint
            .filter(|_| errors.is_empty())
            .and_then(|endpoint| Subscription::new(endpoint, &public, &auth))
            .ok_or(ApiError::Validation(errors))
    }
}

/// Switches push messages on for this browser, or confirms them: the same subscription again changes its
/// session and language and ends a pause. One that belonged to another account changes hands.
#[utoipa::path(
    post,
    path = "/me/push/devices",
    operation_id = "add_push_device",
    tag = "me",
    request_body = NewPushDevice,
    responses(
        (status = 200, description = "It was there; confirmed", body = PushDevice),
        (status = 201, description = "Added", body = PushDevice),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`push_off`: switched off by an admin", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`too_many_devices`: the user has 20", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`endpoint`: `invalid`, `unsupported` (no known push service); `keys`: `invalid`; `language`: `unsupported`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn add(
    State(state): State<AppState>,
    user: CurrentUser,
    headers: HeaderMap,
    ApiJson(body): ApiJson<NewPushDevice>,
) -> Result<(StatusCode, Json<PushDevice>), ApiError> {
    let subscription = body.check()?;
    if !db::instance::push_enabled(&state.pool).await? {
        return Err(ApiError::PushOff);
    }
    let mut tx = state.pool.begin().await?;
    let user_agent = short_user_agent(&headers);
    let device = NewDevice {
        user_id: user.id(),
        session_id: user.0.session_id(),
        endpoint_hash: &subscription.hash(),
        sealed: &state.push.seal(user.id(), &subscription),
        user_agent: user_agent.as_deref(),
        language: &body.language,
    };
    let Some((id, new)) = db::push::store(&mut tx, &device).await? else {
        return Err(ApiError::Conflict("too_many_devices"));
    };
    if new {
        let target = Some(("push_device", id));
        let action = Action::PushDeviceAdded;
        db::audit::record(&mut *tx, Some(user.id()), action, target, json!({})).await?;
    }
    let devices = db::push::list(&mut *tx, user.id(), user.0.session_id()).await?;
    tx.commit().await?;
    let device = devices.into_iter().find(|device| device.id == id);
    let status = if new {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(device.ok_or(ApiError::NotFound)?.into())))
}

/// Ends the push messages to one of the user's devices.
#[utoipa::path(
    delete,
    path = "/me/push/devices/{device_id}",
    operation_id = "remove_push_device",
    tag = "me",
    params(("device_id" = Uuid, Path, description = "ID from the list")),
    responses(
        (status = 204, description = "Removed"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn remove(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.pool.begin().await?;
    if !db::push::remove(&mut *tx, id, user.id()).await? {
        return Err(ApiError::NotFound);
    }
    let target = Some(("push_device", id));
    let action = Action::PushDeviceRemoved;
    db::audit::record(&mut *tx, Some(user.id()), action, target, json!({})).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PushTestResult {
    /// The push service took it; the device shows it within moments when it is online.
    Sent,
    /// The subscription does not exist any more; the device was removed.
    Gone,
    /// The push service did not accept it.
    Refused,
    /// The server did not reach the push service.
    Unreachable,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PushTest {
    pub result: PushTestResult,
}

/// Sends a test message to one of the user's devices, at any hour.
#[utoipa::path(
    post,
    path = "/me/push/devices/{device_id}/test",
    operation_id = "test_push_device",
    tag = "me",
    params(("device_id" = Uuid, Path, description = "ID from the list")),
    responses(
        (status = 200, description = "What the push service said", body = PushTest),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`push_off`: switched off by an admin", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "`too_many_requests`: 5 an hour", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn test(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<PushTest>, ApiError> {
    if !db::instance::push_enabled(&state.pool).await? {
        return Err(ApiError::PushOff);
    }
    let target = db::push::target(&state.pool, id, user.id()).await?;
    let target = target.ok_or(ApiError::NotFound)?;
    state.auth.limiters.check_push_test(user.id())?;
    let result = match state.push.test(&state.pool, &target).await? {
        Outcome::Sent => PushTestResult::Sent,
        Outcome::Gone => PushTestResult::Gone,
        Outcome::Refused(_) => PushTestResult::Refused,
        Outcome::Unreachable => PushTestResult::Unreachable,
    };
    Ok(Json(PushTest { result }))
}
