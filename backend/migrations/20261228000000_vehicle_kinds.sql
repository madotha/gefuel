-- M1: finer kinds of vehicles, each with its own icon.
-- Forward only. A released migration is never edited.

-- Expand only: release 0.2.0 must still start and work on this schema. It knows the five values
-- of vehicle_type and shows any other one badly, so vehicle_type stays as it is and always holds
-- one of them. A finer kind stands next to it in vehicle_kind and belongs to exactly one
-- vehicle_type; null means that vehicle_type says it all. The kind of a vehicle is therefore
-- COALESCE(vehicle_kind, vehicle_type).
ALTER TABLE vehicles ADD COLUMN vehicle_kind text;
ALTER TABLE vehicles ADD CONSTRAINT vehicles_vehicle_kind_check CHECK (
    vehicle_kind IS NULL
    OR (vehicle_type = 'car'
        AND vehicle_kind IN ('compact', 'sedan', 'estate', 'suv', 'convertible', 'minivan', 'pickup'))
    OR (vehicle_type = 'van' AND vehicle_kind = 'camper')
    OR (vehicle_type = 'other' AND vehicle_kind IN ('truck', 'tractor'))
);
COMMENT ON COLUMN vehicles.vehicle_kind IS
    'Finer kind below vehicle_type, null for none; the kind is COALESCE(vehicle_kind, vehicle_type)';

-- Release 0.2.0 writes vehicle_type and does not know vehicle_kind. While it keeps the type, the
-- finer kind stays. When it chooses another type, the finer kind no longer fits and is dropped,
-- so what was chosen last counts and the constraint above never stops the old release.
CREATE FUNCTION vehicles_drop_outdated_kind() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.vehicle_type IS DISTINCT FROM OLD.vehicle_type
       AND NEW.vehicle_kind IS NOT DISTINCT FROM OLD.vehicle_kind THEN
        NEW.vehicle_kind := NULL;
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER vehicles_drop_outdated_kind BEFORE UPDATE OF vehicle_type ON vehicles
    FOR EACH ROW EXECUTE FUNCTION vehicles_drop_outdated_kind();
