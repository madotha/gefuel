-- 0.15.0: fuel that cost nothing (the garage or somebody else filled the tank): 0 per litre. Forward only. A
-- released migration is never edited. Expand only: release 0.14.0 starts on this schema and works on with such a
-- stop. It shows, counts, exports, deletes and restores it and can give it another station. It refuses to save an edit
-- of it (not_positive on the price) until a price is typed, and shows 0.000 as the last price of its station.
--
-- NOT VALID: the table is not read, so the lock, which stops everything on it, lasts a moment however many stops there
-- are. New and changed rows are checked from now on; the rows that are there were held to more until now. The next migration
-- looks at them, in a transaction of its own.
ALTER TABLE fuel_stops
    DROP CONSTRAINT fuel_stops_pump_total_check,
    DROP CONSTRAINT fuel_stops_pump_price_per_l_check,
    DROP CONSTRAINT fuel_stops_paid_total_check,
    DROP CONSTRAINT fuel_stops_paid_total_vehicle_check,
    ADD CONSTRAINT fuel_stops_money_not_negative CHECK (
        pump_total >= 0 AND pump_price_per_l >= 0 AND paid_total >= 0 AND paid_total_vehicle >= 0) NOT VALID,
    -- Both prices are 0 or none is; then nothing was paid, and there is nothing to take off.
    ADD CONSTRAINT fuel_stops_free CHECK (
        (pump_total = 0) = (pump_price_per_l = 0)
        AND (pump_total > 0 OR (paid_total = 0 AND paid_entry = 'calculated' AND coupon_per_l IS NULL))) NOT VALID,
    -- An amount never disappears in the exchange.
    ADD CONSTRAINT fuel_stops_paid_nothing CHECK ((paid_total = 0) = (paid_total_vehicle = 0)) NOT VALID;
