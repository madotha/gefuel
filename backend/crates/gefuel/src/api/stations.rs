//! `/vehicles/{vehicle_id}/stations`: the stations the vehicle's stops name, most
//! visited first, for picking one instead of typing it. Derived from the stops
//! (see [`crate::stations`]); everyone who sees the vehicle sees the same list.

use std::collections::HashMap;

use axum::{
    Json,
    extract::{Query, State, rejection::QueryRejection},
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    access::vehicle::{Read, VehicleAccess},
    api::{
        fuel_stops::STATION_NAME_MAX,
        map_stations::Motorway,
        vehicles::{FuelType, date_text, decimal_text},
    },
    db,
    error::{ApiError, ProblemDoc},
    stations::{Station, stations},
    web::AppState,
};

const DEFAULT_LIMIT: usize = 5;
/// Enough for the form to sort a vehicle's stations by distance on the device.
const MAX_LIMIT: usize = 100;

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
#[serde(deny_unknown_fields)]
pub struct StationsQuery {
    /// A part of the name, ignoring case and repeated spaces; `%`, `_` and every
    /// other character stand for themselves. Up to 100 characters.
    pub q: Option<String>,
    /// 1 to 100, default 5.
    #[param(value_type = Option<u32>, minimum = 1, maximum = 100)]
    pub limit: Option<String>,
}

/// A station of the vehicle.
#[derive(Debug, Serialize, ToSchema)]
pub struct StationResponse {
    /// As written on the newest stop.
    pub name: String,
    /// The newest stop there. A station has no ID of its own; this one asks for its stops (`station` of the history).
    pub last_stop_id: Uuid,
    /// Degrees of the newest stop that has coordinates; `null` when none has.
    pub lat: Option<String>,
    pub lon: Option<String>,
    /// Stops of the group, not deleted ones.
    pub visits: usize,
    /// The date as entered on the newest stop.
    #[schema(format = Date)]
    pub last_visit: String,
    /// When stops were taken over from the map: the station of OpenStreetMap, e.g. `node/123`.
    pub osm_id: Option<String>,
    /// What a litre cost at the pump on the newest stop that was not free (often that of `last_visit`), before
    /// any discount. `null`, with the four below: all of them were free.
    pub last_price_per_l: Option<String>,
    /// ISO 4217 code of `last_price_per_l`: the currency of that stop.
    pub last_currency: Option<String>,
    /// The date as entered of that stop; before `last_visit` when the fuel was free since.
    #[schema(format = Date)]
    pub last_price_date: Option<String>,
    /// The fuel of that stop, only when it was not the vehicle's.
    pub last_fuel_type: Option<FuelType>,
    /// Its name, when `last_fuel_type` is `other`.
    pub last_fuel_type_other: Option<String>,
}

impl From<&Station> for StationResponse {
    fn from(station: &Station) -> Self {
        let price = station.last_price.as_ref();
        Self {
            name: station.name.clone(),
            last_stop_id: station.last_stop_id,
            lat: station.position.map(|(lat, _)| decimal_text(lat)),
            lon: station.position.map(|(_, lon)| decimal_text(lon)),
            visits: station.visits,
            last_visit: date_text(station.last_visit),
            osm_id: station.osm_id.clone(),
            last_price_per_l: price.map(|price| price.per_l.to_string()),
            last_currency: price.map(|price| price.currency.clone()),
            last_price_date: price.map(|price| date_text(price.date)),
            last_fuel_type: price
                .and_then(|price| price.fuel.as_deref())
                .map(FuelType::parse),
            last_fuel_type_other: price.and_then(|price| price.fuel_other.clone()),
        }
    }
}

/// A station of the vehicle, with what the map tells of it.
#[derive(Debug, Serialize, ToSchema)]
pub struct ListedStation {
    #[serde(flatten)]
    pub station: StationResponse,
    /// `null`: without an `osm_id`, or the map does not tell.
    pub motorway: Option<Motorway>,
}

fn parse_limit(typed: Option<&str>) -> Result<usize, &'static str> {
    let Some(typed) = typed else {
        return Ok(DEFAULT_LIMIT);
    };
    if !typed.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("invalid");
    }
    let limit: usize = typed.parse().map_err(|_| "invalid")?;
    if (1..=MAX_LIMIT).contains(&limit) {
        Ok(limit)
    } else {
        Err("out_of_range")
    }
}

/// The vehicle's stations, the most visited first, then the most recent.
#[utoipa::path(
    get,
    path = "/vehicles/{vehicle_id}/stations",
    operation_id = "list_stations",
    tag = "fuel-stops",
    params(("vehicle_id" = Uuid, Path, description = "The vehicle"), StationsQuery),
    responses(
        (status = 200, description = "The stations; the same `osm_id` is one whatever its name, else the same name at places more than about 500 m apart is several", body = Vec<ListedStation>),
        (status = 401, description = "`unauthorized`: not signed in", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no such vehicle, deleted, or not shared with the user", body = ProblemDoc, content_type = "application/problem+json"),
        (status = 422, description = "`q`: `too_long`; `limit`: `invalid`, `out_of_range`", body = ProblemDoc, content_type = "application/problem+json"),
    )
)]
pub async fn list(
    State(state): State<AppState>,
    access: VehicleAccess<Read>,
    query: Result<Query<StationsQuery>, QueryRejection>,
) -> Result<Json<Vec<ListedStation>>, ApiError> {
    let Query(query) = query.map_err(|_| ApiError::field("q", "invalid"))?;
    let query_text = query.q.unwrap_or_default();
    if query_text.chars().count() > STATION_NAME_MAX {
        return Err(ApiError::field("q", "too_long"));
    }
    let limit =
        parse_limit(query.limit.as_deref()).map_err(|code| ApiError::field("limit", code))?;
    let stops = db::fuel_stops::station_stops(&state.pool, &access, None).await?;
    let found = stations(stops, &query_text, limit);
    let ids: Vec<String> = found.iter().filter_map(|one| one.osm_id.clone()).collect();
    let known = if ids.is_empty() {
        HashMap::new()
    } else {
        db::map_stations::motorway(&state.pool, &ids).await?
    };
    Ok(Json(
        found
            .iter()
            .map(|one| ListedStation {
                station: one.into(),
                motorway: one
                    .osm_id
                    .as_ref()
                    .and_then(|id| known.get(id))
                    .map(|on| (*on).into()),
            })
            .collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_is_one_to_a_hundred() {
        assert_eq!(parse_limit(None), Ok(5));
        assert_eq!(parse_limit(Some("1")), Ok(1));
        assert_eq!(parse_limit(Some("100")), Ok(100));
        for typed in ["0", "101", "1000"] {
            assert_eq!(parse_limit(Some(typed)), Err("out_of_range"), "{typed}");
        }
        for typed in ["", "-1", "2.5", "five", " 3", "+3"] {
            assert_eq!(parse_limit(Some(typed)), Err("invalid"), "{typed}");
        }
    }
}
