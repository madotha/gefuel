-- 0.6.0: the dashboard's card "Gefuel as an app" goes for good after "Not now".
-- Forward only. A released migration is never edited. Expand only: release 0.5.0 does not know
-- this column and works on without it.

ALTER TABLE users
    -- When the person said "Not now" or opened the installed app; NULL: the card may be shown.
    ADD COLUMN install_hint_closed_at timestamptz;
