//! `/instance`: what the login page needs to know before anyone is signed in.

use axum::{Json, extract::State};
use serde::Serialize;
use utoipa::ToSchema;

use crate::{
    auth::PasswordLogin,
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
    /// `all`, or `break_glass` (only admins may use the password form). The
    /// mode in force: `all` while single sign-on is not configured.
    pub password_login: String,
    /// Where the source code of a modified version is (`SOURCE_URL`), so that
    /// everyone who uses it can find it, also before signing in (AGPL, section
    /// 13). `null`: Gefuel as published.
    pub source_url: Option<String>,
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
        oidc_enabled: state.oidc.is_some(),
        oidc_name: state
            .oidc
            .as_ref()
            .and_then(|oidc| oidc.name().map(str::to_owned)),
        password_login: PasswordLogin::effective(&settings.password_login, state.oidc.is_some())
            .as_str()
            .to_owned(),
        source_url: state.config.source_url.clone(),
    }))
}
