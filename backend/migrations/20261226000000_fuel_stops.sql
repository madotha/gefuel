-- M1: fuel stops.
-- Forward only. A released migration is never edited.
--
-- The table exchange_rates (ECB rates) is not here: nothing reads or writes it before the
-- job that fills it (M1 step 13), and fuel_stops does not refer to it (a stop keeps a copy
-- of its rate and the rate's date), so it can be added then without touching this table.

-- Tags are 1 to 30 characters, without surrounding spaces, no empty or NULL entry, at most
-- 10. The app also removes duplicates (ignoring case). Only built-in functions, so a dump restores.
CREATE FUNCTION fuel_stop_tags_valid(tags text[]) RETURNS boolean
LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE AS $$
    SELECT cardinality(tags) <= 10
       AND COALESCE(array_ndims(tags), 1) = 1
       AND NOT EXISTS (SELECT 1 FROM unnest(tags) AS t(tag)
                       WHERE t.tag IS NULL OR char_length(t.tag) NOT BETWEEN 1 AND 30
                          OR t.tag <> btrim(t.tag));
$$;

-- One fuel stop of a vehicle. Litres and km; money in `currency`, `paid_total_vehicle` in the vehicle's
-- currency (which cannot change while the vehicle has rows here, deleted ones included).
-- Every write locks the vehicle's row first: the currency lock and the odometer order depend on
-- more than one row and are checked by the app under that lock.
-- Soft delete: deleted_at; a job purges deleted stops after 30 days (M1 step 13).
CREATE TABLE fuel_stops (
    -- UUIDv7, made by the client (idempotent create) or the server.
    id                  uuid           PRIMARY KEY DEFAULT uuidv7()
                                       CHECK (uuid_extract_version(id) = 7),
    vehicle_id              uuid           NOT NULL REFERENCES vehicles (id) ON DELETE CASCADE,
    -- SHA-256 of the checked create request: the same ID with the same hash is a repeat,
    -- also after the stop was edited. NULL: not created through the API (imports).
    create_hash         bytea          CHECK (octet_length(create_hash) = 32),

    -- The instant, and the date and offset as entered ("Monday's stop" stays on Monday).
    -- "Not more than a day in the future" is checked by the app (it depends on the clock).
    occurred_at         timestamptz    NOT NULL,
    local_date          date           NOT NULL CHECK (local_date >= DATE '1886-01-01'),
    utc_offset_minutes  smallint       NOT NULL CHECK (utc_offset_minutes BETWEEN -720 AND 840),

    -- NULL only when the user marked it unknown.
    odometer_km         numeric(8, 1)  CHECK (odometer_km >= 0),
    is_full             boolean        NOT NULL DEFAULT true,
    missed_previous     boolean        NOT NULL DEFAULT false,

    volume_l            numeric(7, 3)  NOT NULL CHECK (volume_l > 0),
    -- Which price was typed; the other one is derived.
    price_entry         text           NOT NULL CHECK (price_entry IN ('total', 'unit')),
    pump_total          numeric(12, 3) NOT NULL CHECK (pump_total > 0),
    pump_price_per_l    numeric(9, 3)  NOT NULL CHECK (pump_price_per_l > 0),
    coupon_per_l        numeric(7, 4)  CHECK (coupon_per_l > 0),
    paid_entry          text           NOT NULL DEFAULT 'calculated'
                                       CHECK (paid_entry IN ('calculated', 'typed')),
    paid_total          numeric(12, 3) NOT NULL CHECK (paid_total > 0),
    currency            char(3)        NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),

    -- Units of the vehicle's currency per 1 unit of `currency`, fixed when the stop is saved.
    fx_rate             numeric(18, 8) NOT NULL CHECK (fx_rate > 0),
    fx_source           text           NOT NULL CHECK (fx_source IN ('same', 'ecb', 'manual')),
    -- Publication date of the ECB rate. Not compared with local_date: an edit that moves the
    -- stop keeps its rate.
    fx_rate_date        date,
    paid_total_vehicle      numeric(12, 3) NOT NULL CHECK (paid_total_vehicle > 0),

    -- Only when it differs from the vehicle's.
    fuel_type           text           CHECK (fuel_type IN ('petrol', 'diesel', 'lpg', 'cng', 'other')),
    -- The name of another fuel as typed ("E85").
    fuel_type_other     text           CHECK (char_length(fuel_type_other) BETWEEN 1 AND 50),
    station_name        text           CHECK (char_length(station_name) BETWEEN 1 AND 100),
    station_lat         numeric(9, 6)  CHECK (station_lat BETWEEN -90 AND 90),
    station_lon         numeric(9, 6)  CHECK (station_lon BETWEEN -180 AND 180),
    -- Filled from M3 on (station search).
    station_osm_id      text           CHECK (char_length(station_osm_id) BETWEEN 1 AND 64),
    tags                text[]         NOT NULL DEFAULT '{}'
                                       CONSTRAINT fuel_stops_tags_check CHECK (fuel_stop_tags_valid(tags)),
    note                text           CHECK (char_length(note) BETWEEN 1 AND 1000),

    created_by          uuid           REFERENCES users (id) ON DELETE SET NULL,
    updated_by          uuid           REFERENCES users (id) ON DELETE SET NULL,
    -- Optimistic locking: an update sends the version it read.
    version             integer        NOT NULL DEFAULT 1 CHECK (version >= 1),
    deleted_at          timestamptz,
    created_at          timestamptz    NOT NULL DEFAULT now(),
    updated_at          timestamptz    NOT NULL DEFAULT now(),

    CONSTRAINT fuel_stops_local_date_matches CHECK (
        local_date = ((occurred_at AT TIME ZONE 'UTC')
                      + make_interval(mins => utc_offset_minutes::integer))::date),
    CONSTRAINT fuel_stops_paid_at_most_total CHECK (paid_total <= pump_total),
    CONSTRAINT fuel_stops_paid_without_coupon CHECK (
        paid_entry = 'typed' OR coupon_per_l IS NOT NULL OR paid_total = pump_total),
    CONSTRAINT fuel_stops_same_currency_rate CHECK (fx_source <> 'same' OR fx_rate = 1),
    CONSTRAINT fuel_stops_rate_date_only_ecb CHECK ((fx_source = 'ecb') = (fx_rate_date IS NOT NULL)),
    -- IS NOT DISTINCT FROM: without a fuel type of its own (NULL) a stop has no name for it either.
    CONSTRAINT fuel_stops_fuel_type_other_only_other CHECK (
        fuel_type_other IS NULL OR fuel_type IS NOT DISTINCT FROM 'other'),
    CONSTRAINT fuel_stops_pin_complete CHECK ((station_lat IS NULL) = (station_lon IS NULL))
);
CREATE INDEX fuel_stops_vehicle_time_idx ON fuel_stops (vehicle_id, occurred_at) WHERE deleted_at IS NULL;
-- Every row of a vehicle, deleted ones included (currency lock, purge of a vehicle).
CREATE INDEX fuel_stops_vehicle_idx ON fuel_stops (vehicle_id);
CREATE INDEX fuel_stops_deleted_at_idx ON fuel_stops (deleted_at) WHERE deleted_at IS NOT NULL;
CREATE INDEX fuel_stops_created_by_idx ON fuel_stops (created_by) WHERE created_by IS NOT NULL;
CREATE INDEX fuel_stops_updated_by_idx ON fuel_stops (updated_by) WHERE updated_by IS NOT NULL;
CREATE TRIGGER fuel_stops_updated_at BEFORE UPDATE ON fuel_stops
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();
