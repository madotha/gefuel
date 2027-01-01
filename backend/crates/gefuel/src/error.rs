//! API errors as `application/problem+json` (RFC 9457) with stable codes.
//!
//! Clients translate the `code`; the server never sends text meant for people.
//! Internal errors are logged with the request ID; the client only gets
//! `internal` and that ID.

use axum::{
    Json,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;

use crate::api::imports::ImportFindings;

tokio::task_local! {
    /// The ID of the request being handled, set by the web layer.
    pub static REQUEST_ID: String;
}

/// A rejected field in a validation error.
#[derive(Debug, Clone, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct FieldError {
    pub field: String,
    pub code: String,
}

/// A stop next to one whose odometer does not fit.
#[derive(Debug, Clone, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct OdometerNeighbour {
    pub id: uuid::Uuid,
    /// With the offset it was entered in.
    #[serde(with = "time::serde::rfc3339")]
    pub occurred_at: time::OffsetDateTime,
    /// Kilometres, decimal string.
    pub odometer_km: String,
}

/// The nearest earlier and later stops with a known odometer; `null` when
/// there is none on that side.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct OdometerNeighbours {
    pub previous: Option<OdometerNeighbour>,
    pub next: Option<OdometerNeighbour>,
}

/// The stop after one whose deletion would distort the consumption: it can be
/// marked as "a stop before this one is missing".
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq, utoipa::ToSchema)]
pub struct NextStop {
    pub id: uuid::Uuid,
    pub version: i32,
    /// `YYYY-MM-DD`, as entered.
    pub local_date: String,
}

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("validation failed")]
    Validation(Vec<FieldError>),
    /// The body is not valid JSON (syntax), so no field can be named.
    #[error("malformed body")]
    MalformedBody,
    #[error("authentication required")]
    Unauthorized,
    /// The login that was under way ended; start again with the password. The
    /// code says why (`totp_attempts_used_up`, `totp_reset`).
    #[error("sign in again: {0}")]
    SignInAgain(&'static str),
    /// Login failed. The same answer for an unknown user, a wrong password, a
    /// disabled account and an account without a password.
    #[error("invalid credentials")]
    InvalidCredentials,
    #[error("forbidden")]
    Forbidden,
    /// Password login is limited to instance admins (break-glass): sign in
    /// with single sign-on.
    #[error("password login disabled")]
    PasswordLoginDisabled,
    /// Step-up: the action needs the password typed within the last 10
    /// minutes (`POST /me/reauthenticate`).
    #[error("reauthentication required")]
    ReauthenticationRequired,
    /// The request conflicts with the current state; the code says how.
    #[error("conflict: {0}")]
    Conflict(&'static str),
    /// The row changed since the client read it (`version` differs). The
    /// answer carries the current row, so the client can show both.
    #[error("version conflict")]
    VersionConflict(Box<serde_json::Value>),
    /// A fuel stop's odometer does not lie between the nearest earlier and
    /// later stop of the vehicle. The answer names both, so the form can say what
    /// is wrong.
    #[error("odometer out of order")]
    OdometerOutOfOrder(Box<OdometerNeighbours>),
    /// Without this fuel stop the consumption would look too low. The answer names
    /// the stop to mark; nothing is deleted yet.
    #[error("the deletion leaves a gap")]
    ConsumptionGap(Box<NextStop>),
    /// The same for several stops deleted together: every stop to mark, oldest
    /// first.
    #[error("the deletions leave gaps")]
    ConsumptionGaps(Vec<NextStop>),
    /// Rows or vehicles of an import cannot be stored as they are, so nothing was. The
    /// answer says which and why, as the check does.
    #[error("import refused")]
    ImportRefused(Vec<ImportFindings>),
    /// Break-glass would leave this many users (enabled, no admin, no linked
    /// identity) without a way to sign in; the request must confirm it.
    #[error("users without single sign-on")]
    UsersWithoutSingleSignOn { count: i64 },
    /// The session may only change its password (or log out) until it has.
    #[error("password change required")]
    PasswordChangeRequired,
    /// A state-changing request that a browser sent from another site.
    #[error("cross-site request refused")]
    CrossSite,
    #[error("not found")]
    NotFound,
    /// The invitation token leads to no open invitation. The same answer for a
    /// wrong, used, revoked or expired one.
    #[error("invitation invalid")]
    InvitationInvalid,
    /// The instance does not allow this way of sharing a vehicle; the code says
    /// which (`sharing_from_list_off`, `sharing_by_link_off`).
    #[error("sharing is off: {0}")]
    SharingOff(&'static str),
    /// An admin has switched costs off: no new ones.
    #[error("costs are off")]
    CostsOff,
    /// An admin has switched the photos of vehicles off.
    #[error("photos are off")]
    PhotosOff,
    /// An admin has switched access for other programs off: no new keys, and none is renewed.
    #[error("access keys are off")]
    AccessKeysOff,
    /// An admin has switched push messages off.
    #[error("push messages are off")]
    PushOff,
    /// This kind of channel is switched off, or not configured.
    #[error("the channel is off")]
    ChannelOff,
    /// The mail server, Telegram or Discord cannot be reached.
    #[error("the channel cannot be reached")]
    ChannelUnreachable,
    #[error("method not allowed")]
    MethodNotAllowed,
    #[error("payload too large")]
    PayloadTooLarge,
    /// Bodies must be `application/json`.
    #[error("unsupported media type")]
    UnsupportedMediaType,
    /// Rate limit or login pause; the client may retry after this many seconds.
    #[error("too many requests")]
    TooManyRequests { retry_after_secs: u64 },
    #[error("service unavailable")]
    Unavailable,
    /// The identity provider cannot be reached (or answers nonsense).
    #[error("identity provider unavailable")]
    OidcUnavailable,
    /// Too many password checks are waiting; the client may retry after this
    /// many seconds.
    #[error("busy")]
    Busy { retry_after_secs: u64 },
    #[error("internal error: {0}")]
    Internal(#[source] Box<dyn std::error::Error + Send + Sync>),
}

impl FieldError {
    #[must_use]
    pub fn new(field: &str, code: &str) -> Self {
        Self {
            field: field.to_owned(),
            code: code.to_owned(),
        }
    }
}

impl ApiError {
    pub fn internal(error: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Internal(Box::new(error))
    }

    /// A validation error for one field.
    #[must_use]
    pub fn field(field: &str, code: &str) -> Self {
        Self::Validation(vec![FieldError {
            field: field.to_owned(),
            code: code.to_owned(),
        }])
    }

    #[must_use]
    pub fn status(&self) -> StatusCode {
        match self {
            Self::Validation(_) | Self::ImportRefused(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::MalformedBody => StatusCode::BAD_REQUEST,
            Self::Unauthorized | Self::InvalidCredentials | Self::SignInAgain(_) => {
                StatusCode::UNAUTHORIZED
            }
            Self::Forbidden
            | Self::PasswordLoginDisabled
            | Self::SharingOff(_)
            | Self::CostsOff
            | Self::PhotosOff
            | Self::AccessKeysOff
            | Self::PushOff
            | Self::ChannelOff
            | Self::CrossSite
            | Self::PasswordChangeRequired
            | Self::ReauthenticationRequired => StatusCode::FORBIDDEN,
            Self::Conflict(_)
            | Self::VersionConflict(_)
            | Self::OdometerOutOfOrder(_)
            | Self::ConsumptionGap(_)
            | Self::ConsumptionGaps(_)
            | Self::UsersWithoutSingleSignOn { .. } => StatusCode::CONFLICT,
            Self::NotFound | Self::InvitationInvalid => StatusCode::NOT_FOUND,
            Self::MethodNotAllowed => StatusCode::METHOD_NOT_ALLOWED,
            Self::PayloadTooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::UnsupportedMediaType => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Self::TooManyRequests { .. } => StatusCode::TOO_MANY_REQUESTS,
            Self::Unavailable
            | Self::OidcUnavailable
            | Self::ChannelUnreachable
            | Self::Busy { .. } => StatusCode::SERVICE_UNAVAILABLE,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    /// Stable, `snake_case`, part of the API contract.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Validation(_) => "validation",
            Self::MalformedBody => "malformed_body",
            Self::Unauthorized => "unauthorized",
            Self::InvalidCredentials => "invalid_credentials",
            Self::Forbidden => "forbidden",
            Self::PasswordLoginDisabled => "password_login_disabled",
            Self::ReauthenticationRequired => "reauthentication_required",
            Self::Conflict(code) | Self::SignInAgain(code) | Self::SharingOff(code) => code,
            Self::CostsOff => "costs_off",
            Self::PhotosOff => "photos_off",
            Self::AccessKeysOff => "access_keys_off",
            Self::PushOff => "push_off",
            Self::ChannelOff => "channel_off",
            Self::ChannelUnreachable => "channel_unreachable",
            Self::VersionConflict(_) => "version_conflict",
            Self::OdometerOutOfOrder(_) => "odometer_out_of_order",
            Self::ConsumptionGap(_) | Self::ConsumptionGaps(_) => "consumption_gap",
            Self::ImportRefused(_) => "import_refused",
            Self::UsersWithoutSingleSignOn { .. } => "users_without_single_sign_on",
            Self::PasswordChangeRequired => "password_change_required",
            Self::CrossSite => "cross_site",
            Self::NotFound => "not_found",
            Self::InvitationInvalid => "invitation_invalid",
            Self::MethodNotAllowed => "method_not_allowed",
            Self::PayloadTooLarge => "payload_too_large",
            Self::UnsupportedMediaType => "unsupported_media_type",
            Self::TooManyRequests { .. } => "too_many_requests",
            Self::Unavailable => "unavailable",
            Self::OidcUnavailable => "oidc_unavailable",
            Self::Busy { .. } => "busy",
            Self::Internal(_) => "internal",
        }
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        Self::internal(error)
    }
}

/// The error body as documented in the `OpenAPI` document
/// (`application/problem+json`, RFC 9457). Only for the documentation; the
/// response itself is built from [`Problem`].
#[derive(Serialize, utoipa::ToSchema)]
#[schema(as = Problem)]
#[allow(dead_code)] // never built: describes `Problem` for the API document
pub struct ProblemDoc {
    /// Always `about:blank`.
    #[serde(rename = "type")]
    kind: String,
    title: String,
    status: u16,
    /// Stable, `snake_case`; clients translate it.
    code: String,
    /// Only for `validation`.
    errors: Option<Vec<FieldError>>,
    /// Only for `users_without_single_sign_on`: how many users it concerns.
    affected_users: Option<i64>,
    /// Only for `version_conflict`: the row as it is now (the same shape as
    /// the resource's normal answer).
    #[schema(value_type = Option<Object>)]
    current: Option<serde_json::Value>,
    /// Only for `odometer_out_of_order`: the stops it does not fit between.
    neighbours: Option<OdometerNeighbours>,
    /// Only for `consumption_gap` when one stop is deleted: the stop that can be
    /// marked.
    next_stop: Option<NextStop>,
    /// Only for `consumption_gap` when several stops are deleted: the stops that
    /// can be marked, oldest first.
    next_stops: Option<Vec<NextStop>>,
    /// Only for `import_refused`: what is wrong, as in the answer to `check`.
    vehicles: Option<Vec<ImportFindings>>,
    /// Only for `internal`: quote it when reporting the problem.
    request_id: Option<String>,
}

#[derive(Serialize)]
struct Problem<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    title: &'static str,
    status: u16,
    code: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    errors: Option<&'a [FieldError]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    affected_users: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    current: Option<&'a serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    neighbours: Option<&'a OdometerNeighbours>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next_stop: Option<&'a NextStop>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next_stops: Option<&'a [NextStop]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    vehicles: Option<&'a [ImportFindings]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    request_id: Option<String>,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = self.status();
        let request_id = REQUEST_ID.try_with(Clone::clone).ok();
        if let Self::Internal(source) = &self {
            tracing::error!(error = %source, request_id = request_id.as_deref(), "internal error");
        }
        let problem = Problem {
            kind: "about:blank",
            title: status.canonical_reason().unwrap_or("Error"),
            status: status.as_u16(),
            code: self.code(),
            errors: match &self {
                Self::Validation(errors) => Some(errors),
                _ => None,
            },
            affected_users: match &self {
                Self::UsersWithoutSingleSignOn { count } => Some(*count),
                _ => None,
            },
            current: match &self {
                Self::VersionConflict(current) => Some(current.as_ref()),
                _ => None,
            },
            neighbours: match &self {
                Self::OdometerOutOfOrder(neighbours) => Some(neighbours.as_ref()),
                _ => None,
            },
            next_stop: match &self {
                Self::ConsumptionGap(next) => Some(next.as_ref()),
                _ => None,
            },
            next_stops: match &self {
                Self::ConsumptionGaps(next) => Some(next),
                _ => None,
            },
            vehicles: match &self {
                Self::ImportRefused(vehicles) => Some(vehicles),
                _ => None,
            },
            request_id: matches!(self, Self::Internal(_))
                .then_some(request_id)
                .flatten(),
        };
        let mut response = (status, Json(problem)).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/problem+json"),
        );
        if let Self::TooManyRequests { retry_after_secs } | Self::Busy { retry_after_secs } = self {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(retry_after_secs));
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_stable_snake_case() {
        let errors = [
            ApiError::Validation(vec![]),
            ApiError::MalformedBody,
            ApiError::Unauthorized,
            ApiError::SignInAgain("totp_reset"),
            ApiError::InvalidCredentials,
            ApiError::Forbidden,
            ApiError::PasswordLoginDisabled,
            ApiError::ReauthenticationRequired,
            ApiError::Conflict("totp_already_enabled"),
            ApiError::VersionConflict(Box::default()),
            ApiError::OdometerOutOfOrder(Box::default()),
            ApiError::ConsumptionGap(Box::default()),
            ApiError::ConsumptionGaps(Vec::new()),
            ApiError::ImportRefused(Vec::new()),
            ApiError::UsersWithoutSingleSignOn { count: 1 },
            ApiError::PasswordChangeRequired,
            ApiError::CrossSite,
            ApiError::NotFound,
            ApiError::InvitationInvalid,
            ApiError::SharingOff("sharing_by_link_off"),
            ApiError::CostsOff,
            ApiError::PhotosOff,
            ApiError::AccessKeysOff,
            ApiError::PushOff,
            ApiError::ChannelOff,
            ApiError::ChannelUnreachable,
            ApiError::MethodNotAllowed,
            ApiError::PayloadTooLarge,
            ApiError::UnsupportedMediaType,
            ApiError::TooManyRequests {
                retry_after_secs: 1,
            },
            ApiError::Unavailable,
            ApiError::OidcUnavailable,
            ApiError::Busy {
                retry_after_secs: 1,
            },
            ApiError::internal(std::fmt::Error),
        ];
        let codes: Vec<_> = errors.iter().map(ApiError::code).collect();
        assert_eq!(
            codes,
            [
                "validation",
                "malformed_body",
                "unauthorized",
                "totp_reset",
                "invalid_credentials",
                "forbidden",
                "password_login_disabled",
                "reauthentication_required",
                "totp_already_enabled",
                "version_conflict",
                "odometer_out_of_order",
                "consumption_gap",
                "consumption_gap",
                "import_refused",
                "users_without_single_sign_on",
                "password_change_required",
                "cross_site",
                "not_found",
                "invitation_invalid",
                "sharing_by_link_off",
                "costs_off",
                "photos_off",
                "access_keys_off",
                "push_off",
                "channel_off",
                "channel_unreachable",
                "method_not_allowed",
                "payload_too_large",
                "unsupported_media_type",
                "too_many_requests",
                "unavailable",
                "oidc_unavailable",
                "busy",
                "internal"
            ]
        );
    }
}
