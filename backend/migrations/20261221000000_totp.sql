-- TOTP as second factor, and its recovery codes.
-- Forward only. A released migration is never edited.

-- One authenticator per user. A row without confirmed_at is an enrolment that was
-- started but not yet confirmed with a code; it does not count at login.
CREATE TABLE totp_credentials (
    user_id         uuid        PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    -- Format version 1 (one byte), then XChaCha20-Poly1305 with SECRET_KEY: 24-byte
    -- nonce, the 20-byte secret, 16-byte tag.
    secret_enc      bytea       NOT NULL CHECK (octet_length(secret_enc) BETWEEN 42 AND 200),
    confirmed_at    timestamptz,
    -- The newest time step (Unix time / 30) accepted; it and older steps are never
    -- accepted again, so an observed code cannot be replayed.
    last_used_step  bigint      CHECK (last_used_step >= 0),
    -- Wrong codes since the last accepted second factor. From 100 on, TOTP codes are
    -- refused; a recovery code or a reset by an admin unlocks the account again.
    failed_codes    integer     NOT NULL DEFAULT 0 CHECK (failed_codes >= 0),
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now()
);
CREATE TRIGGER totp_credentials_updated_at BEFORE UPDATE ON totp_credentials
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Ten single-use codes per enrolment, shown once. Only an HMAC-SHA-256 (of the user ID
-- and the code, under a key derived from SECRET_KEY) is stored.
CREATE TABLE totp_recovery_codes (
    id          uuid        PRIMARY KEY DEFAULT uuidv7(),
    user_id     uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    code_hash   bytea       NOT NULL CHECK (octet_length(code_hash) = 32),
    used_at     timestamptz,
    created_at  timestamptz NOT NULL DEFAULT now(),
    UNIQUE (user_id, code_hash)
);

-- Wrong codes typed in a session waiting for its second factor; after 3 the session
-- ends and the password is needed again.
ALTER TABLE sessions ADD COLUMN code_failures integer NOT NULL DEFAULT 0
    CHECK (code_failures >= 0);
