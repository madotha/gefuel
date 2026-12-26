-- 0.10.0: costs of a vehicle other than fuel (service, repairs, parts, insurance, tax, tolls ...).
-- Forward only. A released migration is never edited. Expand only: release 0.9.0 does not know this
-- table and these columns and works on without them. Two things it would get wrong are kept right
-- here: its purge takes a vehicle's costs along (ON DELETE CASCADE), and it cannot change the
-- currency of a vehicle that has costs (the trigger below). One thing stays: undoing an import under 0.9.0 deletes a vehicle that the
-- import created, also when it has costs since.

-- Something that was done or paid. Money in `currency`, `amount_vehicle` in the vehicle's currency.
-- Every write locks the vehicle's row first, as for fuel_stops.
CREATE TABLE costs (
    -- UUIDv7, made by the client (idempotent create) or the server.
    id                  uuid           PRIMARY KEY DEFAULT uuidv7()
                                       CHECK (uuid_extract_version(id) = 7),
    vehicle_id          uuid           NOT NULL REFERENCES vehicles (id) ON DELETE CASCADE,
    -- SHA-256 of the checked create request: the same ID with the same hash is a repeat.
    create_hash         bytea          CHECK (octet_length(create_hash) = 32),

    -- The instant, and the date and offset as entered. The form asks for the date only; the time is
    -- the time of entry.
    occurred_at         timestamptz    NOT NULL,
    local_date          date           NOT NULL CHECK (local_date >= DATE '1886-01-01'),
    utc_offset_minutes  smallint       NOT NULL CHECK (utc_offset_minutes BETWEEN -720 AND 840),

    category            text           NOT NULL CHECK (category IN (
                                           'service', 'repair', 'tyres', 'part', 'inspection', 'wash',
                                           'insurance', 'tax', 'finance', 'membership',
                                           'toll', 'parking', 'fine', 'other')),
    title               text           CHECK (char_length(title) BETWEEN 1 AND 100),
    -- Workshop, shop, insurer ...
    vendor              text           CHECK (char_length(vendor) BETWEEN 1 AND 100),

    -- NULL, with everything down to amount_vehicle: done, no amount recorded.
    amount              numeric(12, 3) CHECK (amount >= 0),
    currency            char(3)        CHECK (currency ~ '^[A-Z]{3}$'),
    -- Units of the vehicle's currency per 1 unit of `currency`, fixed when the cost is saved.
    fx_rate             numeric(18, 8) CHECK (fx_rate > 0),
    fx_source           text           CHECK (fx_source IN ('same', 'ecb', 'manual')),
    fx_rate_date        date,
    amount_vehicle      numeric(12, 3) CHECK (amount_vehicle >= 0),

    odometer_km         numeric(8, 1)  CHECK (odometer_km >= 0),
    -- What the payment covers (insurance, tax, vignette); statistics count it when it was paid.
    period_from         date           CHECK (period_from >= DATE '1886-01-01'),
    period_until        date           CHECK (period_until >= DATE '1886-01-01'),
    -- The last day, and the reading of the odometer, up to which a warranty lasts.
    warranty_until      date           CHECK (warranty_until >= DATE '1886-01-01'),
    warranty_km         numeric(8, 1)  CHECK (warranty_km >= 0),
    tags                text[]         NOT NULL DEFAULT '{}'
                                       CONSTRAINT costs_tags_check CHECK (fuel_stop_tags_valid(tags)),
    note                text           CHECK (char_length(note) BETWEEN 1 AND 1000),

    created_by          uuid           REFERENCES users (id) ON DELETE SET NULL,
    updated_by          uuid           REFERENCES users (id) ON DELETE SET NULL,
    -- Optimistic locking: an update sends the version it read.
    version             integer        NOT NULL DEFAULT 1 CHECK (version >= 1),
    deleted_at          timestamptz,
    created_at          timestamptz    NOT NULL DEFAULT now(),
    updated_at          timestamptz    NOT NULL DEFAULT now(),

    CONSTRAINT costs_local_date_matches CHECK (
        local_date = ((occurred_at AT TIME ZONE 'UTC')
                      + make_interval(mins => utc_offset_minutes::integer))::date),
    CONSTRAINT costs_amount_complete CHECK (
        num_nonnulls(amount, currency, fx_rate, fx_source, amount_vehicle) IN (0, 5)),
    CONSTRAINT costs_same_currency_rate CHECK (fx_source <> 'same' OR fx_rate = 1),
    -- IS NOT DISTINCT FROM: without an amount (NULL) there is no date of a rate either.
    CONSTRAINT costs_rate_date_only_ecb CHECK (
        (fx_source IS NOT DISTINCT FROM 'ecb') = (fx_rate_date IS NOT NULL)),
    CONSTRAINT costs_period_in_order CHECK (period_from <= period_until)
);
CREATE INDEX costs_vehicle_date_idx ON costs (vehicle_id, local_date) WHERE deleted_at IS NULL;
-- Every row of a vehicle, deleted ones included (currency lock, limit, purge of a vehicle).
CREATE INDEX costs_vehicle_idx ON costs (vehicle_id);
CREATE INDEX costs_deleted_at_idx ON costs (deleted_at) WHERE deleted_at IS NOT NULL;
CREATE INDEX costs_created_by_idx ON costs (created_by) WHERE created_by IS NOT NULL;
CREATE INDEX costs_updated_by_idx ON costs (updated_by) WHERE updated_by IS NOT NULL;
CREATE TRIGGER costs_updated_at BEFORE UPDATE ON costs
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- amount_vehicle is in the vehicle's currency, so that stays as it is while the vehicle has costs,
-- deleted ones included (they can come back). The app says so itself (409 currency_locked); this is
-- for release 0.9.0, which looks at fuel stops only.
CREATE FUNCTION vehicles_currency_fixed_by_costs() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM costs WHERE vehicle_id = NEW.id) THEN
        RAISE EXCEPTION 'the currency of a vehicle with costs is fixed'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER vehicles_currency_fixed_by_costs BEFORE UPDATE OF currency ON vehicles
    FOR EACH ROW WHEN (NEW.currency IS DISTINCT FROM OLD.currency)
    EXECUTE FUNCTION vehicles_currency_fixed_by_costs();

ALTER TABLE instance_settings
    -- Costs can be logged on this instance. Off: no new ones; those that are there stay.
    ADD COLUMN costs_enabled boolean NOT NULL DEFAULT true;

ALTER TABLE users
    -- The person logs fuel only: the app does not offer costs to them. Nothing is hidden by the API.
    ADD COLUMN costs_hidden boolean NOT NULL DEFAULT false;
