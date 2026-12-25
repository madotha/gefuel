-- 0.8.0: the fuel stations and place names of OpenStreetMap.
-- Forward only. A released migration is never edited. Expand only: release 0.7.3 does not know
-- these tables. They hold public data and nothing of a user, and nothing refers to them: a stop keeps
-- its own copy of a station's name and place next to its OSM ID.

-- What the app loaded last; empty until then.
CREATE TABLE station_data (
    -- At most one row.
    id        boolean     PRIMARY KEY DEFAULT true CHECK (id),
    -- The date of the data, from the file.
    version   date        NOT NULL,
    stations  integer     NOT NULL,
    places    integer     NOT NULL,
    loaded_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE stations (
    -- As OpenStreetMap writes it: node/1, way/1, relation/1.
    osm_id   text    PRIMARY KEY,
    name     text,
    brand    text,
    street   text,
    postcode text,
    town     text,
    -- The nearest place, only when the town is not known.
    nearby   text,
    country  text    NOT NULL,
    -- Millionths of a degree.
    lat      integer NOT NULL,
    lon      integer NOT NULL,
    -- The words to search by: without accents, in small letters, one space between them.
    search   text    NOT NULL
);
CREATE INDEX stations_place ON stations (lat, lon);
CREATE INDEX stations_search ON stations USING gin (array_to_tsvector(string_to_array(search, ' ')));

CREATE TABLE places (
    osm_id     text     PRIMARY KEY,
    -- 1 city, 2 town, 3 village.
    kind       smallint NOT NULL,
    name       text     NOT NULL,
    country    text     NOT NULL,
    lat        integer  NOT NULL,
    lon        integer  NOT NULL,
    population integer,
    -- As for stations, the name in other languages included.
    search     text     NOT NULL
);
CREATE INDEX places_search ON places USING gin (array_to_tsvector(string_to_array(search, ' ')));
