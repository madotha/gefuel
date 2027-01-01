//! The JSON API under `/api/v1`, one file per resource.
//!
//! Routes are registered with `utoipa`, so the router and the `OpenAPI` document
//! (`backend/openapi.json`, served at `/api/v1/openapi.json`) come from the same
//! code. Every route is in exactly one of three routers, see [`crate::access`].

use std::sync::{Arc, OnceLock};

use axum::{
    Router,
    http::{HeaderValue, header},
    middleware,
    response::IntoResponse,
};
use utoipa::{OpenApi, openapi};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    access::{self, API_PREFIX, GuardState, Policy},
    csrf,
    error::ApiError,
    web::AppState,
};

mod access_keys;
mod admin;
mod archive;
pub mod arriving;
mod auth_routes;
mod channels;
mod costs;
mod exchange_rates;
mod export;
pub mod extract;
mod fuel_stops;
mod health;
mod history;
pub mod imports;
mod inbox;
mod instance;
mod invitations;
mod map;
mod map_stations;
pub mod me;
mod oidc;
mod photos;
mod plans;
mod push;
mod sharing;
mod stations;
mod stats;
mod stats_distance;
mod stats_savings;
mod stats_stations;
mod summary;
mod tiles;
pub mod totp;
mod users;
mod vehicles;

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Gefuel API",
        // The API version, not the app's: a public document must not tell
        // attackers which release runs.
        version = "1",
        description = "JSON API of Gefuel. Errors are `application/problem+json` with a stable `code`. \
            Browsers authenticate with the session cookie; state-changing requests must be same-origin \
            and `application/json`. Other programs read with a key of a user (`POST /me/access-keys`), sent as \
            `Authorization: Bearer <key>`: only with `GET`, and only what belongs to vehicles or the widget; all else \
            answers `403 forbidden`. An archived vehicle can only be read: a request that would change something of it \
            answers `409 vehicle_archived`, unless its description says otherwise.",
        license(name = "AGPL-3.0-or-later", identifier = "AGPL-3.0-or-later"),
    ),
    tags(
        (name = "instance", description = "Public information about this instance"),
        (name = "auth", description = "Login (password, then TOTP if it is on; or single sign-on) and logout"),
        (name = "me", description = "The signed-in user's account, sessions, second factor and single sign-on links"),
        (name = "invitations", description = "Invitation links: to the instance (a new person creates an account) or to a vehicle"),
        (name = "vehicles", description = "The user's vehicles (owned or shared) and their plates; access per vehicle role"),
        (name = "fuel-stops", description = "The fuel stops of a vehicle, with the consumption each full stop closes"),
        (name = "costs", description = "What a vehicle cost besides fuel, the history of fuel stops and costs together, and all costs per year"),
        (name = "stats", description = "The history behind each number of the summary, over a period: consumption, fuel costs, price per litre, fuel stops"),
        (name = "plans", description = "What comes due on a vehicle: services, inspections, repeating payments, contracts; completed by a cost"),
        (name = "inbox", description = "What the app said to the signed-in user: plans that come due, payments it entered, changes of sharing"),
        (name = "imports", description = "Many fuel stops at once from a spreadsheet the browser has read: check, store all or nothing, undo"),
        (name = "map", description = "The map's picture, and the fuel stations and places of OpenStreetMap ((c) OpenStreetMap contributors, ODbL)"),
        (name = "export", description = "Downloads: the CSV files of one vehicle and the JSON backup of the signed-in user (no-store, as attachments)"),
        (name = "admin", description = "Instance administration (instance admins only)"),
    )
)]
struct ApiDoc;

/// Routes anyone may call. Keep this list short; `tests/server/access.rs` compares it
/// with a fixed list.
fn public() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(health::health))
        .routes(routes!(instance::instance))
        .routes(routes!(openapi_json))
        .routes(routes!(auth_routes::login))
        // The TOTP step of a login: no principal yet, only a password step
        // waiting for its code (checked by the handler).
        .routes(routes!(auth_routes::login_totp))
        // Single sign-on: starting a sign-in, and the provider's redirect back
        // (protected by the state and the flow cookie, see `oidc`).
        .routes(routes!(oidc::start))
        .routes(routes!(oidc::callback))
        // The invitation page: the token in the body is the credential. Strictly
        // rate limited; every token without an open invitation gets one answer.
        .routes(routes!(invitations::check))
        .routes(routes!(invitations::accept))
        .routes(routes!(invitations::accept_with_provider))
        // One click in a mail program: the token in the path is the credential. The
        // same answer for every token.
        .routes(routes!(channels::unsubscribe))
}

/// Routes for any signed-in user.
fn authenticated() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(auth_routes::logout))
        .routes(routes!(me::me, me::update))
        .routes(routes!(me::update_board))
        .routes(routes!(me::change_password))
        .routes(routes!(me::sessions, me::revoke_other_sessions))
        .routes(routes!(me::revoke_session))
        .routes(routes!(me::reauthenticate))
        .routes(routes!(access_keys::list, access_keys::create))
        .routes(routes!(access_keys::renew))
        .routes(routes!(access_keys::revoke))
        // Only with a key of its own kind (`auth::access_key`).
        .routes(routes!(access_keys::widget))
        .routes(routes!(push::show))
        .routes(routes!(push::add))
        .routes(routes!(push::remove))
        .routes(routes!(push::test))
        .routes(routes!(channels::list))
        .routes(routes!(channels::add, channels::remove))
        .routes(routes!(channels::confirm))
        .routes(routes!(channels::test))
        .routes(routes!(totp::status))
        .routes(routes!(totp::setup))
        .routes(routes!(totp::confirm))
        .routes(routes!(totp::disable))
        .routes(routes!(totp::renew_recovery_codes))
        .routes(routes!(oidc::status))
        .routes(routes!(oidc::start_link))
        .routes(routes!(oidc::start_reauthenticate))
        .routes(routes!(oidc::unlink))
        .routes(routes!(invitations::create, invitations::list))
        .routes(routes!(invitations::revoke))
        .routes(routes!(invitations::join))
        // Vehicle routes: `VehicleAccess` decides per vehicle (no role 404, too low 403).
        .routes(routes!(vehicles::list, vehicles::create))
        .routes(routes!(vehicles::show, vehicles::update, vehicles::remove))
        .routes(routes!(vehicles::update_board))
        .routes(routes!(photos::show, photos::set, photos::remove))
        .routes(routes!(archive::archive))
        .routes(routes!(archive::reactivate))
        .routes(routes!(vehicles::plates, vehicles::add_plate))
        .routes(routes!(vehicles::update_plate, vehicles::delete_plate))
        .routes(routes!(
            sharing::invite_to_vehicle,
            sharing::vehicle_invitations
        ))
        .routes(routes!(sharing::revoke_vehicle_invitation))
        .routes(routes!(sharing::member_candidates))
        .routes(routes!(sharing::members, sharing::add_member))
        .routes(routes!(sharing::set_member_role, sharing::remove_member))
        .routes(routes!(sharing::leave))
        .routes(routes!(sharing::transfer))
        .routes(routes!(fuel_stops::list, fuel_stops::create))
        .routes(routes!(
            fuel_stops::show,
            fuel_stops::update,
            fuel_stops::remove
        ))
        .routes(routes!(fuel_stops::restore))
        .routes(routes!(fuel_stops::batch))
        .routes(routes!(fuel_stops::gaps))
        .routes(routes!(costs::create))
        .routes(routes!(costs::show, costs::update, costs::remove))
        .routes(routes!(costs::restore))
        .routes(routes!(costs::batch))
        .routes(routes!(costs::years))
        .routes(routes!(plans::list, plans::create))
        .routes(routes!(plans::show, plans::update, plans::remove))
        .routes(routes!(plans::restore))
        .routes(routes!(plans::snooze, plans::unsnooze))
        .routes(routes!(plans::set_reminders))
        .routes(routes!(inbox::list))
        .routes(routes!(inbox::count))
        .routes(routes!(inbox::seen))
        .routes(routes!(history::list))
        .routes(routes!(history::months))
        // The body names the vehicles: the handlers ask for the role for each of them.
        .routes(routes!(imports::create, imports::list))
        .routes(routes!(imports::show))
        .routes(routes!(imports::undo))
        .routes(routes!(exchange_rates::show))
        .routes(routes!(summary::months))
        .routes(routes!(stations::list))
        .routes(routes!(map::info))
        .routes(routes!(map::tile))
        .routes(routes!(map_stations::list))
        .routes(routes!(map_stations::search))
        .routes(routes!(summary::summary))
        .routes(routes!(summary::years))
        .routes(routes!(stats::consumption))
        .routes(routes!(stats::fuel_costs))
        .routes(routes!(stats::price))
        .routes(routes!(stats::stops))
        .routes(routes!(stats_distance::distance))
        .routes(routes!(stats_savings::savings_of))
        .routes(routes!(stats_stations::stations))
        .routes(routes!(export::vehicle_csv, export::selection_csv))
        .routes(routes!(export::costs_csv, export::selected_costs_csv))
        .routes(routes!(export::backup))
}

/// Routes for instance admins, all under `/admin`.
fn admin() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(admin::audit_log))
        .routes(routes!(
            admin::instance_settings,
            admin::update_instance_settings
        ))
        .routes(routes!(admin::complete_setup))
        .routes(routes!(admin::reset_user_totp))
        .routes(routes!(admin::set_password_login))
        .routes(routes!(admin::set_invite_new_users))
        .routes(routes!(map::administration))
        .routes(routes!(map::start, map::cancel))
        .routes(routes!(map::remove))
        .routes(routes!(users::list))
        .routes(routes!(users::set_disabled))
        .routes(routes!(users::set_admin))
        .routes(routes!(users::reset_password))
}

/// (method, full route template) of every operation in a document.
fn operations(doc: &openapi::OpenApi) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for (path, item) in &doc.paths.paths {
        let methods = [
            ("GET", item.get.is_some()),
            ("POST", item.post.is_some()),
            ("PUT", item.put.is_some()),
            ("PATCH", item.patch.is_some()),
            ("DELETE", item.delete.is_some()),
            // Anything else would be missed by the access tests: refuse to build.
            (
                "other",
                item.head.is_some() || item.options.is_some() || item.trace.is_some(),
            ),
        ];
        for (method, present) in methods {
            assert!(
                !(present && method == "other"),
                "unsupported method on {path}"
            );
            if present {
                found.push((method.to_owned(), format!("{API_PREFIX}{path}")));
            }
        }
    }
    found
}

/// The access policy: the public list comes from the `public` router itself.
#[must_use]
pub fn policy() -> Policy {
    Policy::new(operations(&public().into_openapi()))
}

/// The `OpenAPI` document of the whole API.
#[must_use]
pub fn openapi() -> openapi::OpenApi {
    OpenApiRouter::<AppState>::with_openapi(ApiDoc::openapi())
        .nest(API_PREFIX, routes_without_layers())
        .into_openapi()
}

/// The document as committed in `backend/openapi.json` (pretty, newline at the end).
#[must_use]
pub fn openapi_json_text() -> String {
    let mut text = openapi()
        .to_pretty_json()
        .expect("the API document serialises");
    text.push('\n');
    text
}

fn routes_without_layers() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .merge(public())
        .merge(authenticated())
        .nest("/admin", admin())
}

/// The machine-readable description of this API (`OpenAPI` 3.1).
#[utoipa::path(
    get,
    path = "/openapi.json",
    tag = "instance",
    responses((status = 200, description = "This document", content_type = "application/json"))
)]
pub async fn openapi_json() -> impl IntoResponse {
    static DOCUMENT: OnceLock<String> = OnceLock::new();
    (
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        )],
        DOCUMENT.get_or_init(openapi_json_text).clone(),
    )
}

/// All `/api/v1` routes. Every request first passes the cross-site check, then
/// the access guard (client IP, session, general rate limit, decision).
pub fn router(state: &AppState) -> Router<AppState> {
    let guard = GuardState {
        app: state.clone(),
        policy: Arc::new(policy()),
    };
    let (router, _) = routes_without_layers().split_for_parts();
    router
        .method_not_allowed_fallback(method_not_allowed)
        .fallback(not_found)
        .layer(middleware::from_fn_with_state(guard, access::guard))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            csrf::middleware,
        ))
}

pub async fn not_found() -> ApiError {
    ApiError::NotFound
}

async fn method_not_allowed() -> ApiError {
    ApiError::MethodNotAllowed
}
