-- 0.14.0: reminders by mail, Telegram and Discord. Forward only. A released migration is never edited.
-- Expand only: release 0.13.2 does not know these tables and columns and works on without them. It shows an
-- entry about a channel that ended as one about push messages. An entry "channel_added" it counts on the bell
-- without listing it, until its daily clean-up removes it.

ALTER TABLE instance_settings
    -- Off: nobody can add such a channel and nothing is sent; the channels stay.
    ADD COLUMN mail_reminders     boolean NOT NULL DEFAULT false,
    ADD COLUMN telegram_reminders boolean NOT NULL DEFAULT false,
    ADD COLUMN discord_reminders  boolean NOT NULL DEFAULT false;

-- Where a person gets their reminders besides the app and push messages: one of each kind.
CREATE TABLE notify_channels (
    -- Another address is another row: the link that ends the mails is made from the ID.
    id               uuid           PRIMARY KEY DEFAULT uuidv7(),
    user_id          uuid           NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    kind             text           NOT NULL CHECK (kind IN ('mail', 'telegram', 'discord')),
    -- The mail address, the ID of the chat or the webhook, encrypted with SECRET_KEY and bound to the person
    -- and the kind. NULL: a Telegram chat that is not known yet.
    sealed           bytea,
    -- What the person knows it by: the first name in the Telegram chat, the name of the webhook. Encrypted
    -- like the target. NULL: none is known, or the target says it (mail).
    sealed_name      bytea,
    -- Of the messages.
    language         text           NOT NULL CHECK (char_length(language) BETWEEN 2 AND 10),
    created_at       timestamptz    NOT NULL DEFAULT now(),
    -- NULL: waits for its code; nothing but the code is sent there.
    confirmed_at     timestamptz,
    -- Of the code that confirms it, never the code itself.
    code_hash        bytea          CHECK (octet_length(code_hash) = 32),
    code_expires_at  timestamptz,
    code_attempts    integer        NOT NULL DEFAULT 0 CHECK (code_attempts >= 0),
    -- As for push_devices.
    last_sent_at     timestamptz,
    attempts         integer        NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    refusals         integer        NOT NULL DEFAULT 0 CHECK (refusals >= 0),
    next_attempt_at  timestamptz,
    paused_at        timestamptz,
    UNIQUE (user_id, kind),
    -- It waits for a code, or it is confirmed.
    CHECK ((confirmed_at IS NULL) = (code_hash IS NOT NULL)),
    CHECK ((code_hash IS NULL) = (code_expires_at IS NULL)),
    CHECK (confirmed_at IS NULL OR sealed IS NOT NULL)
);
CREATE UNIQUE INDEX notify_channels_code_idx ON notify_channels (code_hash) WHERE code_hash IS NOT NULL;

-- What a channel has not been told yet, as push_outbox.
CREATE TABLE channel_outbox (
    channel_id       uuid           NOT NULL REFERENCES notify_channels (id) ON DELETE CASCADE,
    entry_id         uuid           NOT NULL REFERENCES inbox_entries (id) ON DELETE CASCADE,
    created_at       timestamptz    NOT NULL,
    PRIMARY KEY (channel_id, entry_id)
);
CREATE INDEX channel_outbox_entry_idx ON channel_outbox (entry_id);
CREATE INDEX channel_outbox_created_idx ON channel_outbox (created_at);

-- How often codes for mail addresses were sent and typed wrong in the last day. The key is a keyed hash of the
-- address or the person: it tells neither.
CREATE TABLE mail_code_limits (
    what             text           NOT NULL CHECK (what IN ('sent', 'wrong')),
    key              bytea          NOT NULL CHECK (octet_length(key) = 32),
    times            timestamptz[]  NOT NULL,
    PRIMARY KEY (what, key)
);

-- Who does a job that takes minutes, instead of a lock that would keep a transaction open for as long. Whoever
-- does not renew it in time has lost it.
CREATE TABLE job_leases (
    job              text           PRIMARY KEY,
    holder           uuid           NOT NULL,
    expires_at       timestamptz    NOT NULL
);

-- Which channel was added or has ended. NULL: push messages to the device in device_name.
ALTER TABLE inbox_entries ADD COLUMN channel text CHECK (channel IN ('mail', 'telegram', 'discord'));
-- A new kind of entry: a channel was set up for the person.
ALTER TABLE inbox_entries DROP CONSTRAINT inbox_entries_kind_check;
ALTER TABLE inbox_entries ADD CONSTRAINT inbox_entries_kind_check CHECK (kind IN (
    'plan_due', 'cost_logged', 'access_granted', 'access_changed', 'access_removed', 'ownership_received',
    'member_joined', 'member_left', 'channel_stopped', 'channel_added'));

CREATE OR REPLACE VIEW inbox_readable AS
    SELECT e.id, e.user_id, e.kind, e.vehicle_id, e.plan_id, e.cost_id, e.subject, e.due_date, e.due_km,
           e.stage, e.actor_id, e.role, e.vehicle_name, e.version, e.created_at, e.updated_at, e.read_at,
           e.resolved_at, e.device_name, e.channel
    FROM inbox_entries e
    WHERE CASE
        WHEN e.kind IN ('access_removed', 'channel_stopped', 'channel_added') THEN true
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
