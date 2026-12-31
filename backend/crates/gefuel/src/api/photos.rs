//! The photo of a vehicle. What happens to the bytes is in `crate::photo`.

use std::time::Duration;

use axum::{
    Json,
    body::Bytes,
    extract::{FromRequest, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::json;
use tokio::sync::Semaphore;

use crate::{
    access::vehicle::{Own, Read, VehicleAccess},
    api::vehicles::VehicleResponse,
    db::{self, audit::Action},
    error::{ApiError, ProblemDoc},
    photo,
    web::AppState,
};

/// The photo of the vehicle, for everyone who sees the vehicle. The `ETag` is another one with every new photo; a
/// request with it in `If-None-Match` gets `304`.
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/photo",
    operation_id = "vehicle_photo",
    tag = "vehicles",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    responses(
        (status = 200, description = "The picture, at most 1600 px a side and 512 KiB", content_type = "image/jpeg", body = String),
        (status = 304, description = "Still the one the client has"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, not shared with the user, without a photo, or photos are off", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn show(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let known = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok());
    if let Some(known) = known {
        let version = db::vehicles::photo_version(&state.pool, &access)
            .await?
            .ok_or(ApiError::NotFound)?;
        // Nobody on the way may weaken it by compressing, so this is all there is to compare.
        if known.split(',').any(|tag| tag.trim() == etag(version)) {
            let tag = HeaderValue::try_from(etag(version)).map_err(ApiError::internal)?;
            return Ok((StatusCode::NOT_MODIFIED, [(header::ETAG, tag)]).into_response());
        }
    }
    let (version, picture) = db::vehicles::photo(&state.pool, &access)
        .await?
        .ok_or(ApiError::NotFound)?;
    let tag = HeaderValue::try_from(etag(version)).map_err(ApiError::internal)?;
    Ok((
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("image/jpeg")),
            (header::ETAG, tag),
        ],
        picture,
    )
        .into_response())
}

fn etag(version: uuid::Uuid) -> String {
    format!("\"{version}\"")
}

/// Adds the photo or replaces it (owner only). The body is a JPEG or PNG of at most 2 MiB, 2560 px a side and
/// 5 megapixels. The server writes it anew: turned as the camera was held, at most 1600 px a side, as JPEG,
/// and without anything else the file held (place, time, camera). The vehicle's `version` stays.
#[utoipa::path(
    put,
    path = "/vehicles/{vehicle_id}/photo",
    operation_id = "set_vehicle_photo",
    tag = "vehicles",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    request_body(content = String, content_type = "image/jpeg", description = "The bytes of the picture; also `image/png`"),
    responses(
        (status = 200, description = "The vehicle with its new `photo_version`", body = VehicleResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: only the owner changes the photo; `photos_off`: an admin has switched photos off", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`vehicle_archived`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 413, description = "`payload_too_large`: more than 2 MiB", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`photo`: `unsupported` (no JPEG or PNG, or a broken one), `too_many_pixels`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "`too_many_requests`: more than 6 a minute; nothing of the picture was read", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 503, description = "`busy`: others are sending photos; try again", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn set(
    State(state): State<AppState>,
    access: VehicleAccess<Own>,
    request: Request,
) -> Result<Json<VehicleResponse>, ApiError> {
    if !db::instance::photos_enabled(&state.pool).await? {
        return Err(ApiError::PhotosOff);
    }
    // Before anything of the picture is read: what is held in memory is limited, too.
    state.auth.limiters.check_photo(access.user_id())?;
    let sent = receive(request).await?;
    let picture = photo::prepare(sent.into()).await?;
    change(&state, &access, Some(&picture)).await
}

/// So many pictures are on their way in at once, with at most 2 MiB each.
static ARRIVING: Semaphore = Semaphore::const_new(8);
/// Slower than 35 KB a second for the largest one is not waited for.
const ARRIVES_WITHIN: Duration = Duration::from_secs(60);

async fn receive(request: Request) -> Result<Bytes, ApiError> {
    let _slot = ARRIVING.try_acquire().map_err(|_| ApiError::Busy {
        retry_after_secs: 10,
    })?;
    tokio::time::timeout(ARRIVES_WITHIN, Bytes::from_request(request, &()))
        .await
        .map_err(|_| ApiError::MalformedBody)?
        .map_err(|rejection| {
            if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
                ApiError::PayloadTooLarge
            } else {
                ApiError::MalformedBody
            }
        })
}

/// Removes the photo (owner only), also while photos are switched off. Without one nothing happens.
#[utoipa::path(
    delete,
    path = "/vehicles/{vehicle_id}/photo",
    operation_id = "remove_vehicle_photo",
    tag = "vehicles",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle")),
    responses(
        (status = 200, description = "The vehicle as it is now", body = VehicleResponse),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: only the owner removes the photo", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`vehicle_archived`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn remove(
    State(state): State<AppState>,
    access: VehicleAccess<Own>,
) -> Result<Json<VehicleResponse>, ApiError> {
    change(&state, &access, None).await
}

/// `None`: removes it.
async fn change(
    state: &AppState,
    access: &VehicleAccess<Own>,
    picture: Option<&[u8]>,
) -> Result<Json<VehicleResponse>, ApiError> {
    let mut tx = state.pool.begin().await?;
    // Whoever has handed the vehicle over or archived it meanwhile is refused here.
    access.lock(&mut *tx).await?;
    let changed = if let Some(picture) = picture {
        // Switched off while the picture was on its way.
        if !db::instance::photos_enabled(&mut *tx).await? {
            return Err(ApiError::PhotosOff);
        }
        db::vehicles::set_photo(&mut *tx, access, picture).await?;
        true
    } else {
        db::vehicles::delete_photo(&mut *tx, access).await?
    };
    if changed {
        db::audit::record(
            &mut *tx,
            Some(access.user_id()),
            Action::VehicleUpdated,
            Some(("vehicle", access.vehicle_id())),
            json!({ "fields": ["photo"] }),
        )
        .await?;
    }
    let vehicle = db::vehicles::get(&mut *tx, access)
        .await?
        .ok_or(ApiError::NotFound)?;
    let plates = db::vehicles::plates(&mut *tx, access).await?;
    tx.commit().await?;
    Ok(Json(VehicleResponse::new(vehicle, plates)?))
}
