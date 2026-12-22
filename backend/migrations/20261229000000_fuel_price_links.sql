-- M1 step 11d: the page with links to fuel price services can be switched off for the instance.
-- Forward only. A released migration is never edited. Expand only: release 0.2.0 does not
-- know this column and works on without it.

ALTER TABLE instance_settings
    -- On by default: the page only links, it fetches and sends nothing. An admin may still
    -- want it off (for instance where the links are not wanted).
    ADD COLUMN fuel_price_links boolean NOT NULL DEFAULT true;
