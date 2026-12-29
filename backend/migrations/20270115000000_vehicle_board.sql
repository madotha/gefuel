-- 0.18.0: a vehicle can have its own tiles on the overview, for each person who sees it.
-- Forward only. A released migration is never edited. Expand only: release 0.17.0 does not know this
-- table and shows the common choice (users.board) for every vehicle.

-- A row only where a person chose for this vehicle; without one the common choice counts. As in users.board:
-- every chosen tile in its order, {"tiles": ["consumption", "price"]}.
CREATE TABLE vehicle_boards (
    vehicle_id       uuid           NOT NULL REFERENCES vehicles (id) ON DELETE CASCADE,
    user_id          uuid           NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    board            jsonb          NOT NULL
                     CONSTRAINT vehicle_boards_object CHECK (jsonb_typeof(board) = 'object'),
    PRIMARY KEY (vehicle_id, user_id)
);
CREATE INDEX vehicle_boards_user_idx ON vehicle_boards (user_id);
