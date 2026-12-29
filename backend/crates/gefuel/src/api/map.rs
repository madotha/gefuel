//! `/map`: what there is to draw a map with, and the tiles of the maps on this server.
//! `/admin/map`: the countries whose maps can be fetched. See [`crate::maps`].

use std::sync::Arc;

use axum::{
    Json,
    extract::State,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;
use serde_json::json;
use utoipa::ToSchema;

use crate::{
    access::{AdminUser, CurrentUser},
    api::{extract::ApiPath, vehicles::date_text},
    db::{self, audit::Action},
    error::{ApiError, ProblemDoc},
    map_download::{Failure, country},
    maps::{CountryStatus, DownloadState, Folder, MapPicture, Maps},
    pmtiles::tile_id,
    security::OSM_TILES,
    web::AppState,
};

/// OpenStreetMap's tiles end here.
const OSM_MAX_ZOOM: u8 = 19;

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TileKind {
    /// Vector tiles in the scheme of Protomaps' basemap, version 4.
    Vector,
    /// Pictures of 256 by 256 pixels.
    Raster,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MapTiles {
    pub kind: TileKind,
    /// With `{z}`, `{x}` and `{y}`: a path on this server, or another server's address.
    pub url: String,
    /// The deepest zoom there is; below it the map enlarges this one.
    pub max_zoom: u8,
    /// The countries with a detailed map; empty for `osm`, which has the whole world.
    pub countries: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StationData {
    /// The date of the data.
    #[schema(format = Date)]
    pub date: String,
    pub stations: i32,
    /// The data says which stations lie on a motorway: `motorway` can be asked for. An older server leaves it out.
    pub motorway: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MapInfo {
    pub picture: MapPicture,
    /// `null`: no picture, only the list. Also when `own` is chosen and no map is there.
    pub tiles: Option<MapTiles>,
    /// `null`: no stations are loaded, so there is nothing to search on the map.
    pub stations: Option<StationData>,
}

/// What the map can show on this instance.
#[utoipa::path(
    get,
    path = "/map",
    operation_id = "map_info",
    tag = "map",
    responses(
        (status = 200, description = "The picture and the station data", body = MapInfo),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn info(
    State(state): State<AppState>,
    _user: CurrentUser,
) -> Result<Json<MapInfo>, ApiError> {
    let picture = state.map_picture.refresh(&state.pool).await?;
    let tiles = match picture {
        MapPicture::None => None,
        MapPicture::Osm => Some(MapTiles {
            kind: TileKind::Raster,
            url: format!("{OSM_TILES}/{{z}}/{{x}}/{{y}}.png"),
            max_zoom: OSM_MAX_ZOOM,
            countries: Vec::new(),
        }),
        MapPicture::Own => {
            let maps = state.maps.usable();
            // The zoom that all of them have, or some would end in nothing.
            let max_zoom = maps.iter().map(|(_, map)| map.max_zoom()).min();
            max_zoom.map(|max_zoom| MapTiles {
                kind: TileKind::Vector,
                url: "/api/v1/map/{z}/{x}/{y}".to_owned(),
                max_zoom,
                countries: maps.into_iter().map(|(code, _)| code).collect(),
            })
        }
    };
    let stations = db::map_stations::loaded(&state.pool)
        .await?
        .map(|loaded| StationData {
            date: date_text(loaded.version),
            stations: loaded.stations,
            motorway: loaded.motorway,
        });
    Ok(Json(MapInfo {
        picture,
        tiles,
        stations,
    }))
}

/// A tile of the maps on this server (`picture` `own`), packed with gzip. Has a rate limit of
/// its own. Browsers do not keep it: after signing out nothing tells where somebody has looked.
#[utoipa::path(
    get,
    path = "/map/{z}/{x}/{y}",
    operation_id = "map_tile",
    tag = "map",
    params(
        ("z" = u8, Path, description = "Zoom, 0 to `max_zoom`"),
        ("x" = u32, Path, description = "Column"),
        ("y" = u32, Path, description = "Row, from the north"),
    ),
    responses(
        (status = 200, description = "A vector tile", body = Vec<u8>, content_type = "application/vnd.mapbox-vector-tile"),
        (status = 204, description = "No map has this tile: nothing to draw"),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such tile, or the picture is not `own`", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 429, description = "`too_many_requests`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn tile(
    State(state): State<AppState>,
    _user: CurrentUser,
    ApiPath((z, x, y)): ApiPath<(u8, u32, u32)>,
) -> Result<Response, ApiError> {
    if state.map_picture.get() != MapPicture::Own {
        return Err(ApiError::NotFound);
    }
    let id = tile_id(z, x, y).ok_or(ApiError::NotFound)?;
    let Some((map, place)) = state.maps.find(id).await else {
        return Ok(StatusCode::NO_CONTENT.into_response());
    };
    let Some(tile) = state.maps.tile(map, place).await else {
        return Ok(StatusCode::NO_CONTENT.into_response());
    };
    Ok((
        [
            (header::CONTENT_TYPE, "application/vnd.mapbox-vector-tile"),
            (header::CONTENT_ENCODING, "gzip"),
        ],
        tile,
    )
        .into_response())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MapDownloadState {
    /// Another country comes first.
    Waiting,
    Running,
    Failed,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MapDownload {
    pub state: MapDownloadState,
    /// Bytes written so far.
    pub done_bytes: u64,
    /// `null` until the source has told what there is.
    pub total_bytes: Option<u64>,
    /// Only for `failed`.
    pub error: Option<Failure>,
}

/// The map of a country that is there.
#[derive(Debug, Serialize, ToSchema)]
pub struct CountryMap {
    /// The file is there but cannot be used: it counts as none. Fetch it again or remove it.
    pub damaged: bool,
    pub bytes: Option<u64>,
    /// The date of its data; `null` when the file does not tell.
    #[schema(format = Date)]
    pub data_date: Option<String>,
    pub max_zoom: Option<u8>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MapCountry {
    /// ISO 3166 code, e.g. `CH`; the app knows its name.
    pub code: String,
    /// About how large its map is; `null` when it cannot be fetched (a file put into the folder by hand).
    pub estimated_bytes: Option<u64>,
    /// `null`: not there.
    pub map: Option<CountryMap>,
    /// `null`: nothing is being fetched. A newer map replaces the one that is there at the end.
    pub download: Option<MapDownload>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MapAdministration {
    pub folder: Folder,
    /// Free space on its disk. 500 MB of it always stay free.
    pub free_bytes: Option<u64>,
    /// The server the maps come from.
    pub source: String,
    /// By code.
    pub countries: Vec<MapCountry>,
}

fn response(status: CountryStatus) -> MapCountry {
    MapCountry {
        code: status.code,
        estimated_bytes: status.country.map(|country| country.megabytes * 1_000_000),
        map: status.map.map(|map| {
            let map = map.ok();
            CountryMap {
                damaged: map.is_none(),
                bytes: map.as_ref().map(|map| map.bytes()),
                data_date: map
                    .as_ref()
                    .and_then(|map| map.data_date().map(str::to_owned)),
                max_zoom: map.as_ref().map(|map| map.max_zoom()),
            }
        }),
        download: status.download.map(|(state, done, total)| {
            let (state, error) = match state {
                DownloadState::Waiting => (MapDownloadState::Waiting, None),
                DownloadState::Running => (MapDownloadState::Running, None),
                DownloadState::Failed(failure) => (MapDownloadState::Failed, Some(failure)),
            };
            MapDownload {
                state,
                done_bytes: done,
                total_bytes: (total > 0).then_some(total),
                error,
            }
        }),
    }
}

/// Everything the page of the maps shows. It reads the folder, so not in an async task.
async fn overview(maps: &Arc<Maps>) -> Result<Json<MapAdministration>, ApiError> {
    let maps = Arc::clone(maps);
    tokio::task::spawn_blocking(move || {
        let (folder, free_bytes) = maps.folder();
        Json(MapAdministration {
            folder,
            free_bytes,
            source: maps.source_host(),
            countries: maps.status().into_iter().map(response).collect(),
        })
    })
    .await
    .map_err(|error| ApiError::Internal(error.into()))
}

/// The countries with their maps and downloads. Ask again every few seconds while one is
/// being fetched.
#[utoipa::path(
    get,
    path = "/map",
    operation_id = "map_administration",
    tag = "admin",
    responses(
        (status = 200, description = "The folder and the countries", body = MapAdministration),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: not an instance admin", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn administration(
    State(state): State<AppState>,
    _admin: AdminUser,
) -> Result<Json<MapAdministration>, ApiError> {
    overview(&state.maps).await
}

async fn audit(
    state: &AppState,
    admin: &AdminUser,
    action: Action,
    code: &str,
) -> Result<(), ApiError> {
    let detail = json!({ "country": code });
    db::audit::record(&state.pool, Some(admin.0.id()), action, None, detail).await?;
    Ok(())
}

/// Starts fetching a country's map from the source; a map that is there is used until the
/// new one is complete. Asked again while it is fetched, it changes nothing.
#[utoipa::path(
    post,
    path = "/map/countries/{code}/download",
    operation_id = "start_map_download",
    tag = "admin",
    params(("code" = String, Path, description = "ISO 3166 code from the list, e.g. `CH`")),
    responses(
        (status = 200, description = "It waits or runs; everything as it is now", body = MapAdministration),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: not an instance admin", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: not in the list", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`map_folder_missing`, `map_folder_read_only`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn start(
    State(state): State<AppState>,
    admin: AdminUser,
    ApiPath(code): ApiPath<String>,
) -> Result<Json<MapAdministration>, ApiError> {
    let country = country(&code).ok_or(ApiError::NotFound)?;
    writable(&state.maps)?;
    if state.maps.start(country) {
        audit(&state, &admin, Action::MapDownloadStarted, country.code).await?;
    }
    overview(&state.maps).await
}

fn writable(maps: &Maps) -> Result<(), ApiError> {
    match maps.folder().0 {
        Folder::Missing => Err(ApiError::Conflict("map_folder_missing")),
        Folder::ReadOnly => Err(ApiError::Conflict("map_folder_read_only")),
        Folder::Ready => Ok(()),
    }
}

/// Breaks a download off, or clears away that it failed. A map from before stays.
#[utoipa::path(
    delete,
    path = "/map/countries/{code}/download",
    operation_id = "cancel_map_download",
    tag = "admin",
    params(("code" = String, Path, description = "ISO 3166 code from the list")),
    responses(
        (status = 200, description = "Nothing is fetched any more; everything as it is now", body = MapAdministration),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: not an instance admin", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: not in the list", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn cancel(
    State(state): State<AppState>,
    _admin: AdminUser,
    ApiPath(code): ApiPath<String>,
) -> Result<Json<MapAdministration>, ApiError> {
    if !state.maps.knows(&code) {
        return Err(ApiError::NotFound);
    }
    state.maps.cancel(&code);
    overview(&state.maps).await
}

/// Deletes a country's map, and breaks off its download.
#[utoipa::path(
    delete,
    path = "/map/countries/{code}",
    operation_id = "remove_map",
    tag = "admin",
    params(("code" = String, Path, description = "ISO 3166 code from the list")),
    responses(
        (status = 200, description = "It is gone; everything as it is now", body = MapAdministration),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: not an instance admin", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: not in the list", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 409, description = "`map_folder_missing`, `map_folder_read_only`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn remove(
    State(state): State<AppState>,
    admin: AdminUser,
    ApiPath(code): ApiPath<String>,
) -> Result<Json<MapAdministration>, ApiError> {
    if !state.maps.knows(&code) {
        return Err(ApiError::NotFound);
    }
    writable(&state.maps)?;
    audit(&state, &admin, Action::MapRemoved, &code).await?;
    state
        .maps
        .remove(&code)
        .map_err(|error| ApiError::Internal(error.into()))?;
    overview(&state.maps).await
}
