//! `stations`, `places` and `station_data`: OpenStreetMap's fuel stations and place names.
//! Public data; which station a vehicle knows is decided in [`crate::stations`].

use sqlx::{PgConnection, PgExecutor};
use time::Date;
use tokio::sync::mpsc;

use crate::station_file::Head;

/// The tables a file fills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Table {
    Stations = 0,
    Places = 1,
}

/// The date of the loaded data; `None`: nothing is loaded.
pub async fn version(executor: impl PgExecutor<'_>) -> Result<Option<Date>, sqlx::Error> {
    sqlx::query_scalar!("SELECT version FROM station_data")
        .fetch_optional(executor)
        .await
}

/// The date of the loaded data and the number of its stations.
pub async fn loaded(executor: impl PgExecutor<'_>) -> Result<Option<(Date, i32)>, sqlx::Error> {
    let row = sqlx::query!("SELECT version, stations FROM station_data")
        .fetch_optional(executor)
        .await?;
    Ok(row.map(|row| (row.version, row.stations)))
}

/// Copies the rows, first those of the stations, into two tables of this transaction.
pub async fn receive(
    conn: &mut PgConnection,
    rows: &mut mpsc::Receiver<(Table, Vec<u8>)>,
) -> Result<(), sqlx::Error> {
    // Not `query!`: these tables exist only in here.
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE new_stations (LIKE stations) ON COMMIT DROP;
         CREATE TEMPORARY TABLE new_places (LIKE places) ON COMMIT DROP;",
    )
    .execute(&mut *conn)
    .await?;
    let mut next = rows.recv().await;
    for (table, statement) in [
        (Table::Stations, "COPY new_stations FROM STDIN"),
        (Table::Places, "COPY new_places FROM STDIN"),
    ] {
        let mut copy = conn.copy_in_raw(statement).await?;
        while let Some((_, chunk)) = next.take_if(|(to, _)| *to == table) {
            copy.send(chunk).await?;
            next = rows.recv().await;
        }
        copy.finish().await?;
    }
    Ok(())
}

/// Makes the tables hold what was received: only what differs is written, and searches go on
/// with the data of before until the end of the transaction.
pub async fn take_over(conn: &mut PgConnection, head: Head) -> Result<(), sqlx::Error> {
    sqlx::raw_sql(
        "ALTER TABLE new_stations ADD PRIMARY KEY (osm_id);
         ALTER TABLE new_places ADD PRIMARY KEY (osm_id);
         ANALYZE new_stations;
         ANALYZE new_places;
         DELETE FROM stations AS old
         WHERE NOT EXISTS (SELECT FROM new_stations AS new WHERE new.osm_id = old.osm_id);
         DELETE FROM places AS old
         WHERE NOT EXISTS (SELECT FROM new_places AS new WHERE new.osm_id = old.osm_id);
         INSERT INTO stations AS old SELECT * FROM new_stations
         ON CONFLICT (osm_id) DO UPDATE SET
             name = excluded.name, brand = excluded.brand, street = excluded.street,
             postcode = excluded.postcode, town = excluded.town, nearby = excluded.nearby,
             country = excluded.country, lat = excluded.lat, lon = excluded.lon,
             search = excluded.search
         WHERE old IS DISTINCT FROM excluded;
         INSERT INTO places AS old SELECT * FROM new_places
         ON CONFLICT (osm_id) DO UPDATE SET
             kind = excluded.kind, name = excluded.name, country = excluded.country,
             lat = excluded.lat, lon = excluded.lon, population = excluded.population,
             search = excluded.search
         WHERE old IS DISTINCT FROM excluded;
         ANALYZE stations;
         ANALYZE places;",
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "INSERT INTO station_data (version, stations, places) VALUES ($1, $2, $3)
         ON CONFLICT (id) DO UPDATE SET version = excluded.version, stations = excluded.stations,
                                        places = excluded.places, loaded_at = now()",
        head.version,
        i32::try_from(head.stations).unwrap_or(i32::MAX),
        i32::try_from(head.places).unwrap_or(i32::MAX),
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// A station of OpenStreetMap. Coordinates in millionths of a degree.
#[derive(Debug, Clone)]
pub struct MapStation {
    pub osm_id: String,
    pub name: Option<String>,
    pub brand: Option<String>,
    pub street: Option<String>,
    pub postcode: Option<String>,
    pub town: Option<String>,
    pub nearby: Option<String>,
    pub country: String,
    pub lat: i32,
    pub lon: i32,
}

/// A part of the map, in millionths of a degree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub south: i32,
    pub west: i32,
    pub north: i32,
    pub east: i32,
}

/// A point, and the cosine of its latitude in ten-thousandths (degrees of longitude are
/// that much shorter).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Near {
    pub lat: i32,
    pub lon: i32,
    pub narrow: i64,
}

/// The stations in an area, those nearest to `middle` first.
pub async fn in_area(
    executor: impl PgExecutor<'_>,
    area: Area,
    middle: Near,
    limit: i64,
) -> Result<Vec<MapStation>, sqlx::Error> {
    sqlx::query_as!(
        MapStation,
        "SELECT osm_id, name, brand, street, postcode, town, nearby, country, lat, lon
         FROM stations
         WHERE lat BETWEEN $1 AND $2 AND lon BETWEEN $3 AND $4
         ORDER BY (lat - $5)::bigint * (lat - $5)
             + (lon - $6) * $7::bigint / 10000 * ((lon - $6) * $7::bigint / 10000), osm_id
         LIMIT $8",
        area.south,
        area.north,
        area.west,
        area.east,
        middle.lat,
        middle.lon,
        middle.narrow,
        limit,
    )
    .fetch_all(executor)
    .await
}

/// The stations with words that begin like all of `words` (a `tsquery`), the nearest first.
pub async fn search_stations(
    executor: impl PgExecutor<'_>,
    words: &str,
    near: Option<Near>,
    limit: i64,
) -> Result<Vec<MapStation>, sqlx::Error> {
    sqlx::query_as!(
        MapStation,
        "SELECT osm_id, name, brand, street, postcode, town, nearby, country, lat, lon
         FROM stations
         WHERE array_to_tsvector(string_to_array(search, ' ')) @@ $1::text::tsquery
         ORDER BY (lat - $2)::bigint * (lat - $2)
             + (lon - $3) * $4::bigint / 10000 * ((lon - $3) * $4::bigint / 10000), name, osm_id
         LIMIT $5",
        words,
        near.map(|near| near.lat),
        near.map(|near| near.lon),
        near.map(|near| near.narrow),
        limit,
    )
    .fetch_all(executor)
    .await
}

/// A city, town or village.
#[derive(Debug, Clone)]
pub struct Place {
    /// 1 city, 2 town, 3 village.
    pub kind: i16,
    pub name: String,
    pub country: String,
    pub lat: i32,
    pub lon: i32,
}

/// The places with words that begin like all of `words`: those with `phrase` as whole words
/// first, then the larger ones.
pub async fn search_places(
    executor: impl PgExecutor<'_>,
    words: &str,
    phrase: &str,
    limit: i64,
) -> Result<Vec<Place>, sqlx::Error> {
    sqlx::query_as!(
        Place,
        "SELECT kind, name, country, lat, lon
         FROM places
         WHERE array_to_tsvector(string_to_array(search, ' ')) @@ $1::text::tsquery
         ORDER BY strpos(' ' || search || ' ', ' ' || $2::text || ' ') = 0, kind,
                  population DESC NULLS LAST, name, osm_id
         LIMIT $3",
        words,
        phrase,
        limit,
    )
    .fetch_all(executor)
    .await
}
