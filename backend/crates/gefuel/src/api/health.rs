//! `/health`: is the app up and can it reach its database?

use axum::{Json, extract::State};
use serde::Serialize;
use utoipa::ToSchema;

use crate::{
    db,
    error::{ApiError, ProblemDoc},
    web::AppState,
};

#[derive(Serialize, ToSchema)]
pub struct Health {
    /// Always `ok`.
    status: &'static str,
}

/// Public and cheap: says only that the app and its database answer. No
/// version, no details; the reason for a failure goes to the log.
#[utoipa::path(
    get,
    path = "/health",
    tag = "instance",
    responses(
        (status = 200, description = "The app and its database answer", body = Health),
        (status = 503, description = "The database is not reachable", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn health(State(state): State<AppState>) -> Result<Json<Health>, ApiError> {
    db::ping(&state.pool).await.map_err(|error| {
        tracing::warn!(%error, "health check: database not reachable");
        ApiError::Unavailable
    })?;
    Ok(Json(Health { status: "ok" }))
}
