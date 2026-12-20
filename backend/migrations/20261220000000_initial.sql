-- M0 schema: instance settings, users, sessions, audit log.
-- Forward only. A released migration is never edited.

-- Keeps updated_at current on every change; used by the mutable tables below.
CREATE FUNCTION set_updated_at() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    NEW.updated_at = now();
    RETURN NEW;
END;
$$;

-- One row, enforced by the primary key: typed columns instead of key/value.
CREATE TABLE instance_settings (
    id                 boolean     PRIMARY KEY DEFAULT true CHECK (id),
    instance_name      text        NOT NULL DEFAULT 'Gefuel'
                                   CHECK (char_length(instance_name) BETWEEN 1 AND 100),
    setup_completed_at timestamptz,
    default_language   text        NOT NULL DEFAULT 'en'
                                   CHECK (default_language ~ '^[a-z]{2,3}(-[A-Za-z0-9]{2,8})*$'),
    default_currency   char(3)     NOT NULL DEFAULT 'EUR'
                                   CHECK (default_currency ~ '^[A-Z]{3}$'),
    password_login     text        NOT NULL DEFAULT 'all'
                                   CHECK (password_login IN ('all', 'break_glass')),
    invite_new_users   text        NOT NULL DEFAULT 'admins'
                                   CHECK (invite_new_users IN ('admins', 'everyone')),
    created_at         timestamptz NOT NULL DEFAULT now(),
    updated_at         timestamptz NOT NULL DEFAULT now()
);
INSERT INTO instance_settings DEFAULT VALUES;
CREATE TRIGGER instance_settings_updated_at BEFORE UPDATE ON instance_settings
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE TABLE users (
    id                    uuid        PRIMARY KEY DEFAULT uuidv7(),
    -- Canonical form only: lower-case ASCII letters, digits, dot, underscore, hyphen.
    -- *Why: no Unicode case folding differences between Rust and PostgreSQL, no look-alikes.*
    username              text        NOT NULL UNIQUE CHECK (username ~ '^[a-z0-9._-]{1,64}$'),
    display_name          text        NOT NULL CHECK (char_length(display_name) BETWEEN 1 AND 100),
    email                 text        CHECK (char_length(email) BETWEEN 3 AND 254),
    -- NULL: the user can only sign in through single sign-on.
    password_hash         text        CHECK (char_length(password_hash) BETWEEN 1 AND 500),
    must_change_password  boolean     NOT NULL DEFAULT false,
    is_admin              boolean     NOT NULL DEFAULT false,
    -- NULL: use the instance default.
    language              text        CHECK (language ~ '^[a-z]{2,3}(-[A-Za-z0-9]{2,8})*$'),
    color_mode            text        NOT NULL DEFAULT 'system'
                                      CHECK (color_mode IN ('system', 'light', 'dark')),
    default_currency      char(3)     CHECK (default_currency ~ '^[A-Z]{3}$'),
    -- A foreign key to cars is added together with the cars table (M1).
    default_car_id        uuid,
    password_changed_at   timestamptz,
    disabled_at           timestamptz,
    created_at            timestamptz NOT NULL DEFAULT now(),
    updated_at            timestamptz NOT NULL DEFAULT now()
);
CREATE TRIGGER users_updated_at BEFORE UPDATE ON users
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE TABLE sessions (
    id                   uuid        PRIMARY KEY DEFAULT uuidv7(),
    -- SHA-256 of the cookie value; a dump cannot be used to log in.
    token_hash           bytea       NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    user_id              uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    state                text        NOT NULL CHECK (state IN ('active', 'totp_pending')),
    auth_method          text        NOT NULL CHECK (auth_method IN ('password', 'oidc')),
    authenticated_at     timestamptz NOT NULL,
    last_seen_at         timestamptz NOT NULL,
    idle_expires_at      timestamptz NOT NULL,
    absolute_expires_at  timestamptz NOT NULL,
    -- Shortened by the app; no IP address is stored.
    user_agent           text        CHECK (char_length(user_agent) <= 200),
    -- Wrong current passwords typed in this session; the session ends at a limit.
    password_failures    integer     NOT NULL DEFAULT 0 CHECK (password_failures >= 0),
    created_at           timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX sessions_user_id_idx ON sessions (user_id);
CREATE INDEX sessions_idle_expires_at_idx ON sessions (idle_expires_at);
CREATE INDEX sessions_absolute_expires_at_idx ON sessions (absolute_expires_at);

CREATE TABLE audit_log (
    id             uuid        PRIMARY KEY DEFAULT uuidv7(),
    at             timestamptz NOT NULL DEFAULT now(),
    -- The entry outlives the user: the reference is cleared when the user is deleted.
    actor_user_id  uuid        REFERENCES users (id) ON DELETE SET NULL,
    action         text        NOT NULL CHECK (char_length(action) BETWEEN 1 AND 100),
    target_type    text        CHECK (char_length(target_type) BETWEEN 1 AND 50),
    target_id      uuid,
    -- Never secrets.
    detail         jsonb       NOT NULL DEFAULT '{}' CHECK (jsonb_typeof(detail) = 'object')
);
CREATE INDEX audit_log_at_idx ON audit_log (at DESC);
CREATE INDEX audit_log_actor_idx ON audit_log (actor_user_id) WHERE actor_user_id IS NOT NULL;
