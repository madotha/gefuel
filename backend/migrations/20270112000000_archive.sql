-- 0.15.0: archiving a vehicle (sold, scrapped). Forward only. A released migration is never edited.
-- Expand only: release 0.14.0 starts on this schema and works on without knowing the columns. For it an archived
-- vehicle is one in use: it lists it with the others, takes new entries and members for it, and its job writes the
-- payments of its plans, renews contracts and sends reminders; payments that a rest leaves out (plans.rest_from) it
-- enters. Nothing of the archive is lost by that: back on 0.15.0 the vehicle is archived as before, with what came to
-- it meanwhile. Three things hold under 0.14.0, too,
-- because the database does them: an archived vehicle is nobody's default vehicle, its currency stays while it has
-- a sale price, and the new entries of the inbox are neither listed nor counted.

ALTER TABLE vehicles
    -- The day it was sold or scrapped, as typed. NULL: in use, and so is everything below.
    ADD COLUMN archived_on         date          CHECK (archived_on >= DATE '1886-01-01'),
    -- When it was put into the archive: its plans rest from then on.
    ADD COLUMN archived_at         timestamptz,
    ADD COLUMN archive_reason      text          CHECK (archive_reason IN ('sold', 'scrapped', 'other')),
    ADD COLUMN archive_odometer_km numeric(8, 1) CHECK (archive_odometer_km >= 0),
    -- In the vehicle's currency.
    ADD COLUMN sale_price          numeric(12, 3) CHECK (sale_price >= 0),
    ADD CONSTRAINT vehicles_archive_complete CHECK (
        num_nonnulls(archived_on, archived_at, archive_reason) IN (0, 3)),
    ADD CONSTRAINT vehicles_archive_details CHECK (
        archived_on IS NOT NULL OR num_nonnulls(archive_odometer_km, sale_price) = 0),
    ADD CONSTRAINT vehicles_sale_price_only_sold CHECK (
        sale_price IS NULL OR archive_reason IS NOT DISTINCT FROM 'sold');

-- Whose default vehicle it was when it was archived, and what they had instead right after: taken back soon, they
-- have it again, unless they chose something else.
CREATE TABLE archived_defaults (
    vehicle_id    uuid    NOT NULL REFERENCES vehicles (id) ON DELETE CASCADE,
    user_id       uuid    NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    instead       uuid    REFERENCES vehicles (id) ON DELETE SET NULL,
    PRIMARY KEY (vehicle_id, user_id)
);
CREATE INDEX archived_defaults_user_idx ON archived_defaults (user_id);
CREATE INDEX archived_defaults_instead_idx ON archived_defaults (instead) WHERE instead IS NOT NULL;

-- A payment the app enters by itself and that was due between these days (both left out) was in the archive: it is
-- left out, also when an older one still has to be entered first.
ALTER TABLE plans
    ADD COLUMN rest_from  date,
    ADD COLUMN rest_until date,
    ADD CONSTRAINT plans_rest CHECK (num_nonnulls(rest_from, rest_until) IN (0, 2));

-- One look says the role and whether the vehicle is archived.
CREATE OR REPLACE VIEW vehicle_access AS
    SELECT c.id AS vehicle_id, c.owner_id AS user_id, 'owner'::text AS role,
           c.archived_on IS NOT NULL AS archived
    FROM vehicles c WHERE c.deleted_at IS NULL
    UNION ALL
    SELECT m.vehicle_id, m.user_id, m.role, c.archived_on IS NOT NULL
    FROM vehicle_members m JOIN vehicles c ON c.id = m.vehicle_id
    WHERE c.deleted_at IS NULL;

-- As before, but an archived vehicle counts as little as one the user cannot see: it is nobody's default, and
-- does not keep the only other one from being it.
CREATE OR REPLACE FUNCTION settle_default_vehicle(target uuid) RETURNS void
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
        SELECT 1 FROM vehicle_access
        WHERE vehicle_id = current_default AND user_id = target AND NOT archived
    ) THEN
        RETURN;
    END IF;
    SELECT array_agg(v.vehicle_id) INTO visible
    FROM (SELECT vehicle_id FROM vehicle_access WHERE user_id = target AND NOT archived LIMIT 2) v;
    IF cardinality(visible) = 1 THEN
        only_vehicle := visible[1];
    END IF;
    IF only_vehicle IS DISTINCT FROM current_default THEN
        UPDATE users SET default_vehicle_id = only_vehicle WHERE id = target;
    END IF;
END;
$$;

DROP TRIGGER vehicles_settle_default_vehicles ON vehicles;
CREATE TRIGGER vehicles_settle_default_vehicles
    AFTER INSERT OR UPDATE OF owner_id, deleted_at, archived_on ON vehicles
    FOR EACH ROW EXECUTE FUNCTION vehicles_settle_default_vehicles();

-- The sale price is in the vehicle's currency. The app changes nothing of an archived vehicle; this is for release
-- 0.14.0.
CREATE OR REPLACE FUNCTION vehicles_currency_fixed_by_costs() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.sale_price IS NOT NULL OR EXISTS (SELECT 1 FROM costs WHERE vehicle_id = NEW.id) THEN
        RAISE EXCEPTION 'the currency of a vehicle with costs or a sale price is fixed'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;

-- New kinds of entries, for the members: the owner has archived the vehicle, or took it back into use.
ALTER TABLE inbox_entries DROP CONSTRAINT inbox_entries_kind_check;
ALTER TABLE inbox_entries ADD CONSTRAINT inbox_entries_kind_check CHECK (kind IN (
    'plan_due', 'cost_logged', 'access_granted', 'access_changed', 'access_removed', 'ownership_received',
    'member_joined', 'member_left', 'channel_stopped', 'channel_added', 'vehicle_archived',
    'vehicle_reactivated'));

-- What the inbox reads from now on: inbox_readable and the new kinds, without the reminders of archived vehicles,
-- which are back when the vehicle is. inbox_readable itself stays as it is,
-- because release 0.14.0 reads it: it would count such an entry on the bell without listing it, and as the entry
-- has a vehicle its clean-up would leave it there for 90 days.
CREATE VIEW inbox_visible AS
    SELECT id, user_id, kind, vehicle_id, plan_id, cost_id, subject, due_date, due_km, stage, actor_id, role,
           vehicle_name, version, created_at, updated_at, read_at, resolved_at, device_name, channel
    FROM inbox_readable r
    WHERE r.kind <> 'plan_due' OR NOT EXISTS (
        SELECT 1 FROM vehicles v WHERE v.id = r.vehicle_id AND v.archived_on IS NOT NULL)
    UNION ALL
    SELECT e.id, e.user_id, e.kind, e.vehicle_id, e.plan_id, e.cost_id, e.subject, e.due_date, e.due_km, e.stage,
           e.actor_id, e.role, e.vehicle_name, e.version, e.created_at, e.updated_at, e.read_at, e.resolved_at,
           e.device_name, e.channel
    FROM inbox_entries e
    -- Only the one that is true now: "back in use" would be wrong below a vehicle that is archived again.
    JOIN vehicles v ON v.id = e.vehicle_id
    WHERE e.kind = CASE WHEN v.archived_on IS NULL THEN 'vehicle_reactivated' ELSE 'vehicle_archived' END
      AND EXISTS (
        SELECT 1 FROM vehicle_access a WHERE a.vehicle_id = e.vehicle_id AND a.user_id = e.user_id);
