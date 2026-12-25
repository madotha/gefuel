-- 0.9.0: imports from spreadsheets, and the tank that was full at purchase.
-- Forward only. A released migration is never edited. Expand only: release 0.8.x does not know these
-- tables and columns. It keeps logging, changing and deleting stops and vehicles of an import, and its
-- purge takes them for good, because every reference below gives way.

-- One import by one user: what "undo" and a repeated request need. Counts only: neither the file's
-- name nor a text of it is kept.
CREATE TABLE imports (
    -- UUIDv7, made by the client: the same ID again is the same import.
    id          uuid        PRIMARY KEY CHECK (uuid_extract_version(id) = 7),
    -- NULL: the account is gone; the owner of a vehicle can still undo their part.
    user_id     uuid        REFERENCES users (id) ON DELETE SET NULL,
    file_kind   text        NOT NULL CHECK (file_kind IN ('csv', 'xlsx', 'ods')),
    created_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX imports_user_idx ON imports (user_id, created_at) WHERE user_id IS NOT NULL;

-- Its part on each vehicle, which goes for good with the vehicle.
CREATE TABLE import_vehicles (
    import_id   uuid        NOT NULL REFERENCES imports (id) ON DELETE CASCADE,
    vehicle_id  uuid        NOT NULL REFERENCES vehicles (id) ON DELETE CASCADE,
    -- In the order of the request.
    position    smallint    NOT NULL CHECK (position >= 0),
    -- How many stops were stored; how many are left is counted from them.
    fuel_stops  integer     NOT NULL CHECK (fuel_stops > 0),
    undone_at   timestamptz,
    PRIMARY KEY (import_id, vehicle_id)
);
CREATE INDEX import_vehicles_vehicle_idx ON import_vehicles (vehicle_id);

ALTER TABLE fuel_stops
    -- NULL: typed by someone.
    ADD COLUMN import_id uuid REFERENCES imports (id) ON DELETE SET NULL;
CREATE INDEX fuel_stops_import_idx ON fuel_stops (import_id) WHERE import_id IS NOT NULL;

ALTER TABLE vehicles
    -- The import that created the vehicle.
    ADD COLUMN import_id uuid REFERENCES imports (id) ON DELETE SET NULL,
    -- With purchase_odometer_km a measuring point before the first stop; without it no effect.
    ADD COLUMN purchase_full_tank boolean NOT NULL DEFAULT false;
CREATE INDEX vehicles_import_idx ON vehicles (import_id) WHERE import_id IS NOT NULL;
