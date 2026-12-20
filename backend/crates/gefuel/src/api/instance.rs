//! `/instance`: what the login page needs to know before anyone is signed in.

use axum::{Json, extract::State};
use serde::Serialize;
use utoipa::ToSchema;

use crate::{
    db,
    error::{ApiError, ProblemDoc},
    web::AppState,
};

/// Languages the app ships texts for.
pub const LANGUAGES: [&str; 2] = ["de", "en"];

/// Public, so only this: no version (it would help attackers pick exploits),
/// no user data.
#[derive(Debug, Serialize, ToSchema)]
pub struct InstanceInfo {
    pub instance_name: String,
    /// Languages the app is available in.
    pub languages: Vec<String>,
    /// The instance's default language (used before a user picks one).
    pub default_language: String,
    /// Whether single sign-on (OIDC) is configured.
    pub oidc_enabled: bool,
    /// The name shown on the single sign-on button.
    pub oidc_name: Option<String>,
    /// `all`, or `break_glass` (only admins may use the password form).
    pub password_login: String,
}

#[utoipa::path(
    get,
    path = "/instance",
    tag = "instance",
    responses(
        (status = 200, description = "Public facts about this instance", body = InstanceInfo),
        (status = 503, description = "`unavailable`: the database is not reachable", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn instance(State(state): State<AppState>) -> Result<Json<InstanceInfo>, ApiError> {
    let settings = db::instance::public_settings(&state.pool).await?;
    Ok(Json(InstanceInfo {
        instance_name: settings.instance_name,
        languages: LANGUAGES.iter().map(|l| (*l).to_owned()).collect(),
        default_language: settings.default_language,
        // Single sign-on arrives in a later step.
        oidc_enabled: false,
        oidc_name: None,
        password_login: settings.password_login,
    }))
}
