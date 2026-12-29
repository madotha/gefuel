//! `stations`, `station_motorway`, `places` and `station_data`: OpenStreetMap's fuel stations and place names.
//! Public data; which station a vehicle knows is decided in [`crate::stations`].

use std::collections::HashMap;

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

/// What is loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Loaded {
    /// The date of the data.
    pub version: Date,
    pub stations: i32,
    /// It says which stations lie on a motorway.
    pub motorway: bool,
}

/// `None`: nothing is loaded.
pub async fn loaded(executor: impl PgExecutor<'_>) -> Result<Option<Loaded>, sqlx::Error> {
    sqlx::query_as!(
        Loaded,
        r#"SELECT version, stations,
                  motorway_version IS NOT DISTINCT FROM version AS "motorway!"
           FROM station_data"#
    )
    .fetch_optional(executor)
    .await
}

/// Copies the rows, first those of the stations, into two tables of this transaction.
pub async fn receive(
    conn: &mut PgConnection,
    rows: &mut mpsc::Receiver<(Table, Vec<u8>)>,
) -> Result<(), sqlx::Error> {
    // Not `query!`: these tables exist only in here.
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE new_stations (LIKE stations, motorway boolean) ON COMMIT DROP;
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
         INSERT INTO stations AS old (osm_id, name, brand, street, postcode, town, nearby, country, lat, lon, search)
         SELECT osm_id, name, brand, street, postcode, town, nearby, country, lat, lon, search FROM new_stations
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
    // Without a row a station is off the motorway. Not `query!`, as above.
    for statement in [
        "DELETE FROM station_motorway AS old
         WHERE NOT EXISTS (SELECT FROM new_stations AS new
                           WHERE new.osm_id = old.osm_id AND new.motorway IS NOT FALSE AND $1)",
        "INSERT INTO station_motorway AS old
         SELECT osm_id, motorway FROM new_stations WHERE motorway IS NOT FALSE AND $1
         ON CONFLICT (osm_id) DO UPDATE SET motorway = excluded.motorway
         WHERE old IS DISTINCT FROM excluded",
    ] {
        sqlx::query(statement)
            .bind(head.motorway)
            .execute(&mut *conn)
            .await?;
    }
    sqlx::raw_sql("ANALYZE station_motorway")
        .execute(&mut *conn)
        .await?;
    sqlx::query!(
        "INSERT INTO station_data (version, stations, places, motorway_version) VALUES ($1, $2, $3, $4)
         ON CONFLICT (id) DO UPDATE SET version = excluded.version, stations = excluded.stations,
                                        places = excluded.places, loaded_at = now(),
                                        motorway_version = excluded.motorway_version",
        head.version,
        i32::try_from(head.stations).unwrap_or(i32::MAX),
        i32::try_from(head.places).unwrap_or(i32::MAX),
        head.motorway.then_some(head.version),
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
    /// On or off the motorway; `None`: the map does not tell, or the loaded data has no marks.
    pub motorway: Option<bool>,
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

/// The stations in an area, those nearest to `middle` first; `motorway`: only those on it, or off it.
pub async fn in_area(
    executor: impl PgExecutor<'_>,
    area: Area,
    middle: Near,
    motorway: Option<bool>,
    limit: i64,
) -> Result<Vec<MapStation>, sqlx::Error> {
    sqlx::query_as!(
        MapStation,
        r#"SELECT osm_id, name, brand, street, postcode, town, nearby, country, lat, lon,
                  motorway AS "motorway?"
           FROM (SELECT stations.*, CASE WHEN data.id IS NULL THEN NULL
                                          WHEN mark.osm_id IS NULL THEN false
                                          ELSE mark.motorway END AS motorway
                 FROM stations
                 LEFT JOIN station_motorway AS mark ON mark.osm_id = stations.osm_id
                 LEFT JOIN station_data AS data ON data.motorway_version = data.version) AS station
           WHERE lat BETWEEN $1 AND $2 AND lon BETWEEN $3 AND $4
             AND ($9::boolean IS NULL OR motorway = $9)
           ORDER BY (lat - $5)::bigint * (lat - $5)
               + (lon - $6) * $7::bigint / 10000 * ((lon - $6) * $7::bigint / 10000), osm_id
           LIMIT $8"#,
        area.south,
        area.north,
        area.west,
        area.east,
        middle.lat,
        middle.lon,
        middle.narrow,
        limit,
        motorway,
    )
    .fetch_all(executor)
    .await
}

/// The stations with words that begin like all of `words` (a `tsquery`), the nearest first; `motorway` as above.
pub async fn search_stations(
    executor: impl PgExecutor<'_>,
    words: &str,
    near: Option<Near>,
    motorway: Option<bool>,
    limit: i64,
) -> Result<Vec<MapStation>, sqlx::Error> {
    sqlx::query_as!(
        MapStation,
        r#"SELECT osm_id, name, brand, street, postcode, town, nearby, country, lat, lon,
                  motorway AS "motorway?"
           FROM (SELECT stations.*, CASE WHEN data.id IS NULL THEN NULL
                                          WHEN mark.osm_id IS NULL THEN false
                                          ELSE mark.motorway END AS motorway
                 FROM stations
                 LEFT JOIN station_motorway AS mark ON mark.osm_id = stations.osm_id
                 LEFT JOIN station_data AS data ON data.motorway_version = data.version) AS station
           WHERE array_to_tsvector(string_to_array(search, ' ')) @@ $1::text::tsquery
             AND ($6::boolean IS NULL OR motorway = $6)
           ORDER BY (lat - $2)::bigint * (lat - $2)
               + (lon - $3) * $4::bigint / 10000 * ((lon - $3) * $4::bigint / 10000), name, osm_id
           LIMIT $5"#,
        words,
        near.map(|near| near.lat),
        near.map(|near| near.lon),
        near.map(|near| near.narrow),
        limit,
        motorway,
    )
    .fetch_all(executor)
    .await
}

/// Which of these stations of OpenStreetMap lie on the motorway, and which off it. Those of which nobody knows are left out.
pub async fn motorway(
    executor: impl PgExecutor<'_>,
    osm_ids: &[String],
) -> Result<HashMap<String, bool>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"SELECT stations.osm_id, mark.osm_id IS NOT NULL AS "motorway!"
           FROM stations
           JOIN station_data AS data ON data.motorway_version = data.version
           LEFT JOIN station_motorway AS mark ON mark.osm_id = stations.osm_id
           WHERE stations.osm_id = ANY($1) AND (mark.osm_id IS NULL OR mark.motorway)"#,
        osm_ids
    )
    .fetch_all(executor)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.osm_id, row.motorway))
        .collect())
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
