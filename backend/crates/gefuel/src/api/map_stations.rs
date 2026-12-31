//! `/vehicles/{vehicle_id}/map-stations`: the fuel stations and places of OpenStreetMap
//! (loaded by [`crate::station_file`]), with what the vehicle knows of them. The data is
//! public; the vehicle in the address is there for its own names. Nothing is stored.

use axum::{
    Json,
    extract::{Query, State, rejection::QueryRejection},
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::{
    access::vehicle::{Read, VehicleAccess},
    api::{fuel_stops::parse_coordinate_micro, stations::StationResponse},
    db::{
        self,
        map_stations::{Area, MapStation, Near},
    },
    error::{ApiError, FieldError, ProblemDoc},
    station_file::search_words,
    stations::{Known, Own, Station, narrowing, stations},
    web::AppState,
};

/// Stations of one answer about an area.
const AREA_LIMIT: i64 = 300;
/// The largest area, in degrees each way: beyond it nobody can tell pins apart.
const AREA_DEGREES: i32 = 6;
const SEARCH_STATIONS: i64 = 30;
const SEARCH_PLACES: i64 = 6;
/// Longest search text, in characters, and how many of its words count.
const SEARCH_MAX: usize = 100;
const SEARCH_WORDS: usize = 6;

/// Where a station lies, as worked out from the roads in the map. Expressways (`motorroad`) count as motorways.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Motorway {
    /// Reached from the motorway, or in a service or rest area on it. Which carriageway leads there is not known.
    On,
    Off,
}

impl From<bool> for Motorway {
    fn from(on: bool) -> Self {
        if on { Self::On } else { Self::Off }
    }
}

/// Reads the filter: `true` on the motorway, `false` off it.
fn filter(typed: Option<&str>) -> Result<Option<bool>, ApiError> {
    match typed {
        None => Ok(None),
        Some("on") => Ok(Some(true)),
        Some("off") => Ok(Some(false)),
        Some(_) => Err(ApiError::field("motorway", "invalid")),
    }
}

/// What the vehicle knows of a station of the map.
#[derive(Debug, Serialize, ToSchema)]
pub struct OwnStation {
    /// True: the same station (`osm_id`), so its `name` is the one to show. False: a station
    /// of the vehicle without an OSM ID within about 100 m; only the user can say whether
    /// it is the same.
    pub same: bool,
    pub station: StationResponse,
}

/// A fuel station of OpenStreetMap.
#[derive(Debug, Serialize, ToSchema)]
pub struct MapStationResponse {
    /// `node/1`, `way/1` or `relation/1`; the `station_osm_id` of a stop there.
    pub osm_id: String,
    /// The name, else the brand or the operator; `null` when the map knows none.
    pub name: Option<String>,
    /// Only when it differs from the name.
    pub brand: Option<String>,
    /// With the number.
    pub street: Option<String>,
    pub postcode: Option<String>,
    pub town: Option<String>,
    /// The nearest place; only when the map does not know the town.
    pub nearby: Option<String>,
    /// ISO 3166 code, e.g. `CH`.
    pub country: String,
    /// Degrees.
    pub lat: String,
    pub lon: String,
    /// `null`: the map does not tell, or the data has no such marks (`GET /map`).
    pub motorway: Option<Motorway>,
    pub own: Option<OwnStation>,
}

/// Millionths of a degree as degrees.
fn degrees(micro: i32) -> String {
    super::vehicles::decimal_text(rust_decimal::Decimal::new(micro.into(), 6))
}

fn response(station: MapStation, own: &Own) -> MapStationResponse {
    let own = own
        .known(&station.osm_id, (station.lat, station.lon))
        .map(|known| match known {
            Known::Same(own) => OwnStation {
                same: true,
                station: own.into(),
            },
            Known::Maybe(own) => OwnStation {
                same: false,
                station: own.into(),
            },
        });
    MapStationResponse {
        osm_id: station.osm_id,
        name: station.name,
        brand: station.brand,
        street: station.street,
        postcode: station.postcode,
        town: station.town,
        nearby: station.nearby,
        country: station.country,
        lat: degrees(station.lat),
        lon: degrees(station.lon),
        motorway: station.motorway.map(Motorway::from),
        own,
    }
}

async fn own_stations(
    state: &AppState,
    access: &VehicleAccess<Read>,
) -> Result<Vec<Station>, ApiError> {
    let stops = db::fuel_stops::station_stops(&state.pool, access, None).await?;
    Ok(stations(stops, "", usize::MAX))
}

fn near(lat: i32, lon: i32) -> Near {
    Near {
        lat,
        lon,
        narrow: i64::try_from(narrowing(lat.into())).unwrap_or(0),
    }
}

/// Degrees, up to 6 decimals, e.g. `47.05`.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub struct AreaQuery {
    /// Degrees with up to 6 decimals, like the other three.
    #[param(required = true)]
    pub south: Option<String>,
    #[param(required = true)]
    pub west: Option<String>,
    /// At most 6 degrees north of `south`.
    #[param(required = true)]
    pub north: Option<String>,
    /// At most 6 degrees east of `west`.
    #[param(required = true)]
    pub east: Option<String>,
    /// Only the stations `on` or `off` the motorway. Those of which the map does not tell come only without it.
    #[param(value_type = Option<Motorway>)]
    pub motorway: Option<String>,
}

/// Reads coordinates (name, text, limit in degrees), or names every rejected one.
fn coordinates<const N: usize>(
    typed: [(&str, Option<&str>, i32); N],
) -> Result<[i32; N], ApiError> {
    let mut errors = Vec::new();
    let read = typed.map(|(field, text, limit)| {
        text.ok_or("required")
            .and_then(|text| parse_coordinate_micro(text, limit))
            .unwrap_or_else(|code| {
                errors.push(FieldError::new(field, code));
                0
            })
    });
    if errors.is_empty() {
        Ok(read)
    } else {
        Err(ApiError::Validation(errors))
    }
}

impl AreaQuery {
    fn area(&self) -> Result<Area, ApiError> {
        let [south, west, north, east] = coordinates([
            ("south", self.south.as_deref(), 90),
            ("west", self.west.as_deref(), 180),
            ("north", self.north.as_deref(), 90),
            ("east", self.east.as_deref(), 180),
        ])?;
        for (field, size) in [("north", north - south), ("east", east - west)] {
            if size < 0 {
                return Err(ApiError::field(field, "out_of_range"));
            }
            if size > AREA_DEGREES * 1_000_000 {
                return Err(ApiError::field(field, "too_large"));
            }
        }
        Ok(Area {
            south,
            west,
            north,
            east,
        })
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AreaStations {
    /// Up to 300, those nearest to the middle first.
    pub stations: Vec<MapStationResponse>,
    /// There are more in this area: zoom in to see them.
    pub more: bool,
}

/// The fuel stations of `OpenStreetMap` in a part of the map. Without station data
/// (`GET /map`) the answer is empty.
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/map-stations",
    operation_id = "list_map_stations",
    tag = "map",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle whose own names count"), AreaQuery),
    responses(
        (status = 200, description = "The stations", body = AreaStations),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`south`, `west`, `north`, `east`: `required`, `invalid`, `too_many_decimals`, `out_of_range`; `north`, `east`: `too_large`; `motorway`: `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    query: Result<Query<AreaQuery>, QueryRejection>,
) -> Result<Json<AreaStations>, ApiError> {
    let Query(query) = query.map_err(|_| ApiError::field("query", "invalid"))?;
    let area = query.area()?;
    let motorway = filter(query.motorway.as_deref())?;
    let middle = near(
        i32::midpoint(area.south, area.north),
        i32::midpoint(area.west, area.east),
    );
    let mut found =
        db::map_stations::in_area(&state.pool, area, middle, motorway, AREA_LIMIT + 1).await?;
    let limit = usize::try_from(AREA_LIMIT).unwrap_or(usize::MAX);
    let more = found.len() > limit;
    found.truncate(limit);
    let own = own_stations(&state, &access).await?;
    let own = Own::new(&own);
    Ok(Json(AreaStations {
        stations: found.into_iter().map(|one| response(one, &own)).collect(),
        more,
    }))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub struct SearchQuery {
    /// Words of a place, or of a station's name, brand or address; the beginnings
    /// suffice. Accents and case do not matter. Up to 100 characters; fewer than two letters
    /// or digits find nothing.
    #[param(required = true)]
    pub q: Option<String>,
    /// The middle of the map, or where the user is: the stations nearest to it come first.
    /// Both or neither.
    pub lat: Option<String>,
    pub lon: Option<String>,
    /// Only the stations `on` or `off` the motorway; the places stay. As for an area.
    #[param(value_type = Option<Motorway>)]
    pub motorway: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PlaceKind {
    City,
    Town,
    Village,
}

/// A city, town or village.
#[derive(Debug, Serialize, ToSchema)]
pub struct PlaceResponse {
    pub name: String,
    pub kind: PlaceKind,
    /// ISO 3166 code, e.g. `CH`.
    pub country: String,
    /// Degrees.
    pub lat: String,
    pub lon: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SearchResults {
    /// Up to 6, the larger ones first.
    pub places: Vec<PlaceResponse>,
    /// Up to 30, the nearest first; by name when `lat` and `lon` are left out.
    pub stations: Vec<MapStationResponse>,
}

/// Searches places and fuel stations of `OpenStreetMap`. The vehicle's own names are not
/// searched here: they are in `GET /vehicles/{vehicle_id}/stations?q=`.
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/map-stations/search",
    operation_id = "search_map_stations",
    tag = "map",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle whose own names count"), SearchQuery),
    responses(
        (status = 200, description = "What was found", body = SearchResults),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`q`: `required`, `too_long`; `lat`, `lon`: `required`, `invalid`, `too_many_decimals`, `out_of_range`; `motorway`: `invalid`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn search(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    query: Result<Query<SearchQuery>, QueryRejection>,
) -> Result<Json<SearchResults>, ApiError> {
    let Query(query) = query.map_err(|_| ApiError::field("query", "invalid"))?;
    let text = query.q.ok_or_else(|| ApiError::field("q", "required"))?;
    if text.chars().count() > SEARCH_MAX {
        return Err(ApiError::field("q", "too_long"));
    }
    let near = if query.lat.is_none() && query.lon.is_none() {
        None
    } else {
        let [lat, lon] = coordinates([
            ("lat", query.lat.as_deref(), 90),
            ("lon", query.lon.as_deref(), 180),
        ])?;
        Some(near(lat, lon))
    };
    let motorway = filter(query.motorway.as_deref())?;
    let phrase = search_words(&text);
    if phrase.chars().filter(|c| *c != ' ').count() < 2 {
        return Ok(Json(SearchResults {
            places: Vec::new(),
            stations: Vec::new(),
        }));
    }
    // Only letters and digits are left in the words, so none can end the quotes.
    let words: Vec<String> = phrase
        .split(' ')
        .take(SEARCH_WORDS)
        .map(|word| format!("'{word}':*"))
        .collect();
    let words = words.join(" & ");
    let places =
        db::map_stations::search_places(&state.pool, &words, &phrase, SEARCH_PLACES).await?;
    let found =
        db::map_stations::search_stations(&state.pool, &words, near, motorway, SEARCH_STATIONS)
            .await?;
    let own = own_stations(&state, &access).await?;
    let own = Own::new(&own);
    Ok(Json(SearchResults {
        places: places
            .into_iter()
            .map(|place| PlaceResponse {
                name: place.name,
                kind: match place.kind {
                    1 => PlaceKind::City,
                    2 => PlaceKind::Town,
                    _ => PlaceKind::Village,
                },
                country: place.country,
                lat: degrees(place.lat),
                lon: degrees(place.lon),
            })
            .collect(),
        stations: found.into_iter().map(|one| response(one, &own)).collect(),
    }))
}
