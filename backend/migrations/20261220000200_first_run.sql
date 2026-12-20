-- First run: the generated initial password of the `admin` user.
-- Forward only. A released migration is never edited.

-- Set while the user's password is one the app generated at first run and printed to
-- the log, and nobody has logged in with it yet. Every start replaces such a password
-- with a new one (so a lost log line is no dead end); a successful login or any new
-- password clears it. NULL for every other password.
ALTER TABLE users ADD COLUMN initial_password_generated_at timestamptz;
