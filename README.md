# Gefuel

A self-hosted, phone-first app for logging fuel stops and keeping an eye on what a car really costs: fuel prices,
consumption and other car expenses.

> 🚧 **Work in progress:** Gefuel is in its early development stage; there is no release to install yet.

## Concept

What Gefuel is meant to become, and why, is written down in [concept/](concept/README.md).

## Install

Gefuel runs as two containers (the app and PostgreSQL) behind a reverse proxy of your own, which provides HTTPS.
The example install is [deploy/compose.yaml](deploy/compose.yaml):

```
cd deploy
cp .env.example .env     # set PUBLIC_URL, DB_PASSWORD and SECRET_KEY; see the comments in the file
docker compose up -d
```

`SECRET_KEY` protects the second factor (TOTP secrets and recovery codes) in the database. Generate it once with
`openssl rand -base64 32` and keep it safe together with your backups: with another key, neither TOTP codes nor
recovery codes work any more, and every user with TOTP needs a reset (by an admin, or
`docker compose exec app /app/gefuel admin reset-totp <user>`).

The app listens on `127.0.0.1:8080` by default; point your reverse proxy at it and set `PUBLIC_URL` to the
`https://` address users open. The containers run read-only, without capabilities and with memory limits. To
build the image yourself instead of pulling it, see the top of `deploy/compose.yaml`.

### First start

On the first start Gefuel creates the instance admin `admin`. Its password is `INITIAL_ADMIN_PASSWORD` from
`.env`, or, if that is empty, a generated one printed once to the log:

```
docker compose logs app | grep "GEFUEL FIRST RUN"
```

Log in with it, choose a new password and finish the setup wizard (setting up TOTP there is recommended). Locked
out later? Reset a password or remove a lost second factor from the host:
`docker compose exec app /app/gefuel admin reset-password <user>` or `... admin reset-totp <user>`.

## Backups

Start the optional backup service with `docker compose --profile backup up -d`. Every night (03:00 UTC, set
`BACKUP_HOUR`) it writes a `pg_dump` file and keeps the newest 30 daily and 12 monthly ones, in the Docker volume
`backups` or in the directory `BACKUP_PATH` (it must be writable by root). Keep a copy of them on another machine.

To restore a dump into the running install (this replaces the current data):

```
docker compose stop app
docker compose --profile backup run --rm --entrypoint sh backup -c \
  'ls /backups/daily /backups/monthly'          # pick a file
docker compose --profile backup run --rm --entrypoint sh backup -c \
  'pg_restore --clean --if-exists --no-owner -d gefuel /backups/daily/gefuel-YYYY-MM-DD.dump'
docker compose start app
```

## Development

The only prerequisite is Docker with Compose; Rust and Node.js run in containers.

```
./dev help    # lists all commands
./dev fmt     # format all code (cargo fmt, prettier)
./dev check   # fast: formatting, clippy, sqlx metadata, svelte-check, eslint, i18n parity, repo checks, actionlint
./dev test    # backend tests (real PostgreSQL), frontend tests, frontend build
./dev outdated # newer versions of crates, npm packages, base images and pinned actions (read-only)
./dev image   # build the production image (gefuel:dev)
./dev ci      # the whole gate: check + test + dependency audit + image smoke test
./dev openapi # regenerate backend/openapi.json and the frontend's API types after API changes
./dev hooks   # install the pre-push hook (only main and tags; main only after a passing ./dev ci)
```

The first `./dev` run creates `.env` from `.env.example`.

Run `./dev ci` before every merge into `main`; it records the checked tree, and the pre-push hook refuses to push
a `main` that was not checked. `./dev e2e` builds the production image, starts it with a database and runs smoke
checks and the browser tests (Playwright, in its official container) against it.
The repo checks (`scripts/repo-check.sh`) also read an optional, git-ignored `.repo-check.local` with your own
forbidden strings (host names, personal names), one regular expression per line.

## CI

`.github/workflows/checks.yml` runs on every push to `main`, weekly and on demand (there are no pull requests, so
the checks run after the push). It uses GitHub-hosted runners, which are free for public repositories, and needs no
secrets:

- `gate` (amd64, `ubuntu-26.04`): `./dev ci`, the same gate as locally (check, test, audit, e2e). The tool images'
  build cache and the cargo and npm caches are kept with `actions/cache`, keyed by the Dockerfiles and lock files.
- `arm64` (`ubuntu-26.04-arm`): builds the production image natively and runs the e2e checks (smoke and browser tests), which proves
  the image on arm64.

Every action is pinned by commit SHA; the workflow is checked by `./dev check` (`scripts/repo-check.sh` and
actionlint). Dependabot alerts are enabled, but not Dependabot update pull requests (they would create branches):
run `./dev outdated` now and then. It lists newer versions of crates, npm packages, base images and pinned actions,
and only proposes versions that are at least 7 days old. It changes nothing; apply updates on a local branch and run
`./dev ci`.

## License

The code is licensed under the [GNU Affero General Public License v3.0 or later](LICENSE). If you run a modified
version for others over a network, you must offer them its source code. The name "Gefuel" and its logo are not
covered by the license; see [NOTICE](NOTICE).
