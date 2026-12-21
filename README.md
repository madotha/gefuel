<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/logo-dark.svg">
  <img src="docs/logo-light.svg" alt="Gefuel logo" width="96" height="96">
</picture>

# Gefuel

**Your fuel log, quick at the pump: what your car really costs, on your own server.**

[![Checks](https://img.shields.io/github/actions/workflow/status/madotha/gefuel/checks.yml?branch=main&label=checks)](https://github.com/madotha/gefuel/actions/workflows/checks.yml) [![Docker image](https://img.shields.io/badge/docker-amd64%20%7C%20arm64-2496ED?logo=docker&logoColor=white)](deploy/compose.yaml) [![Rust](https://img.shields.io/badge/rust-axum-CE422B?logo=rust&logoColor=white)](backend) [![SvelteKit](https://img.shields.io/badge/sveltekit-PWA-FF3E00?logo=svelte&logoColor=white)](frontend) [![License](https://img.shields.io/github/license/madotha/gefuel)](LICENSE)

[Install](#install) · [Concept](concept/README.md) · [Changelog](CHANGELOG.md) · [Development](#development)

</div>

Gefuel is a self-hosted, phone-first app for logging fuel stops and keeping an eye on what a car really costs: fuel
prices, consumption and other car expenses. Logging a stop at the pump takes seconds; the statistics are there when
you sit down for them. In German and English.

> 🚧 **Work in progress:** Gefuel is in its early development stage; there is no release to install yet.
> Screenshots follow once the first fuel-log screens exist.

## Features

Planned for the first release; what is already built is marked ✅.

- ✅ **Your own server:** two containers (app and PostgreSQL), read-only and without capabilities, for amd64 and arm64.
- ✅ **Sign-in done properly:** passwords (Argon2id), optional codes from an authenticator app with recovery codes,
  rate limits, a setup wizard on the first start.
- **A stop in seconds:** litres, price and odometer on one phone screen, with coupons and other currencies.
- **Numbers you can trust:** exact decimals everywhere; consumption only between two full tanks.
- **Statistics:** price per litre over time, consumption, how often you fuel, costs per month and per car.
- **Shared cars:** invite others in your household to the same car.
- ✅ **Single sign-on:** OpenID Connect (Pocket ID, Authelia, Authentik, Keycloak …).
- ✅ **On your phone:** installs as an app on the home screen, light and dark.
- **Dashboards:** a read-only API for tiles such as Homepage (days since the last stop, price, litres).
- **Import:** from Fuelio, Spritmonitor, LubeLogger and Fuelly; export of all your data.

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

### Single sign-on

Gefuel can sign in through an OpenID Connect provider such as Pocket ID. Register Gefuel there as a confidential
client with the redirect URL `https://gefuel.example.org/api/v1/auth/oidc/callback` (your `PUBLIC_URL` followed by
`/api/v1/auth/oidc/callback`) and set `OIDC_ISSUER`, `OIDC_CLIENT_ID`, `OIDC_CLIENT_SECRET` and optionally
`OIDC_NAME` (the name on the buttons) in `.env`. Without them single sign-on is off.

Users connect their provider account in the settings (or in the setup wizard); nobody is matched by email. New
people sign up through the provider with an invitation link; set `OIDC_SIGNUP=open` to give every account of the
provider a Gefuel account at its first sign-in instead. A
sign-in through the provider does not ask for Gefuel's own TOTP code: the provider protects it. An admin can limit
the password form to admins ("break-glass": everyone else signs in through the provider, admins keep their password
in case the provider is down). To open password login to everyone again from the host:
`docker compose exec app /app/gefuel admin enable-password-login`.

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

## Security

Every API call needs a sign-in, apart from a short, fixed list (sign-in, single sign-on, health check); a test makes sure no new route slips through. Gefuel sends strict security headers
(a Content Security Policy without inline scripts), checks the origin of every change, and limits sign-in attempts per
network and per account. Codes from an authenticator app are encrypted with `SECRET_KEY`; passwords and recovery codes
are stored only as hashes. Run it behind a reverse proxy with HTTPS and keep `.env` private. The details are in
[concept/security-and-privacy.md](concept/security-and-privacy.md) and [concept/architecture.md](concept/architecture.md).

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

Heavy commands (builds, tests, checks) wait for each other, also across worktrees, so two of them never run at
the same time. The development containers are limited to 4 CPUs and 4 GB (Rust), 2 CPUs and 2 GB (Node.js and the
browser tests), and Rust compiles with 4 parallel jobs, so builds leave room for other services on the same
machine; raise the limits in `.env` on a machine of its own Heavy commands also refuse to start when Docker's disk has less than 8 GB free
(`DEV_MIN_FREE_GB`); `./dev clean` removes the checkout's Rust build cache.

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
