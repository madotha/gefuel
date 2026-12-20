//! `/admin`: instance administration. Only instance admins (checked by the
//! access layer for the whole prefix, and again by [`AdminUser`]).

use axum::{
    Json,
    extract::{Query, State},
};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    access::AdminUser,
    db,
    error::{ApiError, ProblemDoc},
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
