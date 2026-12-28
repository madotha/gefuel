-- 0.15.0: the second half of the migration before, with a lock that lets everybody read and write meanwhile.
ALTER TABLE fuel_stops
    VALIDATE CONSTRAINT fuel_stops_money_not_negative,
    VALIDATE CONSTRAINT fuel_stops_free,
    VALIDATE CONSTRAINT fuel_stops_paid_nothing;
