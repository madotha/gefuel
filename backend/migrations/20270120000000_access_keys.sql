-- 0.25.0: keys with which another program reads from Gefuel, and the switch for the whole instance.
-- Forward only. A released migration is never edited. Expand only: release 0.24.1 does not know the table and the
-- columns; it leaves them as they are, and its clean-up of the inbox takes the two new kinds of entries.

CREATE TABLE access_keys (
    id            uuid        PRIMARY KEY DEFAULT uuidv7(),
    user_id       uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name          text        NOT NULL CHECK (char_length(name) BETWEEN 1 AND 60),
    -- widget: the numbers for a dashboard; read: everything its person sees of their vehicles.
    kind          text        NOT NULL CHECK (kind IN ('widget', 'read')),
    -- NULL: all vehicles of the person.
    vehicle_id    uuid        REFERENCES vehicles (id) ON DELETE CASCADE,
    -- The widget also names what is due next.
    show_due      boolean     NOT NULL DEFAULT false,
    -- The beginning of the key, to recognise it in the list.
    prefix        text        NOT NULL CHECK (char_length(prefix) = 8),
    -- SHA-256 of the whole key, which is stored nowhere.
    token_hash    bytea       NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    valid_days    integer     NOT NULL CHECK (valid_days BETWEEN 1 AND 365),
    created_at    timestamptz NOT NULL DEFAULT now(),
    expires_at    timestamptz NOT NULL,
    last_used_at  timestamptz,
    -- What the inbox has said about its end: 0 nothing, 1 that it is near, 2 that it is over.
    told          smallint    NOT NULL DEFAULT 0 CHECK (told BETWEEN 0 AND 2),

    CONSTRAINT access_keys_widget CHECK (
        CASE kind WHEN 'widget' THEN vehicle_id IS NOT NULL ELSE NOT show_due END)
);
CREATE INDEX access_keys_user_idx ON access_keys (user_id);
CREATE INDEX access_keys_vehicle_idx ON access_keys (vehicle_id) WHERE vehicle_id IS NOT NULL;

ALTER TABLE instance_settings
    ADD COLUMN access_keys_enabled boolean NOT NULL DEFAULT true;

-- The entry goes with its key.
ALTER TABLE inbox_entries ADD COLUMN key_id uuid REFERENCES access_keys (id) ON DELETE CASCADE;
CREATE INDEX inbox_entries_key_idx ON inbox_entries (key_id) WHERE key_id IS NOT NULL;
ALTER TABLE inbox_entries DROP CONSTRAINT inbox_entries_kind_check;
ALTER TABLE inbox_entries ADD CONSTRAINT inbox_entries_kind_check CHECK (kind IN (
    'plan_due', 'cost_logged', 'access_granted', 'access_changed', 'access_removed', 'ownership_received',
    'member_joined', 'member_left', 'channel_stopped', 'channel_added', 'vehicle_archived',
    'vehicle_reactivated', 'key_expiring', 'key_expired'));

-- What the inbox reads from now on. inbox_visible stays as it is, because release 0.24.1 counts what is in it
-- and would show a number on the bell for an entry it cannot list.
CREATE VIEW inbox_shown AS
    SELECT id, user_id, kind, vehicle_id, plan_id, cost_id, subject, due_date, due_km, stage, actor_id, role,
           vehicle_name, version, created_at, updated_at, read_at, resolved_at, device_name, channel,
           NULL::uuid AS key_id
    FROM inbox_visible
    UNION ALL
    SELECT id, user_id, kind, vehicle_id, plan_id, cost_id, subject, due_date, due_km, stage, actor_id, role,
           vehicle_name, version, created_at, updated_at, read_at, resolved_at, device_name, channel, key_id
    FROM inbox_entries
    WHERE kind IN ('key_expiring', 'key_expired');
