-- M1 step 10: how vehicles can be shared on this instance.
-- Forward only. A released migration is never edited. Expand only: release 0.2.0 does not
-- know these columns and works on without them.

ALTER TABLE instance_settings
    -- Owners pick a person from the accounts of the instance. Off by default: an instance
    -- does not show its accounts to its users before an admin wants that.
    ADD COLUMN share_from_list boolean NOT NULL DEFAULT false,
    -- Owners make a link (invitations of the kind 'vehicle'). Switching it off revokes the
    -- open ones (done by the app).
    ADD COLUMN share_by_link   boolean NOT NULL DEFAULT true;

-- How names are compared when a person is searched: without accents (decomposed, combining
-- marks removed), ignoring case, runs of spaces as one. "Zoë  Müller" is found by "zoe mu".
CREATE FUNCTION name_search_key(name text) RETURNS text
LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
RETURN lower(regexp_replace(
    regexp_replace(normalize(name, NFD), '[\u0300-\u036f]', '', 'g'), '\s+', ' ', 'g'));
