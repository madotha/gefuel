-- M1: vehicles, their plates and members; the default vehicle of a user.
-- Forward only. A released migration is never edited.

-- A vehicle has exactly one owner (owner_id). Units are km and litres (architecture, section 4);
-- distance_unit and volume_unit join when other units come.
-- Soft delete: deleted_at; a job purges deleted vehicles after 30 days (M1 step 13).
CREATE TABLE vehicles (
    id                    uuid          PRIMARY KEY DEFAULT uuidv7(),
    -- A user who owns vehicles cannot be deleted until the vehicles are transferred or purged.
    owner_id              uuid          NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    name                  text          NOT NULL CHECK (char_length(name) BETWEEN 1 AND 100),
    -- Chooses the icon, nothing else.
    vehicle_type          text          NOT NULL DEFAULT 'car'
                                        CHECK (vehicle_type IN ('car', 'motorbike', 'moped', 'van', 'other')),
    fuel_type             text          NOT NULL
                                        CHECK (fuel_type IN ('petrol', 'diesel', 'lpg', 'cng', 'other')),
    -- The name of another fuel as typed ("E85").
    fuel_type_other       text          CHECK (char_length(fuel_type_other) BETWEEN 1 AND 50),
    tank_capacity_l       numeric(6, 2) CHECK (tank_capacity_l > 0 AND tank_capacity_l <= 1000),
    -- ISO 4217; changeable only while the vehicle has no fuel stops (checked by the app).
    currency              char(3)       NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    purchase_date         date          CHECK (purchase_date >= DATE '1886-01-01'),
    purchase_odometer_km  numeric(8, 1) CHECK (purchase_odometer_km >= 0),
    -- Optimistic locking: an update sends the version it read.
    version               integer       NOT NULL DEFAULT 1 CHECK (version >= 1),
    deleted_at            timestamptz,
    created_at            timestamptz   NOT NULL DEFAULT now(),
    updated_at            timestamptz   NOT NULL DEFAULT now(),
    CONSTRAINT vehicles_fuel_type_other_only_other
        CHECK (fuel_type_other IS NULL OR fuel_type = 'other')
);
CREATE INDEX vehicles_owner_idx ON vehicles (owner_id);
CREATE INDEX vehicles_deleted_at_idx ON vehicles (deleted_at) WHERE deleted_at IS NOT NULL;
CREATE TRIGGER vehicles_updated_at BEFORE UPDATE ON vehicles
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Several plates per vehicle (swapped or seasonal plates), shown in `position` order.
-- Stored trimmed, inner spaces collapsed and in capitals, so the same plate typed
-- twice is one plate.
CREATE TABLE vehicle_plates (
    id          uuid        PRIMARY KEY DEFAULT uuidv7(),
    vehicle_id      uuid        NOT NULL REFERENCES vehicles (id) ON DELETE CASCADE,
    plate       text        NOT NULL CHECK (char_length(plate) BETWEEN 1 AND 20),
    note        text        CHECK (char_length(note) BETWEEN 1 AND 100),
    position    smallint    NOT NULL CHECK (position BETWEEN 0 AND 99),
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    UNIQUE (vehicle_id, plate)
);
CREATE TRIGGER vehicle_plates_updated_at BEFORE UPDATE ON vehicle_plates
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Users a vehicle is shared with. The owner is never in this table (triggers below).
CREATE TABLE vehicle_members (
    vehicle_id      uuid        NOT NULL REFERENCES vehicles (id) ON DELETE CASCADE,
    user_id     uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    role        text        NOT NULL CHECK (role IN ('member', 'read_only')),
    invited_by  uuid        REFERENCES users (id) ON DELETE SET NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (vehicle_id, user_id)
);
CREATE INDEX vehicle_members_user_idx ON vehicle_members (user_id);
CREATE TRIGGER vehicle_members_updated_at BEFORE UPDATE ON vehicle_members
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE FUNCTION vehicle_members_not_owner() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM vehicles WHERE id = NEW.vehicle_id AND owner_id = NEW.user_id) THEN
        RAISE EXCEPTION 'the owner of a vehicle is not one of its members'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER vehicle_members_not_owner BEFORE INSERT OR UPDATE OF vehicle_id, user_id ON vehicle_members
    FOR EACH ROW EXECUTE FUNCTION vehicle_members_not_owner();

-- A transfer of ownership removes the new owner's membership first.
CREATE FUNCTION vehicles_owner_not_member() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM vehicle_members WHERE vehicle_id = NEW.id AND user_id = NEW.owner_id) THEN
        RAISE EXCEPTION 'the owner of a vehicle is not one of its members'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER vehicles_owner_not_member BEFORE UPDATE OF owner_id ON vehicles
    FOR EACH ROW EXECUTE FUNCTION vehicles_owner_not_member();

-- Who may see which vehicle, with which role: the one definition of access in the database.
-- Deleted vehicles are seen by nobody. The app reads roles only through this view.
CREATE VIEW vehicle_access AS
    SELECT c.id AS vehicle_id, c.owner_id AS user_id, 'owner'::text AS role
    FROM vehicles c WHERE c.deleted_at IS NULL
    UNION ALL
    SELECT m.vehicle_id, m.user_id, m.role
    FROM vehicle_members m JOIN vehicles c ON c.id = m.vehicle_id
    WHERE c.deleted_at IS NULL;

-- The default vehicle (users.default_vehicle_id) is any vehicle the user can see. The rule, kept by
-- the triggers below whenever a vehicle is created, deleted, restored or changes owner, and
-- whenever a membership starts or ends:
--   - a default the user can still see stays;
--   - otherwise the default becomes the user's only visible vehicle if there is exactly one,
--     else none (null; the app then asks, or shows the empty state).
-- A user may have no vehicle at all.
CREATE FUNCTION settle_default_vehicle(target uuid) RETURNS void
LANGUAGE plpgsql AS $$
DECLARE
    current_default uuid;
    visible uuid[];
    only_vehicle uuid;
BEGIN
    SELECT default_vehicle_id INTO current_default FROM users WHERE id = target;
    IF NOT FOUND THEN
        RETURN;
    END IF;
    IF current_default IS NOT NULL AND EXISTS (
        SELECT 1 FROM vehicle_access WHERE vehicle_id = current_default AND user_id = target
    ) THEN
        RETURN;
    END IF;
    SELECT array_agg(v.vehicle_id) INTO visible
    FROM (SELECT vehicle_id FROM vehicle_access WHERE user_id = target LIMIT 2) v;
    IF cardinality(visible) = 1 THEN
        only_vehicle := visible[1];
    END IF;
    IF only_vehicle IS DISTINCT FROM current_default THEN
        UPDATE users SET default_vehicle_id = only_vehicle WHERE id = target;
    END IF;
END;
$$;

CREATE FUNCTION vehicles_settle_default_vehicles() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    PERFORM settle_default_vehicle(NEW.owner_id);
    IF TG_OP = 'UPDATE' THEN
        IF OLD.owner_id <> NEW.owner_id THEN
            PERFORM settle_default_vehicle(OLD.owner_id);
        END IF;
        PERFORM settle_default_vehicle(affected.user_id)
        FROM (SELECT m.user_id FROM vehicle_members m WHERE m.vehicle_id = NEW.id
              UNION
              SELECT u.id FROM users u WHERE u.default_vehicle_id = NEW.id) affected;
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER vehicles_settle_default_vehicles AFTER INSERT OR UPDATE OF owner_id, deleted_at ON vehicles
    FOR EACH ROW EXECUTE FUNCTION vehicles_settle_default_vehicles();

CREATE FUNCTION vehicle_members_settle_default_vehicles() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP IN ('UPDATE', 'DELETE') THEN
        PERFORM settle_default_vehicle(OLD.user_id);
    END IF;
    IF TG_OP IN ('INSERT', 'UPDATE') THEN
        PERFORM settle_default_vehicle(NEW.user_id);
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER vehicle_members_settle_default_vehicles
    AFTER INSERT OR UPDATE OF vehicle_id, user_id OR DELETE ON vehicle_members
    FOR EACH ROW EXECUTE FUNCTION vehicle_members_settle_default_vehicles();

-- What the released tables get. Expand only: release 0.1.3 must still start and work on this
-- schema, so nothing it knows is renamed, dropped or tightened. Up to 0.1.3 the schema said
-- "car": users.default_car_id, invitations.car_id and the invitation kind 'car' stay as unused
-- leftovers (0.1.3 never wrote them) until 0.3.0 at the earliest.
ALTER TABLE users ADD COLUMN default_vehicle_id uuid;
ALTER TABLE invitations ADD COLUMN vehicle_id uuid;
COMMENT ON COLUMN users.default_car_id IS 'Unused leftover of 0.1.x: see default_vehicle_id';
COMMENT ON COLUMN invitations.car_id IS 'Unused leftover of 0.1.x: see vehicle_id';

-- A purged vehicle is nobody's default any more; its invitations go with it.
ALTER TABLE users ADD CONSTRAINT users_default_vehicle_id_fkey
    FOREIGN KEY (default_vehicle_id) REFERENCES vehicles (id) ON DELETE SET NULL;
ALTER TABLE invitations ADD CONSTRAINT invitations_vehicle_id_fkey
    FOREIGN KEY (vehicle_id) REFERENCES vehicles (id) ON DELETE CASCADE;
CREATE INDEX users_default_vehicle_id_idx ON users (default_vehicle_id) WHERE default_vehicle_id IS NOT NULL;
CREATE INDEX invitations_vehicle_id_idx ON invitations (vehicle_id) WHERE vehicle_id IS NOT NULL;

-- An invitation to a vehicle names the vehicle and a role; no other kind names a vehicle.
ALTER TABLE invitations DROP CONSTRAINT invitations_kind_check;
ALTER TABLE invitations ADD CONSTRAINT invitations_kind_check CHECK (kind IN ('instance', 'car', 'vehicle'));
ALTER TABLE invitations ADD CONSTRAINT invitations_vehicle_check
    CHECK ((kind = 'vehicle') = (vehicle_id IS NOT NULL) AND (kind <> 'vehicle' OR role IS NOT NULL));

-- updated_at follows changes to the account: the list of its columns, with the new one.
DROP TRIGGER users_updated_at ON users;
CREATE TRIGGER users_updated_at BEFORE UPDATE OF
    username, display_name, email, password_hash, must_change_password, is_admin, language,
    color_mode, default_currency, default_car_id, default_vehicle_id, password_changed_at,
    disabled_at, initial_password_generated_at
    ON users FOR EACH ROW EXECUTE FUNCTION set_updated_at();
