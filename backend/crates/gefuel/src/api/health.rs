use axum::{Json, Router, extract::State, routing::get};
use serde::Serialize;

use crate::{db, error::ApiError, web::AppState};

pub fn router() -> Router<AppState> {
    Router::new().route("/health", get(health))
}

#[derive(Serialize)]
struct Health {
    status: &'static str,
}

/// Public and cheap: says only that the app and its database answer. No
/// version, no details; the reason for a failure goes to the log.
async fn health(State(state): State<AppState>) -> Result<Json<Health>, ApiError> {
    db::ping(&state.pool).await.map_err(|error| {
        tracing::warn!(%error, "health check: database not reachable");
        ApiError::Unavailable
    })?;
    Ok(Json(Health { status: "ok" }))
}
