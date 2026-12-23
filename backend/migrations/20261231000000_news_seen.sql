-- 0.6.0: "What's new" is shown once per person after an update.
-- Forward only. A released migration is never edited. Expand only: release 0.5.0 does not know
-- this column and works on without it (accounts it creates have NULL).

ALTER TABLE users
    -- The newest release whose list of changes the person has closed ("0.6.0"); NULL: none yet.
    ADD COLUMN news_seen text CHECK (news_seen ~ '^[0-9]{1,5}\.[0-9]{1,5}\.[0-9]{1,5}$');
