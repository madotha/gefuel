-- 0.7.0: a typed amount paid may be above the total at the pump (rounding up in cash, a card fee).
-- The app asks about it, nothing refuses it any more. A calculated amount still cannot be above.
-- Forward only. A released migration is never edited. Expand only: what release 0.6.1 writes keeps
-- the looser rule too, and it reads such a stop like any other (it only refuses to save one).

ALTER TABLE fuel_stops
    DROP CONSTRAINT fuel_stops_paid_at_most_total,
    ADD CONSTRAINT fuel_stops_calculated_at_most_total CHECK (
        paid_entry = 'typed' OR paid_total <= pump_total);
