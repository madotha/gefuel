-- 0.22.0: the columns each user chooses for the history as a table.
-- Forward only. A released migration is never edited. Expand only: release 0.21.0 does not know this
-- column; it leaves it as it is when it changes an account.

ALTER TABLE users
    -- NULL: the standard. Else every chosen column besides the day, which always stands there: ["station", "paid"].
    ADD COLUMN history_columns jsonb
        CONSTRAINT users_history_columns_array CHECK (jsonb_typeof(history_columns) = 'array');
