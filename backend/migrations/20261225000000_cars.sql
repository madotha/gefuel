-- M1: cars, their plates and members; the default car of a user.
-- Forward only. A released migration is never edited.

-- A car has exactly one owner (owner_id). Units are km and litres (architecture, section 4);
-- distance_unit and volume_unit join when other units come.
-- Soft delete: deleted_at; a job purges deleted cars after 30 days (M1 step 13).
CREATE TABLE cars (
    id                    uuid          PRIMARY KEY DEFAULT uuidv7(),
    -- A user who owns cars cannot be deleted until the cars are transferred or purged.
    owner_id              uuid          NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    name                  text          NOT NULL CHECK (char_length(name) BETWEEN 1 AND 100),
    fuel_type             text          NOT NULL
                                        CHECK (fuel_type IN ('petrol', 'diesel', 'lpg', 'cng', 'other')),
    tank_capacity_l       numeric(6, 2) CHECK (tank_capacity_l > 0 AND tank_capacity_l <= 1000),
    -- ISO 4217; changeable only while the car has no fuel stops (checked by the app).
    currency              char(3)       NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    purchase_date         date          CHECK (purchase_date >= DATE '1886-01-01'),
    purchase_odometer_km  numeric(8, 1) CHECK (purchase_odometer_km >= 0),
    -- Optimistic locking: an update sends the version it read.
    version               integer       NOT NULL DEFAULT 1 CHECK (version >= 1),
    deleted_at            timestamptz,
    created_at            timestamptz   NOT NULL DEFAULT now(),
    updated_at            timestamptz   NOT NULL DEFAULT now()
);
CREATE INDEX cars_owner_idx ON cars (owner_id);
CREATE INDEX cars_deleted_at_idx ON cars (deleted_at) WHERE deleted_at IS NOT NULL;
CREATE TRIGGER cars_updated_at BEFORE UPDATE ON cars
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Several plates per car (swapped or seasonal plates), shown in `position` order.
-- Stored trimmed, inner spaces collapsed and in capitals, so the same plate typed
-- twice is one plate.
CREATE TABLE car_plates (
    id          uuid        PRIMARY KEY DEFAULT uuidv7(),
    car_id      uuid        NOT NULL REFERENCES cars (id) ON DELETE CASCADE,
    plate       text        NOT NULL CHECK (char_length(plate) BETWEEN 1 AND 20),
    note        text        CHECK (char_length(note) BETWEEN 1 AND 100),
    position    smallint    NOT NULL CHECK (position BETWEEN 0 AND 99),
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    UNIQUE (car_id, plate)
);
CREATE TRIGGER car_plates_updated_at BEFORE UPDATE ON car_plates
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Users a car is shared with. The owner is never in this table (triggers below).
CREATE TABLE car_members (
    car_id      uuid        NOT NULL REFERENCES cars (id) ON DELETE CASCADE,
    user_id     uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    role        text        NOT NULL CHECK (role IN ('member', 'read_only')),
    invited_by  uuid        REFERENCES users (id) ON DELETE SET NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (car_id, user_id)
);
CREATE INDEX car_members_user_idx ON car_members (user_id);
CREATE TRIGGER car_members_updated_at BEFORE UPDATE ON car_members
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE FUNCTION car_members_not_owner() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM cars WHERE id = NEW.car_id AND owner_id = NEW.user_id) THEN
        RAISE EXCEPTION 'the owner of a car is not one of its members'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER car_members_not_owner BEFORE INSERT OR UPDATE OF car_id, user_id ON car_members
    FOR EACH ROW EXECUTE FUNCTION car_members_not_owner();

-- A transfer of ownership removes the new owner's membership first.
CREATE FUNCTION cars_owner_not_member() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM car_members WHERE car_id = NEW.id AND user_id = NEW.owner_id) THEN
        RAISE EXCEPTION 'the owner of a car is not one of its members'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER cars_owner_not_member BEFORE UPDATE OF owner_id ON cars
    FOR EACH ROW EXECUTE FUNCTION cars_owner_not_member();

-- Who may see which car, with which role: the one definition of access in the database.
-- Deleted cars are seen by nobody. The app reads roles only through this view.
CREATE VIEW car_access AS
    SELECT c.id AS car_id, c.owner_id AS user_id, 'owner'::text AS role
    FROM cars c WHERE c.deleted_at IS NULL
    UNION ALL
    SELECT m.car_id, m.user_id, m.role
    FROM car_members m JOIN cars c ON c.id = m.car_id
    WHERE c.deleted_at IS NULL;

-- The default car (users.default_car_id) is any car the user can see. The rule, kept by
-- the triggers below whenever a car is created, deleted, restored or changes owner, and
-- whenever a membership starts or ends:
--   - a default the user can still see stays;
--   - otherwise the default becomes the user's only visible car if there is exactly one,
--     else none (null; the app then asks, or shows the empty state).
-- A user may have no car at all.
CREATE FUNCTION settle_default_car(target uuid) RETURNS void
LANGUAGE plpgsql AS $$
DECLARE
    current_default uuid;
    visible uuid[];
    only_car uuid;
BEGIN
    SELECT default_car_id INTO current_default FROM users WHERE id = target;
    IF NOT FOUND THEN
        RETURN;
    END IF;
    IF current_default IS NOT NULL AND EXISTS (
        SELECT 1 FROM car_access WHERE car_id = current_default AND user_id = target
    ) THEN
        RETURN;
    END IF;
    SELECT array_agg(v.car_id) INTO visible
    FROM (SELECT car_id FROM car_access WHERE user_id = target LIMIT 2) v;
    IF cardinality(visible) = 1 THEN
        only_car := visible[1];
    END IF;
    IF only_car IS DISTINCT FROM current_default THEN
        UPDATE users SET default_car_id = only_car WHERE id = target;
    END IF;
END;
$$;

CREATE FUNCTION cars_settle_default_cars() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    PERFORM settle_default_car(NEW.owner_id);
    IF TG_OP = 'UPDATE' THEN
        IF OLD.owner_id <> NEW.owner_id THEN
            PERFORM settle_default_car(OLD.owner_id);
        END IF;
        PERFORM settle_default_car(affected.user_id)
        FROM (SELECT m.user_id FROM car_members m WHERE m.car_id = NEW.id
              UNION
              SELECT u.id FROM users u WHERE u.default_car_id = NEW.id) affected;
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER cars_settle_default_cars AFTER INSERT OR UPDATE OF owner_id, deleted_at ON cars
    FOR EACH ROW EXECUTE FUNCTION cars_settle_default_cars();

CREATE FUNCTION car_members_settle_default_cars() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP IN ('UPDATE', 'DELETE') THEN
        PERFORM settle_default_car(OLD.user_id);
    END IF;
    IF TG_OP IN ('INSERT', 'UPDATE') THEN
        PERFORM settle_default_car(NEW.user_id);
    END IF;
    RETURN NULL;
END;
$$;
CREATE TRIGGER car_members_settle_default_cars
    AFTER INSERT OR UPDATE OF car_id, user_id OR DELETE ON car_members
    FOR EACH ROW EXECUTE FUNCTION car_members_settle_default_cars();

-- The foreign keys M0 left open, added while the tables are still empty.
-- A purged car is nobody's default any more; its invitations go with it. M0 never set
-- default_car_id; any value left over would point nowhere.
UPDATE users SET default_car_id = NULL WHERE default_car_id IS NOT NULL;
ALTER TABLE users ADD CONSTRAINT users_default_car_id_fkey
    FOREIGN KEY (default_car_id) REFERENCES cars (id) ON DELETE SET NULL;
ALTER TABLE invitations ADD CONSTRAINT invitations_car_id_fkey
    FOREIGN KEY (car_id) REFERENCES cars (id) ON DELETE CASCADE;
CREATE INDEX users_default_car_id_idx ON users (default_car_id) WHERE default_car_id IS NOT NULL;
CREATE INDEX invitations_car_id_idx ON invitations (car_id) WHERE car_id IS NOT NULL;
