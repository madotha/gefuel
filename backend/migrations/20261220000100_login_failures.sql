-- Failed logins and known networks, for the login pauses (see the rate limiting rules in the architecture).
-- Forward only. A released migration is never edited.

CREATE TABLE login_failures (
    id             uuid        PRIMARY KEY DEFAULT uuidv7(),
    -- SHA-256 of the canonical username as typed, also for names that do not exist (a
    -- pause must not reveal whether an account exists; typed text, sometimes a password
    -- typed into the wrong field, is not stored in the clear), or of `user:<id>` for
    -- wrong current passwords at a password change. A row is written before the
    -- password is checked (reservation) and removed again on success, so concurrent
    -- attempts all count.
    username_hash  bytea       NOT NULL CHECK (octet_length(username_hash) = 32),
    -- The client's IPv4 address or IPv6 /64. Kept at most one day.
    client_network inet        NOT NULL,
    at             timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX login_failures_username_idx ON login_failures (username_hash, at);
CREATE INDEX login_failures_at_idx ON login_failures (at);

-- Networks a user has logged in from successfully (kept 90 days). The account-wide
-- pause does not apply to them, so strangers cannot lock the owner out.
CREATE TABLE login_known_networks (
    user_id         uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- SHA-256 of the IPv4 address or IPv6 /64 (as text); no address is stored.
    network_hash    bytea       NOT NULL CHECK (octet_length(network_hash) = 32),
    last_success_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, network_hash)
);
CREATE INDEX login_known_networks_last_success_idx ON login_known_networks (last_success_at);
