-- 0.8.0: the picture behind the stations on the map.
-- Forward only. A released migration is never edited. Expand only: release 0.7.3 does not know
-- this column and works on without it.

ALTER TABLE instance_settings
    -- none: a list only. own: from the maps on this server. osm: live from OpenStreetMap, which then
    -- learns the users' addresses and the places they look at; so only when an admin wants that.
    ADD COLUMN map_picture text NOT NULL DEFAULT 'none'
        CONSTRAINT instance_settings_map_picture CHECK (map_picture IN ('none', 'own', 'osm'));
