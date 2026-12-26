-- 0.12.0: plans of a vehicle (services, inspections, contracts, repeating payments), reminders and the
-- inbox. Forward only. A released migration is never edited. Expand only: release 0.11.0 does not know
-- these tables and columns and works on without them. Its purge takes a vehicle's plans along (ON DELETE
-- CASCADE). A cost that completed a plan and is deleted under 0.11.0 does not move the plan back.

-- Something that comes due. Every write locks the vehicle's row first, as for costs.
CREATE TABLE plans (
    -- UUIDv7, made by the client (idempotent create) or the server.
    id               uuid           PRIMARY KEY DEFAULT uuidv7() CHECK (uuid_extract_version(id) = 7),
    vehicle_id       uuid           NOT NULL REFERENCES vehicles (id) ON DELETE CASCADE,
    -- SHA-256 of the checked create request: the same ID with the same hash is a repeat.
    create_hash      bytea          CHECK (octet_length(create_hash) = 32),

    kind             text           NOT NULL CHECK (kind IN ('task', 'contract')),
    -- As for costs: the cost that completes the plan gets it.
    category         text           NOT NULL CHECK (category IN (
                                        'service', 'repair', 'tyres', 'part', 'inspection', 'wash',
                                        'insurance', 'tax', 'finance', 'membership',
                                        'toll', 'parking', 'fine', 'other')),
    title            text           CHECK (char_length(title) BETWEEN 1 AND 100),

    -- Both: whichever comes first. A contract may have neither.
    due_date         date           CHECK (due_date >= DATE '1886-01-01'),
    -- The day of the month that was typed: the 31st comes back after a February.
    due_day          smallint       CHECK (due_day BETWEEN 1 AND 31),
    due_km           numeric(8, 1)  CHECK (due_km >= 0),
    -- Empty: once.
    repeat_months    integer        CHECK (repeat_months BETWEEN 1 AND 240),
    repeat_km        numeric(8, 1)  CHECK (repeat_km > 0),
    -- The interval starts when it was done, or at the last due date.
    repeat_from      text           NOT NULL CHECK (repeat_from IN ('done', 'schedule')),
    -- How early to remind; empty: the person's default. For a contract: before the notice deadline.
    lead_days        integer        CHECK (lead_days BETWEEN 0 AND 366),
    lead_km          numeric(8, 1)  CHECK (lead_km >= 0),

    -- What it is expected to cost.
    amount           numeric(12, 3) CHECK (amount >= 0),
    currency         char(3)        CHECK (currency ~ '^[A-Z]{3}$'),
    -- The app writes the cost on the due date and moves the plan on.
    auto_log         boolean        NOT NULL DEFAULT false,

    -- Contracts only. The notice deadline is term_end minus notice_months, never stored.
    provider         text           CHECK (char_length(provider) BETWEEN 1 AND 100),
    contract_number  text           CHECK (char_length(contract_number) BETWEEN 1 AND 100),
    term_start       date           CHECK (term_start >= DATE '1886-01-01'),
    term_end         date           CHECK (term_end >= DATE '1886-01-01'),
    term_day         smallint       CHECK (term_day BETWEEN 1 AND 31),
    notice_months    integer        CHECK (notice_months BETWEEN 0 AND 60),
    renew_months     integer        CHECK (renew_months BETWEEN 1 AND 240),

    -- Nobody but the owner may know that the plan exists.
    owner_only       boolean        NOT NULL DEFAULT false,
    last_done_date   date,
    last_done_km     numeric(8, 1),
    -- Done and not repeating, or a contract whose term is over.
    ended_at         timestamptz,
    -- When a person last set what is due: a stage that had passed long before is not told about.
    dates_set_at     timestamptz    NOT NULL DEFAULT now(),

    created_by       uuid           REFERENCES users (id) ON DELETE SET NULL,
    updated_by       uuid           REFERENCES users (id) ON DELETE SET NULL,
    version          integer        NOT NULL DEFAULT 1 CHECK (version >= 1),
    deleted_at       timestamptz,
    created_at       timestamptz    NOT NULL DEFAULT now(),
    updated_at       timestamptz    NOT NULL DEFAULT now(),

    CONSTRAINT plans_due_day CHECK ((due_date IS NULL) = (due_day IS NULL)),
    CONSTRAINT plans_term_day CHECK ((term_end IS NULL) = (term_day IS NULL)),
    CONSTRAINT plans_amount_complete CHECK (num_nonnulls(amount, currency) IN (0, 2)),
    CONSTRAINT plans_contract_fields CHECK (kind = 'contract' OR num_nonnulls(
        provider, contract_number, term_start, term_end, notice_months, renew_months) = 0),
    CONSTRAINT plans_term_in_order CHECK (term_start <= term_end)
);
-- Every row of a vehicle, deleted ones included (limit, purge of a vehicle).
CREATE INDEX plans_vehicle_idx ON plans (vehicle_id);
CREATE INDEX plans_deleted_at_idx ON plans (deleted_at) WHERE deleted_at IS NOT NULL;
CREATE INDEX plans_created_by_idx ON plans (created_by) WHERE created_by IS NOT NULL;
CREATE INDEX plans_updated_by_idx ON plans (updated_by) WHERE updated_by IS NOT NULL;
CREATE TRIGGER plans_updated_at BEFORE UPDATE ON plans
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Who may know of a plan: the one place that decides about owner_only. Deleted plans are in it.
CREATE VIEW plan_access AS
    SELECT p.id AS plan_id, p.vehicle_id, a.user_id, a.role
    FROM plans p JOIN vehicle_access a ON a.vehicle_id = p.vehicle_id
    WHERE a.role = 'owner' OR NOT p.owner_only;

-- The cost that completed a plan, and what was due before and after, so that deleting the cost moves the
-- plan back. A table of its own, so that `costs` stays as release 0.11.0 knows it.
CREATE TABLE plan_completions (
    cost_id          uuid           PRIMARY KEY REFERENCES costs (id) ON DELETE CASCADE,
    plan_id          uuid           NOT NULL REFERENCES plans (id) ON DELETE CASCADE,
    -- Written by the app on the due date. Deleting such a cost does not move the plan back: the app would
    -- write it again.
    automatic        boolean        NOT NULL,
    -- False: the cost is deleted and the plan was moved back.
    applied          boolean        NOT NULL DEFAULT true,
    -- Before.
    due_date         date,
    due_day          smallint,
    due_km           numeric(8, 1),
    last_done_date   date,
    last_done_km     numeric(8, 1),
    -- After.
    next_date        date,
    next_km          numeric(8, 1),
    ended            boolean        NOT NULL,
    created_at       timestamptz    NOT NULL DEFAULT now()
);
CREATE INDEX plan_completions_plan_idx ON plan_completions (plan_id);
-- Whatever happens, one payment is written once.
CREATE UNIQUE INDEX plan_completions_automatic_key ON plan_completions (plan_id, due_date) WHERE automatic;

-- "Remind me later", for one person: nothing until this day, then the stage it has by then.
CREATE TABLE plan_snoozes (
    plan_id          uuid           NOT NULL REFERENCES plans (id) ON DELETE CASCADE,
    user_id          uuid           NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    until            date           NOT NULL,
    PRIMARY KEY (plan_id, user_id)
);
CREATE INDEX plan_snoozes_user_idx ON plan_snoozes (user_id);

-- Whether a person gets the reminders of a vehicle: a row only where they chose.
CREATE TABLE vehicle_notifications (
    vehicle_id       uuid           NOT NULL REFERENCES vehicles (id) ON DELETE CASCADE,
    user_id          uuid           NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    enabled          boolean        NOT NULL,
    PRIMARY KEY (vehicle_id, user_id)
);
CREATE INDEX vehicle_notifications_user_idx ON vehicle_notifications (user_id);

-- Everyone who sees a vehicle, and whether they get its reminders: without a choice the owner does.
CREATE VIEW vehicle_reminders AS
    SELECT a.vehicle_id, a.user_id, a.role, COALESCE(n.enabled, a.role = 'owner') AS enabled
    FROM vehicle_access a
    LEFT JOIN vehicle_notifications n ON n.vehicle_id = a.vehicle_id AND n.user_id = a.user_id;

-- What a person was told: one row per occurrence with the highest stage, so each stage is told once and
-- none goes back. Stays when the inbox entry is gone.
CREATE TABLE reminders_sent (
    user_id          uuid           NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    plan_id          uuid           NOT NULL REFERENCES plans (id) ON DELETE CASCADE,
    -- What is due, or the notice deadline of a contract.
    subject          text           NOT NULL CHECK (subject IN ('due', 'notice')),
    due_date         date,
    due_km           numeric(8, 1),
    -- 1 early, 2 due, 3 overdue.
    stage            smallint       NOT NULL CHECK (stage BETWEEN 1 AND 3),
    sent_at          timestamptz    NOT NULL,
    CONSTRAINT reminders_sent_key UNIQUE NULLS NOT DISTINCT (user_id, plan_id, subject, due_date, due_km)
);
CREATE INDEX reminders_sent_plan_idx ON reminders_sent (plan_id);

-- What the app said to a person. IDs, not texts: it is read through inbox_readable, with the rights of
-- that moment.
CREATE TABLE inbox_entries (
    id               uuid           PRIMARY KEY DEFAULT uuidv7(),
    user_id          uuid           NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    kind             text           NOT NULL CHECK (kind IN (
                                        'plan_due', 'cost_logged', 'access_granted', 'access_changed',
                                        'access_removed', 'ownership_received', 'member_joined',
                                        'member_left')),
    vehicle_id       uuid           REFERENCES vehicles (id) ON DELETE SET NULL,
    plan_id          uuid           REFERENCES plans (id) ON DELETE CASCADE,
    cost_id          uuid           REFERENCES costs (id) ON DELETE CASCADE,
    -- plan_due: due or notice; cost_logged: payment.
    subject          text           CHECK (subject IN ('due', 'notice', 'payment')),
    due_date         date,
    due_km           numeric(8, 1),
    stage            smallint       CHECK (stage BETWEEN 1 AND 3),
    -- Who shared, joined or left.
    actor_id         uuid           REFERENCES users (id) ON DELETE SET NULL,
    role             text           CHECK (role IN ('read_only', 'member')),
    -- Only for access_removed: what cannot be looked up any more.
    vehicle_name     text,
    -- One more whenever it says something new; "seen" names it, so nothing unseen is marked as read.
    version          integer        NOT NULL DEFAULT 1,
    created_at       timestamptz    NOT NULL,
    updated_at       timestamptz    NOT NULL,
    read_at          timestamptz,
    -- The plan was done meanwhile.
    resolved_at      timestamptz,

    CONSTRAINT inbox_entries_plan CHECK (
        (kind IN ('plan_due', 'cost_logged')) = (plan_id IS NOT NULL AND subject IS NOT NULL)),
    CONSTRAINT inbox_entries_cost CHECK ((kind = 'cost_logged') = (cost_id IS NOT NULL)),
    CONSTRAINT inbox_entries_stage CHECK ((kind = 'plan_due') = (stage IS NOT NULL)),
    CONSTRAINT inbox_entries_vehicle_name CHECK ((kind = 'access_removed') = (vehicle_name IS NOT NULL))
);
-- One entry per plan and occurrence: a later stage changes it.
CREATE UNIQUE INDEX inbox_entries_occurrence_key
    ON inbox_entries (user_id, plan_id, subject, due_date, due_km) NULLS NOT DISTINCT
    WHERE plan_id IS NOT NULL;
CREATE INDEX inbox_entries_user_idx ON inbox_entries (user_id, updated_at);
CREATE INDEX inbox_entries_vehicle_idx ON inbox_entries (vehicle_id) WHERE vehicle_id IS NOT NULL;
CREATE INDEX inbox_entries_plan_idx ON inbox_entries (plan_id) WHERE plan_id IS NOT NULL;
CREATE INDEX inbox_entries_cost_idx ON inbox_entries (cost_id) WHERE cost_id IS NOT NULL;
CREATE INDEX inbox_entries_actor_idx ON inbox_entries (actor_id) WHERE actor_id IS NOT NULL;

-- The entries their person may read now: the list and the count both use it, so they never disagree.
CREATE VIEW inbox_readable AS
    SELECT e.id, e.user_id, e.kind, e.vehicle_id, e.plan_id, e.cost_id, e.subject, e.due_date, e.due_km,
           e.stage, e.actor_id, e.role, e.vehicle_name, e.version, e.created_at, e.updated_at, e.read_at,
           e.resolved_at
    FROM inbox_entries e
    WHERE CASE
        WHEN e.kind = 'access_removed' THEN true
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

ALTER TABLE users
    -- IANA name, told by the app; the person's day and the hours of reminders. NULL: UTC.
    ADD COLUMN time_zone text CHECK (char_length(time_zone) BETWEEN 1 AND 64),
    -- How early to remind of a plan without its own lead. NULL: 30 days, 1000 km.
    ADD COLUMN lead_days integer CHECK (lead_days BETWEEN 0 AND 366),
    ADD COLUMN lead_km numeric(8, 1) CHECK (lead_km >= 0);

-- The clock on the wall in a time zone. One that this server does not know (a backup from another one)
-- counts as UTC instead of failing.
CREATE FUNCTION local_time_in(at timestamptz, zone text) RETURNS timestamp
LANGUAGE plpgsql STABLE AS $$
BEGIN
    RETURN at AT TIME ZONE COALESCE(zone, 'UTC');
EXCEPTION WHEN invalid_parameter_value THEN
    RETURN at AT TIME ZONE 'UTC';
END;
$$;
