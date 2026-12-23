<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/logo-dark.svg">
  <img src="docs/logo-light.svg" alt="Gefuel logo" width="96" height="96">
</picture>

# Gefuel

**Your fuel log, quick at the pump: what your vehicle really costs, on your own server.**

[![Checks](https://img.shields.io/github/actions/workflow/status/madotha/gefuel/checks.yml?branch=main&label=checks)](https://github.com/madotha/gefuel/actions/workflows/checks.yml) [![Docker image](https://img.shields.io/badge/docker-amd64%20%7C%20arm64-2496ED?logo=docker&logoColor=white)](deploy/compose.yaml) [![Rust](https://img.shields.io/badge/rust-axum-CE422B?logo=rust&logoColor=white)](backend) [![SvelteKit](https://img.shields.io/badge/sveltekit-PWA-FF3E00?logo=svelte&logoColor=white)](frontend) [![License](https://img.shields.io/github/license/madotha/gefuel)](LICENSE)

[Install](#install) · [Concept](concept/README.md) · [Changelog](CHANGELOG.md) · [Development](#development)

</div>

Gefuel is a self-hosted, phone-first app for logging fuel stops and keeping an eye on what a vehicle really costs: fuel
prices, consumption and other vehicle expenses. Logging a stop at the pump takes seconds; the statistics are there when
you sit down for them. In German and English.

> 🚧 **Early stage:** version 0.4 logs fuel stops, also without a connection, shows consumption and costs per vehicle,
> shares a vehicle with others and exports the data.

## Features

Planned for the first release; what is already built is marked ✅.

- ✅ **Your own server:** two containers (app and PostgreSQL), read-only and without capabilities, for amd64 and arm64.
- ✅ **Sign-in done properly:** passwords (Argon2id), optional codes from an authenticator app with recovery codes,
  rate limits, a setup wizard on the first start.
- ✅ **A stop in seconds:** litres, price and odometer on one phone screen, with coupons and other currencies.
- ✅ **Numbers you can trust:** exact decimals everywhere; consumption only between two full tanks.
- **Statistics:** price per litre over time, consumption, how often you fuel, costs per month and per vehicle.
- ✅ **Shared vehicles:** log stops together, invited by link or picked from the list of users.
- ✅ **Single sign-on:** OpenID Connect (Pocket ID, Authelia, Authentik, Keycloak …).
- ✅ **On your phone:** installs as an app on the home screen, light and dark.
- ✅ **No reception at the pump:** stops are saved on the phone and synced later, never twice.
- **Dashboards:** a read-only API for tiles such as Homepage (days since the last stop, price, litres).
- ✅ **Export:** a vehicle's stops as CSV for a spreadsheet, and all your data as a JSON backup.
- **Import:** from Fuelio, Spritmonitor, LubeLogger and Fuelly, and from Gefuel's own backup.

What Gefuel is meant to become, and why, is written down in [concept/](concept/README.md).

## Install

Gefuel runs as two containers (the app and PostgreSQL) with Docker Compose, on amd64 and arm64. To try it, all
you need is Docker and one file:

```
mkdir gefuel && cd gefuel
curl -fsSLO https://github.com/madotha/gefuel/releases/latest/download/compose.yaml
docker compose up -d
docker compose logs app | grep "GEFUEL FIRST RUN"     # the password of the first admin
```

Open <http://localhost:8080> and log in as `admin` with that password (on a server without a browser:
`ssh -L 8080:localhost:8080 <server>` first). No settings file is needed: the database password and
`SECRET_KEY` are generated at the first start. Everything the install keeps is in three folders next to
`compose.yaml`:

| Folder | What | Back it up? |
|---|---|---|
| `postgres/` | The database | Through the dumps in `backup/` (below) |
| `secrets/` | `db_password` and `secret_key`, generated unless set in `.env` | **Yes, together with the dumps** |
| `backup/` | Nightly dumps, with the backup profile | Copy them to another machine |

`secret_key` protects the second factor (TOTP secrets and recovery codes) in the database: a dump restored with
another key has no working TOTP codes or recovery codes, and every user with TOTP needs a reset (by an admin, or
`docker compose exec app /app/gefuel admin reset-totp <user>`). The folders belong to the containers' users; read
them with `sudo`.

### Full setup

For everyday use Gefuel runs behind a reverse proxy of your own, which provides HTTPS. Put a `.env` next to
`compose.yaml`; the example explains every setting, grouped from "just try it" to a full setup:

```
curl -fsSL -o .env https://github.com/madotha/gefuel/releases/latest/download/env.example
# edit .env: at least PUBLIC_URL, the https:// address users open
docker compose up -d
```

The app listens on `127.0.0.1:8080` by default; point your reverse proxy at it (`GEFUEL_BIND` and `GEFUEL_PORT`
for a proxy on another host). The containers run read-only, without capabilities and with memory limits. The
image tag `0` follows the newest 0.x release; set `GEFUEL_VERSION` to a full version to update only on purpose
(`docker compose pull && docker compose up -d`). To build the image yourself, see the top of `compose.yaml`.

<details>
<summary><b>Set it up with an AI agent</b></summary>

If you use an AI coding agent that can run commands on your server (e.g. Claude Code), you can let it do the full
setup. Start it in the folder where Gefuel should live and paste this prompt. It asks you for everything that
depends on your environment before changing anything:

> Set up "Gefuel" (a self-hosted fuel log) on this machine with Docker Compose, following the README of
> `https://github.com/madotha/gefuel` (sections Install, Full setup, First start, Single sign-on, Backups) and the
> comments in its `deploy/compose.yaml` and `deploy/.env.example`. Read them completely and follow them; don't
> invent steps or settings that aren't in them. Use the files of the latest release
> (`https://github.com/madotha/gefuel/releases/latest/download/compose.yaml` and `.../env.example`).
>
> Before you change anything, check the system (operating system, architecture, free disk space, Docker and
> Docker Compose versions, which ports are in use, which containers and reverse proxy already run), then ask me,
> one topic at a time:
>
> 1. The folder for the install, and the public address (domain) users will open, e.g. `https://gefuel.example.com`.
> 2. My reverse proxy (e.g. Caddy, Traefik, nginx, Nginx Proxy Manager): whether it runs on this host, in a
>    container or on another machine. Propose the proxy configuration for Gefuel and how the proxy reaches the app
>    (`GEFUEL_BIND`, `GEFUEL_PORT`, the `web` network, `TRUSTED_PROXIES`), and show me the change before you make it.
> 3. Single sign-on: whether I use an OpenID Connect provider (e.g. Pocket ID, Authelia, Authentik, Keycloak).
>    If yes, tell me how to register Gefuel there (confidential client, redirect URL `PUBLIC_URL` +
>    `/api/v1/auth/oidc/callback`) and let me put the client secret into `.env` myself; and ask whether sign-up
>    through the provider should need an invitation (`OIDC_SIGNUP`).
> 4. Backups: whether to start the nightly backup, where the dumps should go (`BACKUP_PATH`, e.g. a mounted
>    share), and how they get to another machine. Remind me that `secrets/` must be backed up together with the
>    dumps.
>
> Then write `.env` with my answers. Never invent secret values into files: leave `SECRET_KEY` and `DB_PASSWORD`
> unset so Gefuel generates them into `secrets/`, and never print, log or repeat a secret or a password. If the
> folder is a git repository, make sure `.env`, `secrets/`, `postgres/` and `backup/` are ignored and never
> committed. Start Gefuel with `docker compose up -d` (with `--profile backup` if I want backups), and verify it:
> all containers are running and healthy, the public address answers `/api/v1/health` over HTTPS, and the log
> says where `SECRET_KEY` came from. Show me the command that prints the first admin password, but let me run it
> and log in myself. Finish with a short summary: what you set up, where the files are, what to back up, and how
> to update, stop and remove the install.
</details>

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
client with the redirect URL `https://gefuel.example.com/api/v1/auth/oidc/callback` (your `PUBLIC_URL` followed by
`/api/v1/auth/oidc/callback`) and set `OIDC_ISSUER`, `OIDC_CLIENT_ID`, `OIDC_CLIENT_SECRET` and optionally
`OIDC_NAME` (the name on the buttons) in `.env`. Without them single sign-on is off.

Users connect their provider account in the settings (or in the setup wizard); nobody is matched by email. New
people sign up through the provider with an invitation link; set `OIDC_SIGNUP=open` to give every account of the
provider a Gefuel account at its first sign-in instead. A
sign-in through the provider does not ask for Gefuel's own TOTP code: the provider protects it. An admin can limit
the password form to admins ("break-glass": everyone else signs in through the provider, admins keep their password
in case the provider is down). To open password login to everyone again from the host:
`docker compose exec app /app/gefuel admin enable-password-login`.

### Exchange rates

A fuel stop in another currency than the vehicle's is converted with the euro reference rate of the European Central
Bank of that day; a rate typed in the form always counts instead. The app fetches the published files from
`https://www.ecb.europa.eu` a few times a day (once more, a few megabytes, when someone adds a much older stop). The
request holds nothing about you or your data. Without a connection, or with `FX_PROVIDER=none` in `.env`, which switches
the requests off, the rate is typed.

### Deleted vehicles and fuel stops

They are kept for 30 days and then deleted for good, by a job inside the app that starts 15 minutes after each start. An
older state is only in your backups.

## Backups

Start the optional backup service with `docker compose --profile backup up -d`. Every night (03:00 UTC, set
`BACKUP_HOUR`) it writes a `pg_dump` file and keeps the newest 30 daily and 12 monthly ones, in `backup/` next to
`compose.yaml` or in the directory `BACKUP_PATH` (it must be writable by root). Keep a copy of the dumps **and of
`secrets/`** on another machine: without `secrets/secret_key` (or your own `SECRET_KEY`) the TOTP codes and
recovery codes in a restored dump do not work. A dump right now, while Gefuel runs:
`docker compose --profile backup run --rm --no-deps -e BACKUP_ONCE=1 backup`.

To restore a dump into the running install (this replaces the current data; on a new machine, put the saved
`secrets/` next to `compose.yaml` before the first `docker compose up -d`):

```
sudo ls backup/daily backup/monthly                 # pick a file
docker compose stop app
sudo cat backup/daily/gefuel-YYYY-MM-DD.dump \
  | docker compose exec -T db pg_restore --clean --if-exists --no-owner -U gefuel -d gefuel
docker compose start app
```

## Security

Every API call needs a sign-in, apart from a short, fixed list (sign-in, single sign-on, health check); a test makes sure no new route slips through. Gefuel sends strict security headers
(a Content Security Policy without inline scripts), checks the origin of every change, and limits sign-in attempts per
network and per account. Codes from an authenticator app are encrypted with `SECRET_KEY`; passwords and recovery codes
are stored only as hashes. Run it behind a reverse proxy with HTTPS and keep `.env` and `secrets/` private. The details are in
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
./dev ci      # the gate: all checks, of the browser tests the core and what the change touches (about 15 minutes)
./dev ci --full # everything, every browser test on every size (GitHub runs it after every push)
./dev upgrade-check # the update from the previous release, and the way back to it
./dev migrate-check <dump> # try this checkout's migrations on a copy of a backup (see concept/operations.md)
./dev quickstart # the README's quick start, checked: compose.yaml alone, no settings, generated secrets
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
a `main` that was not checked. It stops at the first failure (`--keep-going` runs the rest) and says which browser tests
it left out; `frontend/tests/areas.txt` maps folders to test files, and a new test file needs its lines there. `./dev e2e` builds the production image, starts it with a database and runs smoke
checks and the browser tests (Playwright, in its official container) against it.
The repo checks (`scripts/repo-check.sh`) also read an optional, git-ignored `.repo-check.local` with your own
forbidden strings (host names, personal names), one regular expression per line.

## CI

`.github/workflows/checks.yml` runs on every push to `main`, weekly and on demand (there are no pull requests, so
the checks run after the push). It uses GitHub-hosted runners, which are free for public repositories, and needs no
secrets:

- `checks` (amd64, `ubuntu-26.04`): everything but the browser tests (check, test, audit, image with smoke and hardening
  checks, upgrade-check). The tool images' build cache and the cargo and npm caches are kept with `actions/cache`, keyed
  by the Dockerfiles and lock files.
- `browser` (amd64, three jobs side by side): the browser tests on every size.
- `arm64` (`ubuntu-26.04-arm`): builds the production image natively, with the smoke and hardening checks and the browser
  tests on the small phone, which proves the image on arm64.
- `full check`: green only if all the others are. Together they are `./dev ci --full`; `./dev ci --job <name>` runs one.

Releases: pushing a tag `vX.Y.Z` on `main` runs `release.yml`. It waits for the green full check of exactly that
commit and refuses a red one. It also checks that the versions in `Cargo.toml`,
`package.json` and `CHANGELOG.md` (a section `## [X.Y.Z] - date`) match the tag, builds the image natively on
amd64 and arm64 (`image.yml`), tests each with `./dev quickstart`, publishes `ghcr.io/madotha/gefuel` with the tags
`X.Y.Z`, `X.Y`, `X` and `latest` (with provenance and SBOM attestations) and creates the GitHub release with the
changelog section, `compose.yaml` and `env.example`. Started by hand it only builds and tests. `rebuild.yml`
rebuilds the newest release every week on the newest digest of its base image, when that changed, and moves
`X.Y`, `X` and `latest` (plus `X.Y.Z-<date>`); `X.Y.Z` itself never changes.

Every action is pinned by commit SHA; the workflow is checked by `./dev check` (`scripts/repo-check.sh` and
actionlint). Dependabot alerts are enabled, but not Dependabot update pull requests (they would create branches):
run `./dev outdated` now and then. It lists newer versions of crates, npm packages, base images and pinned actions,
and only proposes versions that are at least 7 days old. It changes nothing; apply updates on a local branch and run
`./dev ci`.

## License

The code is licensed under the [GNU Affero General Public License v3.0 or later](LICENSE). If you run a modified
version for others over a network, you must offer them its source code. The name "Gefuel" and its logo are not
covered by the license; see [NOTICE](NOTICE).
