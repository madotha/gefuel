-- 0.17.0: the tiles each user chooses for the overview.
-- Forward only. A released migration is never edited. Expand only: release 0.15.2 does not know this
-- column; it leaves it as it is when it changes an account.

ALTER TABLE users
    -- {}: the standard. Else every chosen tile in its order: {"tiles": ["consumption", "price"]}.
    ADD COLUMN board jsonb NOT NULL DEFAULT '{}'
        CONSTRAINT users_board_object CHECK (jsonb_typeof(board) = 'object');
