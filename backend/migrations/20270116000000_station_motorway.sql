-- 0.19.0: which fuel stations of OpenStreetMap lie on a motorway.
-- Forward only. A released migration is never edited. Expand only, and beside `stations`, not in it: release 0.18.0
-- copies its file into a table made like `stations` and would refuse to load with one more column there.

-- Public data, like `stations`. Only the stations that are not off the motorway have a row.
CREATE TABLE station_motorway (
    osm_id   text    PRIMARY KEY,
    -- NULL: the map does not tell.
    motorway boolean CHECK (motorway)
);

ALTER TABLE station_data
    -- The version the rows above belong to. Another one than `version`, or none: nothing is known about any station.
    -- Release 0.18.0 does not touch it when it loads other stations.
    ADD COLUMN motorway_version date;
