-- 0.13.0: push messages. Forward only. A released migration is never edited. Expand only: release 0.12.0
-- does not know these tables and columns and works on without them. It counts an entry "channel_stopped"
-- on the bell without listing it, until its daily clean-up removes it.

ALTER TABLE instance_settings
    -- Off: nobody can switch push messages on for a device, and none are sent.
    ADD COLUMN push_enabled boolean NOT NULL DEFAULT true;

ALTER TABLE users
    -- What a message on a lock screen says: only that something is due, or what.
    ADD COLUMN notify_detail text NOT NULL DEFAULT 'hint' CHECK (notify_detail IN ('hint', 'detail'));

-- A browser or installed app that gets push messages.
CREATE TABLE push_devices (
    id               uuid           PRIMARY KEY DEFAULT uuidv7(),
    user_id          uuid           NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- The sign-in it was switched on or last confirmed with: it ends with that session, however that is
    -- ended, also by the previous release. NULL: the session ran out or was replaced by another one of the
    -- same person (the app's code takes the device off it before); the device stays.
    session_id       uuid           REFERENCES sessions (id) ON DELETE CASCADE,
    -- SHA-256 of the address at the push service: one browser is one row, whoever is signed in.
    endpoint_hash    bytea          NOT NULL UNIQUE CHECK (octet_length(endpoint_hash) = 32),
    -- The address and the keys of the browser, encrypted with SECRET_KEY: whoever knows them could send.
    sealed           bytea          NOT NULL,
    -- As for sessions: shortened by the app.
    user_agent       text           CHECK (char_length(user_agent) <= 200),
    -- Of the app on that device.
    language         text           NOT NULL CHECK (char_length(language) BETWEEN 2 AND 10),
    created_at       timestamptz    NOT NULL DEFAULT now(),
    last_sent_at     timestamptz,
    -- Failed attempts since the last message that went out; the wait gets longer with them.
    attempts         integer        NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    -- Of these, the ones the push service refused. After a few the device is paused.
    refusals         integer        NOT NULL DEFAULT 0 CHECK (refusals >= 0),
    -- Not before; also set while a message is on its way, so nobody else sends it.
    next_attempt_at  timestamptz,
    paused_at        timestamptz
);
CREATE INDEX push_devices_user_idx ON push_devices (user_id);
CREATE INDEX push_devices_session_idx ON push_devices (session_id) WHERE session_id IS NOT NULL;

-- What a device has not been told yet. Written together with the entry of the inbox; IDs only: the message
-- is made when it is sent, with the rights of that moment. Rows go when it was sent, or after two days.
CREATE TABLE push_outbox (
    device_id        uuid           NOT NULL REFERENCES push_devices (id) ON DELETE CASCADE,
    entry_id         uuid           NOT NULL REFERENCES inbox_entries (id) ON DELETE CASCADE,
    created_at       timestamptz    NOT NULL,
    PRIMARY KEY (device_id, entry_id)
);
CREATE INDEX push_outbox_entry_idx ON push_outbox (entry_id);
CREATE INDEX push_outbox_created_idx ON push_outbox (created_at);

-- A new kind of entry: push messages to a device have ended by themselves.
ALTER TABLE inbox_entries ADD COLUMN device_name text CHECK (char_length(device_name) <= 200);
ALTER TABLE inbox_entries DROP CONSTRAINT inbox_entries_kind_check;
ALTER TABLE inbox_entries ADD CONSTRAINT inbox_entries_kind_check CHECK (kind IN (
    'plan_due', 'cost_logged', 'access_granted', 'access_changed', 'access_removed', 'ownership_received',
    'member_joined', 'member_left', 'channel_stopped'));

CREATE OR REPLACE VIEW inbox_readable AS
    SELECT e.id, e.user_id, e.kind, e.vehicle_id, e.plan_id, e.cost_id, e.subject, e.due_date, e.due_km,
           e.stage, e.actor_id, e.role, e.vehicle_name, e.version, e.created_at, e.updated_at, e.read_at,
           e.resolved_at, e.device_name
    FROM inbox_entries e
    WHERE CASE
        WHEN e.kind IN ('access_removed', 'channel_stopped') THEN true
        WHEN e.kind = 'plan_due' THEN EXISTS (
            SELECT 1 FROM plan_access a JOIN plans p ON p.id = a.plan_id
            WHERE a.plan_id = e.plan_id AND a.user_id = e.user_id AND p.deleted_at IS NULL)
        WHEN e.kind = 'cost_logged' THEN
            EXISTS (SELECT 1 FROM plan_access a WHERE a.plan_id = e.plan_id AND a.user_id = e.user_id)
            AND EXISTS (SELECT 1 FROM costs c WHERE c.id = e.cost_id AND c.deleted_at IS NULL)
        WHEN e.kind IN ('member_joined', 'member_left') THEN EXISTS (
            SELECT 1 FROM vehicle_access a
            WHERE a.vehicle_id = e.vehicle_id AND a.user_id = e.user_id AND a.role = 'owner')
        WHEN e.kind IN ('access_granted', 'access_changed', 'ownership_received') THEN EXISTS (
            SELECT 1 FROM vehicle_access a
            WHERE a.vehicle_id = e.vehicle_id AND a.user_id = e.user_id)
        ELSE false
    END;
