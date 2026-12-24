-- 0.7.0: the trip meters A and B of a stop, and the fields each user chooses for the form.
-- Forward only. A released migration is never edited. Expand only: release 0.6.1 does not know these
-- columns; it leaves them as they are when it changes a stop or an account.

ALTER TABLE fuel_stops
    -- Kilometres as read from the trip meter; NULL: not logged. What follows from them is never stored.
    ADD COLUMN trip_a_km numeric(7,1) CONSTRAINT fuel_stops_trip_a_not_negative CHECK (trip_a_km >= 0),
    ADD COLUMN trip_b_km numeric(7,1) CONSTRAINT fuel_stops_trip_b_not_negative CHECK (trip_b_km >= 0);

ALTER TABLE users
    -- Only what differs from the standard: {"fuel_stop": {"trip_a": "form"}}.
    ADD COLUMN form_fields jsonb NOT NULL DEFAULT '{}'
        CONSTRAINT users_form_fields_object CHECK (jsonb_typeof(form_fields) = 'object');
