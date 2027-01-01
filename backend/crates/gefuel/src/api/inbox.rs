//! `/inbox`: what the app said to the signed-in user.
//!
//! - Only the user's own entries, by their user ID; nobody else reads them, no admin either.
//! - An entry is told with the rights of the moment it is read (the view `inbox_shown`): what the user may
//!   not see any more is neither listed nor counted.
//! - Entries hold no texts: the app makes them from `kind` and the fields. A contract number and a provider
//!   are never in one.
//! - Nothing is done here. An entry is read by being seen.

use axum::{Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    access::{CurrentUser, vehicle::MemberRole},
    api::{
        costs::CostCategory,
        extract::ApiJson,
        fuel_stops::{StopVersion, money, wrong_count},
        plans::PlanKind,
        vehicles::{date_text, decimal_text},
    },
    channels::ChannelKind,
    db::{self, inbox::Entry},
    error::{ApiError, ProblemDoc},
    web::AppState,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum InboxKind {
    /// A plan has reached `stage`; one entry per plan and occurrence.
    PlanDue,
    /// The app entered a repeating payment.
    CostLogged,
    /// `person` shared the vehicle with the user, as `role`.
    AccessGranted,
    /// `person` changed the user's role to `role`.
    AccessChanged,
    /// The user does not see the vehicle any more; only `vehicle.name` is left.
    AccessRemoved,
    /// `person` handed the vehicle to the user.
    OwnershipReceived,
    /// `person` joined through a link, as `role`.
    MemberJoined,
    /// `person` left the vehicle.
    MemberLeft,
    /// Push messages to `device` ended: it is not subscribed any more, or its push service refused them. Or,
    /// with `channel`, the reminders there: refused too often, gone, or ended by the link in a mail.
    ChannelStopped,
    /// Reminders go to a new `channel` of the user from now on. If that was not them, someone else uses their
    /// account.
    ChannelAdded,
    /// `person`, the owner, archived the vehicle: it can only be read now.
    VehicleArchived,
    /// `person`, the owner, took the vehicle back into use.
    VehicleReactivated,
    /// The `key` of another program is over in less than 14 days.
    KeyExpiring,
    /// The `key` of another program is over.
    KeyExpired,
}

impl InboxKind {
    fn stored(value: &str) -> Option<Self> {
        Some(match value {
            "plan_due" => Self::PlanDue,
            "cost_logged" => Self::CostLogged,
            "access_granted" => Self::AccessGranted,
            "access_changed" => Self::AccessChanged,
            "access_removed" => Self::AccessRemoved,
            "ownership_received" => Self::OwnershipReceived,
            "member_joined" => Self::MemberJoined,
            "member_left" => Self::MemberLeft,
            "channel_stopped" => Self::ChannelStopped,
            "channel_added" => Self::ChannelAdded,
            "vehicle_archived" => Self::VehicleArchived,
            "vehicle_reactivated" => Self::VehicleReactivated,
            "key_expiring" => Self::KeyExpiring,
            "key_expired" => Self::KeyExpired,
            _ => return None,
        })
    }
}

/// What an entry about a plan is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum InboxSubject {
    /// `due_date` or `due_km` of the plan at that time.
    Due,
    /// The notice deadline of a contract: `due_date`.
    Notice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum InboxStage {
    /// Inside the lead.
    Early,
    Due,
    /// A week late.
    Overdue,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InboxVehicle {
    /// `null` for `access_removed`.
    pub id: Option<Uuid>,
    pub name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InboxPlan {
    /// `null` when it is deleted (only with `cost_logged`).
    pub id: Option<Uuid>,
    pub kind: PlanKind,
    pub category: CostCategory,
    pub title: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InboxCost {
    pub id: Uuid,
    pub amount: Option<String>,
    pub currency: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InboxKey {
    pub name: String,
    #[serde(with = "time::serde::rfc3339")]
    pub expires_at: OffsetDateTime,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InboxEntry {
    pub id: Uuid,
    pub kind: InboxKind,
    /// One more whenever the entry says something new. Send it back with "seen".
    pub version: i32,
    pub unread: bool,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// When it last said something new; the list is sorted by it.
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
    /// `plan_due`: the plan was done meanwhile.
    #[serde(with = "time::serde::rfc3339::option")]
    pub resolved_at: Option<OffsetDateTime>,
    pub vehicle: Option<InboxVehicle>,
    /// `plan_due`, `cost_logged`.
    pub plan: Option<InboxPlan>,
    /// `plan_due`.
    pub subject: Option<InboxSubject>,
    /// `plan_due`.
    pub stage: Option<InboxStage>,
    /// `plan_due`: what was or is due; `cost_logged`: the day of the payment.
    #[schema(format = Date)]
    pub due_date: Option<String>,
    pub due_km: Option<String>,
    /// `cost_logged`.
    pub cost: Option<InboxCost>,
    /// The display name of who did it; `null` when the account is gone.
    pub person: Option<String>,
    pub role: Option<MemberRole>,
    /// `channel_stopped`: the user agent of that browser, as in the list of sessions.
    pub device: Option<String>,
    /// `channel_added`; `channel_stopped`: which of the other channels, `null` for push messages.
    pub channel: Option<ChannelKind>,
    /// `key_expiring`, `key_expired`.
    pub key: Option<InboxKey>,
}

impl InboxEntry {
    /// `None`: a kind this release does not know (written by a later one).
    fn new(entry: Entry) -> Option<Self> {
        let kind = InboxKind::stored(&entry.kind)?;
        let plan = entry.plan_category.as_deref().map(|category| InboxPlan {
            id: entry.plan_id,
            kind: if entry.plan_kind.as_deref() == Some("contract") {
                PlanKind::Contract
            } else {
                PlanKind::Task
            },
            category: CostCategory::stored(category),
            title: entry.plan_title.clone(),
        });
        let cost_money = || Some(money(entry.cost_amount?, entry.cost_currency.as_deref()?));
        Some(Self {
            id: entry.id,
            kind,
            version: entry.version,
            unread: entry.read_at.is_none(),
            created_at: entry.created_at,
            updated_at: entry.updated_at,
            resolved_at: entry.resolved_at,
            plan,
            subject: match entry.subject.as_deref() {
                Some("due") => Some(InboxSubject::Due),
                Some("notice") => Some(InboxSubject::Notice),
                _ => None,
            },
            stage: entry.stage.map(|stage| match stage {
                1 => InboxStage::Early,
                2 => InboxStage::Due,
                _ => InboxStage::Overdue,
            }),
            due_date: entry.due_date.map(date_text),
            due_km: entry.due_km.map(decimal_text),
            cost: entry.cost_id.map(|id| InboxCost {
                id,
                amount: cost_money(),
                currency: entry.cost_currency.clone(),
            }),
            vehicle: entry.vehicle_name.map(|name| InboxVehicle {
                id: entry.vehicle_id,
                name,
            }),
            person: entry.actor_name,
            role: entry.role.as_deref().and_then(MemberRole::parse),
            device: entry.device_name,
            channel: entry.channel.as_deref().and_then(ChannelKind::stored),
            key: entry
                .key_name
                .zip(entry.key_expires_at)
                .map(|(name, expires_at)| InboxKey { name, expires_at }),
        })
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InboxResponse {
    /// The newest first; at most 200, none older than 90 days.
    pub entries: Vec<InboxEntry>,
    /// The number on the bell.
    pub unread: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InboxCount {
    pub unread: i64,
}

/// The user's inbox. Reading it marks nothing: see `POST /inbox/seen`.
#[utoipa::path(
    get,
    path = "/inbox",
    operation_id = "show_inbox",
    tag = "inbox",
    responses(
        (status = 200, description = "The entries", body = InboxResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<InboxResponse>, ApiError> {
    let mut tx = state
        .pool
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await?;
    let entries = db::inbox::list(&mut *tx, user.id()).await?;
    let unread = db::inbox::unread(&mut *tx, user.id()).await?;
    tx.commit().await?;
    Ok(Json(InboxResponse {
        entries: entries.into_iter().filter_map(InboxEntry::new).collect(),
        unread,
    }))
}

/// The number on the bell: the unread entries that the user may read now.
#[utoipa::path(
    get,
    path = "/inbox/count",
    operation_id = "count_inbox",
    tag = "inbox",
    responses(
        (status = 200, description = "The number", body = InboxCount),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn count(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<InboxCount>, ApiError> {
    let unread = db::inbox::unread(&state.pool, user.id()).await?;
    Ok(Json(InboxCount { unread }))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SeenEntries {
    /// 1 to 200 entries that were shown, each once, with their `version`.
    #[schema(min_items = 1, max_items = 200)]
    pub entries: Vec<StopVersion>,
}

/// Marks entries as read, for all devices of the user. One that says something new since (another
/// `version`) stays unread; IDs that are not there are ignored, so a repeat is harmless.
#[utoipa::path(
    post,
    path = "/inbox/seen",
    operation_id = "see_inbox",
    tag = "inbox",
    request_body = SeenEntries,
    responses(
        (status = 200, description = "What is still unread", body = InboxCount),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`entries`: `required`, `too_many`, `duplicate`; `body`: `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn seen(
    State(state): State<AppState>,
    user: CurrentUser,
    ApiJson(body): ApiJson<SeenEntries>,
) -> Result<(StatusCode, Json<InboxCount>), ApiError> {
    let most = usize::try_from(db::inbox::ENTRIES_MAX).unwrap_or(usize::MAX);
    if let Some(code) = wrong_count(&body.entries, most) {
        return Err(ApiError::field("entries", code));
    }
    let (ids, versions): (Vec<Uuid>, Vec<i32>) = body
        .entries
        .iter()
        .map(|entry| (entry.id, entry.version))
        .unzip();
    db::inbox::seen(&state.pool, user.id(), &ids, &versions).await?;
    let unread = db::inbox::unread(&state.pool, user.id()).await?;
    Ok((StatusCode::OK, Json(InboxCount { unread })))
}
