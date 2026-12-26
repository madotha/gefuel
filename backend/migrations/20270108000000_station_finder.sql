-- 0.11.0: the page for finding fuel stations can be switched on for the instance.
-- Forward only. A released migration is never edited. Expand only: release 0.10.0 does not know
-- this column and works on without it.

ALTER TABLE instance_settings
    -- Off by default: the page asks for the device's location, and an admin decides about that.
    ADD COLUMN station_finder boolean NOT NULL DEFAULT false;
