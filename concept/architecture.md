# Architecture

Technical design for M0 (foundation) and M1 (fuel log). Decisions are listed with a one-line reason. Product rules
come from the other concept files; where this file is more precise (calculations, access), it is the reference for
the code. Versions were checked against crates.io, npm and the upstream release pages on 2026-12-20; the lock files
are the truth afterwards.

## Direction

- Backend: Rust with Axum, API-first. *Why: fast, typed, small; native iOS/Android apps can use the same API.*
- Frontend: SvelteKit (TypeScript) PWA, built static and served by the backend.
- Database: PostgreSQL.
- Deployable as app + database; frontend and API can be separated later.
- Docker image is multi-arch (amd64 + arm64).
- Development tools run in containers with pinned versions; the host needs only Docker.
- Machine-specific values come from a git-ignored `.env`, with a committed `.env.example`.
- Security and privacy are part of every decision below: deny by default, validated input, parameterised queries,
  no secrets in logs, no third-party requests from the browser.

## 1. Components and deployment

### Components

| Component | What | Why |
|---|---|---|
| `app` container | One Rust binary: JSON API under `/api/v1`, the static PWA, background jobs (exchange rates, clean-up) | One process to run, update and secure |
| `db` container | PostgreSQL 18 (pinned minor and digest) | Exact decimals, constraints, native `uuidv7()`; 19.0 is too fresh |
| `init` container (one-shot) | Before `db` starts: owners of `postgres/`, `secrets/` and `maps/`, writes `secrets/db_password` unless it exists | Bind-mounted folders are created by Docker as root; the hardened containers cannot fix that themselves |
| `backup` container (optional profile) | `pg_dump` nightly, keeps 30 daily + 12 monthly dumps | Concept requirement; same image as `db`, no extra software |
| Reverse proxy | Not part of Gefuel; the installer brings their own | Every self-hoster already has one; TLS stays in one place |

### Deployment shapes

| Shape | How | Status |
|---|---|---|
| A. Default | Compose: `app` + `db` (+ `backup`) behind the reverse proxy | Built and tested in M0 |
| A0. Quick start | The same `compose.yaml` alone in an empty folder, `docker compose up -d`, no settings: `http://localhost:8080`, generated secrets | M0 step 18; checked by `./dev quickstart` and before every release |
| B. External database | `DATABASE_URL` points to an existing PostgreSQL; `db` service removed | Supported by config only |
| C. Split frontend | Static files on any web server, `/api` proxied to `app` **on the same origin**; `STATIC_DIR` unset makes the app API-only | Possible later; no CORS, ever |
| D. Native apps | Talk to `/api/v1` with a bearer token | Later; the API is designed for it |

### Serving the PWA

- The image holds the SvelteKit build in `/app/public`; `tower-http` `ServeDir` serves it, with pre-compressed
  brotli/gzip files from the build. *Why: no second web server.*
- Unknown non-API paths return `index.html` (client-side routing). Unknown `/api/...` paths return a JSON 404,
  never the page.
- Cache rules: `/_app/immutable/*` one year, `immutable`; `index.html`, `service-worker.js` and the web manifest
  `no-cache`. *Why: hashed files never change; the shell must update.*
- Security headers on every response: a strict Content-Security-Policy (below), HSTS, `X-Content-Type-Options:
  nosniff`, `Referrer-Policy: same-origin` (`no-referrer` for `/invite`), `Cross-Origin-Opener-Policy: same-origin`, `Permissions-Policy` with
  everything off except `geolocation=(self)`.
- CSP: `default-src 'self'; script-src 'self' 'sha256-<start script>'; style-src 'self'; img-src 'self' data: blob:;
  font-src 'self'; connect-src 'self'; worker-src 'self'; manifest-src 'self'; object-src 'none'; base-uri 'none';
  form-action 'self'; frame-ancestors 'none'`. Only while an admin has chosen the live picture of OpenStreetMap (section 10),
  `img-src` and `connect-src` also allow `https://tile.openstreetmap.org`, and the `Referrer-Policy` is
  `strict-origin-when-cross-origin`, because that server refuses requests that do not name their site. The hash of SvelteKit's one inline start script is computed from
  `index.html` at startup. *Why: injected markup cannot run or send data anywhere.* API responses get
  `default-src 'none'`.

### Reverse-proxy assumptions

- HTTPS only. `PUBLIC_URL` is the one public origin; it must be `https://`, except `http://localhost`
  for development and the quick start (the default when unset, with a warning). Startup fails otherwise. *Why: service workers and secure cookies need HTTPS anyway.*
- Exception (0.13.2): `http://` with a private IP address (RFC 1918, `fc00::/7`), to try Gefuel at home; the log and the administration warn. Not for names (where they lead is decided elsewhere) and not for public addresses.
  Everything that is laxer for development (`SECRET_KEY` of the example, an identity provider over `http://`) stays tied to `localhost`. Such a browser sends no `Sec-Fetch-Site`, so the `Origin` decides.
- The app never trusts the `Host` header: cookie flags, origin checks and OIDC redirect URLs come from `PUBLIC_URL`.
- `X-Forwarded-For` is read only when the direct peer is inside `TRUSTED_PROXIES` (list of CIDR ranges, default
  empty = header ignored); the right-most address outside that list is the client. *Why: rate limits must not be
  spoofable.*
- Behind a reverse proxy `TRUSTED_PROXIES` **must** be set to the proxy's address: otherwise every request seems to
  come from the proxy, and all users share one rate limit and one set of login pauses. When requests carry
  `X-Forwarded-For` from a private or loopback peer while the list is empty, the app logs one warning per process
  (without the header's content). The example `deploy/compose.yaml` presets it to the subnet of its `web` network (set explicitly in the
  file, default from a private range, changeable with `GEFUEL_SUBNET`), which is where the proxy reaches the app from. The `internal`
  network (database, app, backup) gets an explicit subnet as well (`GEFUEL_INTERNAL_SUBNET`), so Docker never
  picks one that overlaps the LAN when its automatic pool is used up.
- `PUBLIC_URL` is kept in normal form (lower-case scheme and host, no default port, no trailing slash), so the
  `Origin` comparison does not depend on how it was typed.
- The app listens on plain HTTP inside the compose network; its port is published only on `127.0.0.1` by default
  (`GEFUEL_BIND` and `GEFUEL_PORT` change that for a proxy on another host). The database port is never published.

### Container hardening

- `app`: distroless `cc-debian13` base (pinned by digest; `cc`, not `static`, because the Rust binary links glibc;
  about 50 MB in total), non-root, `read_only: true`, `cap_drop: [ALL]`,
  `no-new-privileges`, a small `tmpfs` for `/tmp`, memory and PID limits. Health check is a subcommand of the binary
  (`gefuel healthcheck`). *Why: no shell, no package manager, nothing writable.* The only writable places are
  the bind-mounted `secrets/` (for a generated `SECRET_KEY`) and `maps/` (section 10; `MAP_PATH` moves it).
- `db`: runs as the image's `postgres` user, read-only root filesystem with `tmpfs` for run files, all capabilities
  dropped, data in the bind-mounted folder `postgres/` (`POSTGRES_PATH` moves it, e.g. to a named volume on Docker
  Desktop, whose shared folders do not keep owners reliably), on an internal network (no route out) that only `app` and `backup` join. It is
  started as the numeric user `postgres` (70:70), so no capabilities are needed to switch users.
- `backup`: the `db` image running a short script that is part of `compose.yaml` (dump, then prune: 30 daily, 12
  monthly; inline so the install needs no other file), read-only root, all capabilities dropped, root user inside (so
  a bind-mounted backup directory only needs to be writable by root), group 65532 to read `secrets/db_password`.
- `init`: the `db` image as root with only `CHOWN`, `DAC_OVERRIDE` and `FOWNER`, no network, read-only root; exits
  after setting owners (`postgres/` 70, `maps/` 65532, `secrets/` 65532 mode 0711, `db_password` 70:65532 mode 0440).

### Secrets and defaults (M0 step 18)

- An environment variable that is set always wins. Otherwise `SECRET_KEY` is read from `SECRETS_DIR/secret_key`,
  and generated there at the first start (32 random bytes, base64, mode 0600, created exclusively and never
  replaced; an empty or invalid file stops the start instead of being overwritten). *Why: `docker compose up -d`
  without any settings file, without ever losing a key.*
- The database password: in `DATABASE_URL`, else `DATABASE_PASSWORD`, else `SECRETS_DIR/db_password`; it is put
  into the URL percent-encoded. The app never generates it: the database needs it first, so `init` writes it
  (`DB_PASSWORD` from `.env` if set, else 32 random letters and digits), and PostgreSQL reads it through
  `POSTGRES_PASSWORD_FILE`. `gefuel admin` follows the same rules.
- `PUBLIC_URL` defaults to `http://localhost:8080`, with a warning at startup. The rule that the public development
  key works only on localhost is unchanged and applies to a key file too.
- The startup log names the source of each secret (variable, file, or generated with the advice to back it up),
  never a value.
- **Backups:** `secrets/` belongs to every backup next to the dumps; a dump restored with another `SECRET_KEY` has no
  working TOTP codes or recovery codes (`gefuel admin reset-totp` is the way back).
- The app keeps no state on disk; everything is in PostgreSQL. *Why: a backup is one dump.*

## 2. Repository layout

```
backend/            Cargo workspace
  crates/calc/      pure calculations (no I/O)
  crates/gefuel/    the server binary
  migrations/       sqlx migrations
  .sqlx/            query metadata for offline builds (committed)
  deny.toml         licence and advisory policy
frontend/           SvelteKit app
  messages/         de.json, en.json
  src/              routes, lib (api, calc, offline, ui), service-worker
  tests/            Playwright
testdata/calc/      shared test vectors (JSON) for the Rust and TypeScript calculations
deploy/
  compose.yaml      the install: init + app + db (+ backup profile); also a release asset
  compose.e2e.yaml  overlay for `./dev e2e` (no published port, quick health probes while starting)
  .env.example      settings of the install, grouped from "try it" to a full setup (release asset `env.example`)
  compose.dev.yaml  dev stack and tool containers
  docker/           Dockerfile (production), rust.dev.Dockerfile, node.dev.Dockerfile
.github/            workflows/
concept/            this concept
docs/               logos; wiki/: the pages of the GitHub wiki
dev                 the one helper script
scripts/            repo-check.sh (repo checks), browser-tests.sh (which browser tests run when), release-gate.sh (is the full check of this commit green?), wiki.sh (checks links, copies the wiki), smoke.sh (checks against a running server), upgrade-api.sh (the API side of `./dev upgrade-check`), restore-api.mjs (the same for `./dev restore-check`), no-networks.mjs (its look at the networks before it starts anything), readme-pictures.py (takes the pictures in docs/screenshots again, with invented data: before a release that changes what they show), hooks/pre-push (source of the installed git hook)
.env.example        every setting, with comments
CHANGELOG.md
```

### The `dev` script

Everything runs in containers; images are pinned (Rust 1.100.1, Node.js 26.15 LTS, PostgreSQL 18, Playwright 1.66.1).

| Command | Does |
|---|---|
| `./dev up` / `down` / `logs` | Dev stack: database, backend with reload, Vite dev server |
| `./dev check` | Fast: formatting, linters, type checks, `sqlx prepare --check`, i18n key parity, repo checks |
| `./dev test` | Unit and API tests (backend against a real PostgreSQL), frontend unit tests, frontend build |
| `./dev audit` | Dependency audit: `cargo deny check` (licences compatible with AGPL-3.0-or-later, advisories, sources; `backend/deny.toml`) and `npm audit --omit=dev` |
| `./dev image` | Builds the production image for this machine's architecture (tag `gefuel:dev`) |
| `./dev outdated` | Newer versions of crates, npm packages, base images and pinned actions (read-only, needs network) |
| `./dev e2e` | Builds the production image, starts `deploy/compose.yaml` with it in its own compose project, waits for health, runs `scripts/smoke.sh`, checks the container hardening (read-only, non-root, no capabilities) and runs the browser tests (below); `E2E_ONLY='<regex>'` limits them to `<file>:<project>` pairs, `E2E_LANES=2` runs them in two installs side by side, `E2E_REAL_LOOK=on` draws with the glass blur and all pixels of a phone, `E2E_SLOW=<number>` holds back every request by a random time (the same number gives the same times) and slows Chromium down, to find tests that depend on the moment |
| **`./dev ci`** | **The gate, must pass before a squash merge: `check` + `test` + dependency audit + image with smoke and hardening checks + `upgrade-check` + the browser tests that matter for the change (section 9). Stops at the first failure, `--keep-going` runs the rest** |
| `./dev ci --full` | The complete check: the same with every browser test on every size. GitHub runs it after every push, split into jobs (`./dev ci --job <name>`) |
| `./dev cargo` / `npm` / `psql` / `fmt` | Tools in their containers |
| `./dev upgrade-check [version] [image]` | The update from the previous release and the way back, with made-up data (section 4, "Migrations") |
| `./dev migrate-check <dump> [image]` | Restores a dump into a throwaway database, starts this checkout's image on it (which runs the migrations) and checks health, row counts and constraints (section 4, "Migrations"; real data stays local) |
| `./dev restore-check [image]` | A backup really comes back (0.20.0, section 4, "Migrations"): made with the backup service of `deploy/compose.yaml`, restored with the commands of `docs/wiki/Backups.md`. In the full check, not in the short one |
| `./dev queue` | Who has the machine-wide build lock and who waits (first come, first served); fails when someone waits longer than 30 minutes |
| `./dev hooks` | Installs the pre-push hook (copy of `scripts/hooks/pre-push`; a different existing hook is kept as `pre-push.bak`) |
| `./dev build` | Rebuilds the tool images (done on demand by `ci`) |

- The short gate is what one waits for before a push; the full check runs on GitHub after it. `main` may be red there
  until a fix is pushed, but no release can come from a commit without a green full check (section 9).
- On success with a clean working tree, `./dev ci` (short or `--full`) appends the checked tree hash (`git rev-parse HEAD^{tree}`) to
  `gefuel-ci-ok` in the git common directory (one line per tree, the newest 20, so worktrees can share it). With
  uncommitted changes it passes but records nothing. The `pre-push` hook (source versioned in `scripts/hooks/`,
  installed by `./dev hooks`) has two rules: only `main` and tags may be pushed (a tag named `vX.Y.Z` on a commit that is on GitHub's `main` already), and pushing `main` requires that the
  pushed commit's tree hash is on record. *Why: no unchecked commit becomes public.*
- Repo checks (`scripts/repo-check.sh`, host `sh` and `git`, no container): no secrets (private keys, token formats,
  passwords with real-looking values); no machine-specific strings (generic patterns for home paths and private
  IPv4 addresses, plus the git-ignored `.repo-check.local`, one regular expression per line, for real names and
  hosts); workflows: actions pinned by SHA, top-level `permissions:`, no `pull_request_target` (plus `actionlint`,
  run in `./dev check`); released migrations unchanged against the newest `v*` tag; every browser test file has its
  place in `frontend/tests/areas.txt`; no dead link in `README.md` and `docs/wiki/` (`scripts/wiki.sh check`, below);
  versions in `Cargo.toml`, `package.json` and `CHANGELOG.md` agree (`X.Y.Z-dev` with `[Unreleased]` in between
  releases). A line may carry `repo-check: allow`.

## 3. Backend

### Crates

| Crate | Contents | Why separate |
|---|---|---|
| `gefuel-calc` | Pricing, coupon, currency conversion, consumption. Depends only on `rust_decimal`, `time`, `serde` | Purity is enforced by the dependency list; float arithmetic is denied by a lint |
| `gefuel` | `main` (serve, `healthcheck`, `admin` subcommands), modules below | One binary |

Modules of `gefuel`: `config`, `error`, `web` (static files, headers, CSRF check), `auth` (password, session, totp,
oidc, lockout, setup), `access` (principals, vehicle roles, guards), `api` (one file per resource: `instance`, `me`,
`users`, `invitations`, `vehicles`, `fuel_stops`, `exchange_rates`, `export`), `db` (queries, grouped per table), `jobs`
(the job runner and the purge), `rates` (which exchange rates are there, when which file is fetched), `ecb` (fetching and
reading the ECB's files), `openapi`.

Workspace rules: edition 2024, `unsafe_code = "forbid"`, clippy warnings are errors, one version for the whole
workspace (the Gefuel version).

### Key crates

| Purpose | Crate | Version |
|---|---|---|
| HTTP | `axum`, `axum-extra` (cookies), `tower`, `tower-http` | 0.8.9, 0.12.6, 0.5.3, 0.7.1 |
| Runtime | `tokio` | 1.55 |
| Database | `sqlx` (postgres, migrate, macros, uuid, time, rust_decimal, rustls) + `sqlx-cli` in the dev image | 0.9.1 |
| Decimals | `rust_decimal` (serialised as strings) | 1.43.0 |
| Time, IDs | `time`, `uuid` (v7) | 0.3.55, 1.29.3 |
| JSON | `serde`, `serde_json` | 1.0.230, 1.0.157 |
| Errors, logs | `thiserror`, `tracing`, `tracing-subscriber` (JSON) | 2.0.21, 0.1.45, 0.3.24 |
| Passwords | `argon2` | 0.6.0 |
| TOTP | `totp-rs` | 6.0.0 |
| Secret encryption | `chacha20poly1305` | 0.11.0 |
| QR code of the TOTP set-up (modules only; the page draws them) | `qrcodegen` | 1.8.0 |
| OIDC | `openidconnect` | 4.1.0 |
| Outbound HTTP | the `reqwest` 0.12 that `openidconnect` uses (rustls) | *Why: one HTTP client, not two versions* |
| Mail (SMTP) | `lettre` (rustls, without `builder`) | 0.11.27 |
| Hashing, key derivation, random | `sha2`, `hmac`, `hkdf`, `rand`, `subtle` | 0.11.3, 0.13.0, 0.13.0, 0.10.5, 2.6.1 |
| Rate limiting | `governor` in our own small middleware | 0.10.4 |
| Proxy ranges | `ipnet` | 2.12.3 |
| ECB XML | `quick-xml` | 0.42.0 |
| OpenAPI | `utoipa`, `utoipa-axum` | 6.0.0, 0.3.0 |
| Policy | `cargo-deny` (advisories, licences, sources), BuildKit cache mounts (image build cache; no extra tool) | 0.22.3 |

- Known carry-over: `openidconnect` 4.1.0 still depends on `rsa` 0.9 (advisory RUSTSEC-2023-0071, a private-key
  timing leak). Gefuel only verifies signatures with public keys, so the advisory is ignored in `deny.toml` with
  that reason, and removed when upstream moves. Likewise `chrono` (RUSTSEC-2026-0543, unmaintained), which
  `openidconnect` needs for its token types. Both are reviewed again by the date in `deny.toml`.
- No validation, config or secret-wrapper crates: request types are parsed into domain types by hand
  (`TryFrom`), config is read by hand. *Why: fewer dependencies, and the rules are readable in one place.*

### Decisions

| Topic | Decision | Why |
|---|---|---|
| SQL | `sqlx::query!` / `query_as!` with committed offline metadata; never string-built SQL | Queries are type-checked at compile time and always parameterised |
| Errors | One `ApiError` enum; responses are `application/problem+json` with a stable `code` (snake_case) and, for validation, `errors: [{field, code}]` | Clients translate codes; no server text leaks into the UI |
| Internal errors | Logged with a request ID; the client gets `internal` plus that ID | No internals in responses |
| Input | JSON only (one route takes a picture), `deny_unknown_fields`, body limit 64 KiB, every field parsed into a bounded type | Validated input, small attack surface |
| Config | Environment only, read once at startup into `Config`; all problems are reported together, then exit | Fails fast and clearly |
| Secrets | Wrapped in a type whose `Debug` prints `[redacted]` | Cannot be logged by accident |
| Logging | JSON lines to stdout: request ID, method, route template, status, duration, user ID. Never bodies, query strings, cookies, `Authorization`, passwords, tokens. Failed logins log the client IP | Useful for operations and fail2ban, without secrets |
| Versioning | All routes under `/api/v1`; additive changes only within v1; a breaking change means `/api/v2` next to it | Native apps cannot be updated at once |
| OpenAPI | Yes, generated from code (`utoipa`), committed as `backend/openapi.json`, served at `/api/v1/openapi.json`; `./dev check` fails on drift; TypeScript types are generated from it (`openapi-typescript`) | API-first: one contract for the PWA and later native apps |
| API shape | Decimals and money as strings, timestamps RFC 3339 with offset, IDs UUID, lists paged by cursor | Exact numbers in every client |
| Jobs | Tokio tasks inside the app, each guarded by a PostgreSQL advisory lock | No scheduler container |
| Job runs | One transaction that holds the lock, so it ends with it, whatever happens. A failed or crashed run is logged (error code, never a row) and repeated after 30 minutes at the latest; at shutdown a run is broken off and rolled back | Two instances never do the same work at once; a job never takes the app down and leaves nothing half done |

### Settings (`.env.example`)

`PUBLIC_URL` (default `http://localhost:8080`), `DATABASE_URL`, `DATABASE_PASSWORD` (optional, when the URL has
none), `SECRET_KEY` (32 random bytes, base64; required unless `SECRETS_DIR` is set; the public development key of
`.env.example`, recognised by its bytes, is refused unless `PUBLIC_URL` is on `localhost`, `127.0.0.1` or
`[::1]`), `SECRETS_DIR` (generated `secret_key`, `db_password`; see section 1), `BIND_ADDR`, `TRUSTED_PROXIES`,
`INITIAL_ADMIN_PASSWORD` (optional), `OIDC_ISSUER`, `OIDC_CLIENT_ID`, `OIDC_CLIENT_SECRET`, `OIDC_NAME`,
`OIDC_SIGNUP` (`invited` default: only an invitation creates an account through the provider; `open`: an unknown
identity gets a new account at its first sign-in, username suggested from `preferred_username` or `email`), `FX_PROVIDER` (`ecb` default, `none`), `MAP_PICTURE`, `MAP_DIR`, `MAP_SOURCE`, `STATIONS_FILE` (section 10),
`SMTP_HOST`, `SMTP_PORT`, `SMTP_SECURITY`, `SMTP_USERNAME`, `SMTP_PASSWORD`, `MAIL_FROM`, `TELEGRAM_BOT_TOKEN` (section 4, "Mail, Telegram and Discord"),
`SOURCE_URL` (section 8, "Source code"), `LOG_LEVEL`, `LOG_FORMAT`,
`STATIC_DIR`. The compose file adds `GEFUEL_VERSION`, `GEFUEL_IMAGE`, `DB_PASSWORD`, `GEFUEL_BIND`, `GEFUEL_PORT`,
`GEFUEL_SUBNET`, `GEFUEL_INTERNAL_SUBNET`, `POSTGRES_PATH`, `MAP_PATH`, `BACKUP_PATH`, `BACKUP_HOUR`, `BACKUP_KEEP_DAILY` and `BACKUP_KEEP_MONTHLY` (in
`deploy/.env.example`, grouped from "try it" to a full setup). None of them is required.

## 4. Data

### Rules

| Topic | Decision | Why |
|---|---|---|
| Money, litres, km, rates | `NUMERIC` in PostgreSQL, `rust_decimal::Decimal` in Rust, strings in JSON, our own BigInt fixed-point type in TypeScript. No floats anywhere | Numbers must be trusted |
| Rounding | Half away from zero ("commercial"), once, at the defined step | What receipts do |
| Currency | ISO 4217 code; a table in code gives the number of decimals (default 2) | CHF/EUR have 2, others 0 or 3 |
| Timestamps | `timestamptz` for instants. A fuel stop and a cost also store `local_date` and `utc_offset_minutes` as entered | "Monday's stop" stays on Monday for every viewer; periods and exchange rates use the local date |
| IDs | UUIDv7 everywhere (`DEFAULT uuidv7()`). Fuel stops, costs and plans accept a client-generated UUIDv7 | Sortable, no enumeration, idempotent offline creates |
| Delete | Vehicles, fuel stops, costs and plans are soft-deleted (`deleted_at`), purged after 30 days by a job. Everything else is deleted for real | Undo for irreplaceable data; no data kept longer than needed |
| Concurrent edits | `version` column on vehicles, fuel stops, costs and plans; an update sends the version it read, a mismatch returns 409 with the current row | Two people share a vehicle |
| Derived values | Stored at write time by the server (`pump_total` or `pump_price_per_l`, `paid_total`, `paid_total_vehicle`); consumption is never stored, always computed from the ordered stops | Sums are simple; out-of-order edits need no repair |
| Units | Stored in km and litres only; other units are converted at the edge later | One canonical form |

### Migrations

- `sqlx` migrations in `backend/migrations/`, embedded in the binary, run at startup under sqlx's lock, forward only.
- A released migration file is never edited (a repo check compares against the last release tag).
- **The previous release must stay startable.** A release may only add (tables, nullable or defaulted columns,
  indexes) or relax. Dropping, renaming or tightening something the previous release uses waits one release.
  From 0.2.0 on the migrator ignores applied migrations it does not know (`set_ignore_missing(true)`; it logs one
  warning that the database is newer), so the older binary starts on the newer schema. A known migration with a
  changed checksum still stops the start.
- Exception: releases 0.1.0 to 0.1.3 lack that setting and stop with "previously applied but is missing in the
  resolved migrations". Going back from 0.2.0 to them needs the dump from before the update. `./dev upgrade-check`
  expects exactly this refusal for exactly these versions (and that the schema itself still suits them), names it in
  its result line, and fails on anything else.
- Leftovers of 0.1.x, from before "car" became "vehicle": `users.default_car_id`, `invitations.car_id` and the
  invitation kind `car`. No release ever wrote them; nothing reads them. They are dropped in 0.3.0 at the earliest, once
  the release before (0.2.0) no longer knows them.
- **A value the previous release does not know** goes into a new column, not into an old one, when that release would
  stumble over it. Example, the finer vehicle types of 0.3.0: `vehicles.vehicle_type` keeps the five values of 0.2.0,
  the new nullable `vehicle_kind` holds the finer one, and a `CHECK` ties each to its `vehicle_type` (`car`: `compact`,
  `sedan`, `estate`, `suv`, `convertible`, `minivan`, `pickup`; `van`: `camper`; `other`: `truck`, `tractor`). The type
  shown is `COALESCE(vehicle_kind, vehicle_type)`. When 0.2.0 edits such a vehicle and leaves its type alone, the finer
  one stays; when it chooses another type, a trigger drops the finer one, so the last choice counts.
  The two columns can become one in 0.4.0 at the earliest.
- CI proves it from the second release on (`./dev upgrade-check`, part of `./dev ci`; the previous release
  is the newest `vX.Y.Z` tag in the history of `HEAD` that is not the version in preparation): the published image of
  the previous release starts on an empty database and gets made-up data through its API (admin, second user, an open
  and a used invitation, a vehicle, which each release then edits); the new image starts on the same database, then the previous image again. After each start:
  health, sessions from before, new sign-ins and the data; after the update also row counts and constraints. The
  app runs with `FX_PROVIDER=none` there and in every other check, so none asks the ECB. A missing tag or image is a failure, never a skipped check.
- Before a release, migrations run on a copy of real data (`./dev migrate-check`, see [operations.md](operations.md)).
- Both checks compare the number of rows of every table from before the update. A migration that adds or removes rows
  in an existing table on purpose, or drops a table, says so in a comment line of its own, one per table:
  `-- migrate-check: rows may change: <table>`. Only `audit_log` may grow without it (the app writes to it).
- Both run in containers without any network (app and checks share the database container's `localhost`), with memory
  limits and no published port; containers and data are removed at the end, also after a failure or Ctrl-C.
- **A backup must come back (`./dev restore-check`, 0.20.0).** In the full check on GitHub (job `checks`), so before every release; not in the short check, because hardly a change touches it.
  The install of `deploy/compose.yaml` runs with an overlay that takes its networks away (`deploy/compose.restore.yaml`); before the first start the check reads what Compose makes of both
  (`scripts/no-networks.mjs`) and stops if a service has a network or one would be made. Compose gets none of the caller's variables, so an exported `BACKUP_PATH` cannot lead to real dumps. It gets made-up data through the API: a user with a second factor, a push device
  (its address is sealed), a shared vehicle with stops and a cost, and two made-up stations. The install's own backup service writes the dump; then the database folder is emptied, `secrets/` and `backup/` stay, and a new
  database starts. The commands for the dump and the restore are read from `docs/wiki/Backups.md` and run as they stand. *Why: so the page cannot go wrong unnoticed.* Checked: the same number of rows in
  every table and nothing left of the new database; healthy; sign-in with password and code; the session from before; the sealed address opens; the stations are back from the image's file though
  not in the dump. Then once more with another `SECRET_KEY`: passwords and data are fine, codes and recovery codes are refused, and `gefuel admin reset-totp` helps.
- **A new major version of PostgreSQL** is a dump and a restore by hand (`docs/wiki/PostgreSQL-Upgrade.md`). The database image refuses to start when it finds the folder of an older version, and touches nothing.
  *Why not by itself: the change needs a dump somebody has looked at, and the versions cannot read each other's folder.* The steps, and the way back, were tried from 18.7 to 19.0 on 2026-12-30.
  They begin by bringing the reader to one state, whether the new `compose.yaml` was fetched before or not, and keep the old one under a name of its own (`compose-postgres-18.yaml`): `compose.yaml.old` is overwritten by the next update.
  A release that changes the major version in `compose.yaml` says so first thing in its notes.

### Schema (M0 + M1)

All tables have `created_at`; mutable ones `updated_at`. `text` columns have length checks. FK = foreign key.

**M0**

| Table | Columns (key ones) | Notes |
|---|---|---|
| `instance_settings` | single row: `instance_name`, `setup_completed_at`, `default_language`, `default_currency`, `password_login` (`all`, `break_glass`), `invite_new_users` (`admins`, `everyone`), `share_from_list` (default false), `share_by_link` (default true), `fuel_price_links` (default true: the page with links to fuel price services), `costs_enabled` (0.10.0, default true: new costs can be logged), `station_finder` (0.11.0, default false: the page for finding stations), `map_picture` (`none` default, `own`, `osm`; section 10) | Typed columns, not key/value |
| `users` | `id`, `username` (unique; ASCII `[a-z0-9._-]`, 1 to 64 characters, stored lower-case, database `CHECK`), `display_name`, `email` (optional), `password_hash` (null = single sign-on only), `must_change_password`, `is_admin`, `language`, `color_mode`, `default_currency`, `default_vehicle_id`, `password_changed_at`, `disabled_at`, `news_seen` (0.6.0, see "What's new"), `install_hint_closed_at` (0.6.0, see "Installing as an app"), `form_fields` (jsonb, 0.7.0, see "The fields each user chooses"), `board` (jsonb, 0.17.0, see "The tiles each user chooses"), `history_columns` (jsonb array, 0.22.0, null: the standard; the IDs of the chosen columns of the history as a table, read and refused by the same rules as the tiles; widths are kept on the device only), `costs_hidden` (0.10.0, default false: the app does not offer costs), `time_zone` (0.12.0, IANA name, null: UTC), `lead_days`, `lead_km` (0.12.0, how early to remind, null: 30 and 1000), `last_active_at` (set by a trigger when an active session is created or seen; for the admin user list; does not touch `updated_at`, which follows changes to the account columns only) | No email needed for the MVP |
| `auth_identities` | `id`, `user_id` FK, `issuer`, `subject`, unique (`issuer`, `subject`), `display_label` (`preferred_username` or `email` of the last ID token, display only), `last_login_at` | OIDC links; several per user possible |
| `sessions` | `id`, `token_hash` (SHA-256, unique), `user_id` FK cascade, `state` (`active`, `totp_pending`), `auth_method`, `authenticated_at`, `last_seen_at`, `idle_expires_at`, `absolute_expires_at`, `user_agent` (shortened), `password_failures` (wrong current passwords at a password change), `code_failures` (wrong codes while `totp_pending`) | No IP stored |
| `login_failures` | `id`, `username_hash` (SHA-256 of the canonical username, or of `user:<id>` for password changes), `client_network` (IPv4 address or IPv6 /64), `at` | One row per failed (or still running) attempt; kept one day |
| `login_known_networks` | `user_id` FK cascade, `network_hash` (SHA-256 of the network), `last_success_at` | Networks with a successful login; kept 90 days; no plain IP stored |
| `login_flows` | `state_hash`, `browser_hash` (hash of the flow cookie), `nonce`, `pkce_verifier`, `return_to` (`/`, `/settings`, `/setup`, `/admin`, `/invite`), `purpose` (`login`, `link`, `reauth`, `signup`), `user_id` (the signed-in user of `link` and `reauth`), `invitation_id`, `signup_username`, `signup_display_name` (only `signup`: the invitation and the chosen names, checked again at the callback), `expires_at` (10 min) | One row per running OIDC login; taken (deleted) at the callback, so a state works once |
| `totp_credentials` | `user_id` PK, `secret_enc` (format version byte, nonce, ciphertext), `confirmed_at` (null: set-up not confirmed yet), `last_used_step`, `failed_codes` (wrong codes since the last accepted one) | Secret encrypted with `SECRET_KEY` |
| `totp_recovery_codes` | `id`, `user_id` FK, `code_hash` (HMAC-SHA-256 under a key derived from `SECRET_KEY`), `used_at` | 10 single-use codes |
| `invitations` | `id`, `token_hash`, `kind` (`instance`, `vehicle`), `vehicle_id`, `role`, `note` (who it is for, optional, 100 characters), `created_by`, `expires_at`, `accepted_at`, `accepted_by`, `revoked_at` | Token only as hash |
| `audit_log` | `id`, `at`, `actor_user_id`, `action`, `target_type`, `target_id`, `detail` (jsonb, no secrets) | Logins, role and sharing changes, admin actions |

**M1**

| Table | Columns (key ones) | Notes |
|---|---|---|
| `vehicles` | `id`, `owner_id` FK users (`ON DELETE RESTRICT`), `name` (1 to 100), `vehicle_type` (`car` (default), `motorbike`, `moped`, `van`, `other`), `vehicle_kind` (the finer type below it, null for none; see Migrations), `fuel_type` (`petrol`, `diesel`, `lpg`, `cng`, `other`), `fuel_type_other` (1 to 50, only with `other`), `tank_capacity_l` NUMERIC(6,2) (> 0, <= 1000), `currency`, `purchase_date` (from 1886-01-01), `purchase_odometer_km` NUMERIC(8,1) (>= 0), `purchase_full_tank` (default false, 0.9.0), `import_id` (the import that created it, null for none, 0.9.0), `archived_on`, `archived_at`, `archive_reason` (`sold`, `scrapped`, `other`), `archive_odometer_km`, `sale_price` NUMERIC(12,3) (>= 0, only with `sold`; all five null while in use, 0.15.0), `version`, `deleted_at` | Exactly one owner, by schema. `electric` joins with kWh support. `distance_unit` and `volume_unit` join when other units come (section 13) |
| `vehicle_plates` | `id`, `vehicle_id` FK cascade, `plate` (1 to 20; trimmed, runs of spaces as one, capitals), `note` (1 to 100), `position` (0 to 99), unique (`vehicle_id`, `plate`) | Several plates per vehicle, at most 10 (checked by the app); positions are kept gap-free |
| `vehicle_members` | `vehicle_id` FK cascade, `user_id` FK cascade, `role` (`member`, `read_only`), `invited_by` (FK, set null); PK (`vehicle_id`, `user_id`) | The owner is never in this table: triggers refuse such a row and a transfer to a member who was not removed first |
| `vehicle_access` (view) | `vehicle_id`, `user_id`, `role` (`owner`, `member`, `read_only`), `archived` (0.15.0) | The owners from `vehicles` plus `vehicle_members`, deleted vehicles left out. The one definition of who sees which vehicle; `VehicleAccess`, the vehicle list and the default vehicle read it |
| `archived_defaults` (since 0.15.0) | PK (`vehicle_id`, `user_id`), both FK cascade; `instead` FK vehicles (set null) | Whose default vehicle an archived one was, and which they had right after |
| `fuel_stops` | see below | |
| `costs` (since 0.10.0) | `id`, `vehicle_id` FK cascade, `create_hash`, `occurred_at`, `local_date`, `utc_offset_minutes`, `category` (`CHECK`), `title`, `vendor`, `amount` NUMERIC(12,3) (>= 0), `currency`, `fx_rate`, `fx_source`, `fx_rate_date`, `amount_vehicle`, `odometer_km`, `period_from`, `period_until`, `warranty_until`, `warranty_km`, `tags`, `note`, `created_by`, `updated_by`, `version`, `deleted_at` | Amount, currency, rate and amount in the vehicle's currency: all or none (`CHECK`). See "Costs" below |
| `plans` (since 0.12.0) | `id`, `vehicle_id` FK cascade, `create_hash`, `kind` (`task`, `contract`), `category` (as for costs), `title`, `due_date`, `due_day`, `due_km`, `repeat_months`, `repeat_km`, `repeat_from` (`done`, `schedule`), `lead_days`, `lead_km`, `amount`, `currency`, `auto_log`; contracts only: `provider`, `contract_number`, `term_start`, `term_end`, `term_day`, `notice_months`, `renew_months`; `owner_only`, `last_done_date`, `last_done_km`, `ended_at`, `dates_set_at`, `rest_from`, `rest_until` (0.15.0, see "Archive"), `created_by`, `updated_by`, `version`, `deleted_at` | `due_day` and `term_day` keep the day that was typed, so the 31st comes back after a February. The notice deadline is computed, never stored. See "Plans, reminders and inbox" below |
| `plan_access` (view, 0.12.0) | `plan_id`, `vehicle_id`, `user_id`, `role` | Who may know of a plan: `vehicle_access`, and of an `owner_only` plan the owner alone. The one place that decides it |
| `plan_completions` (since 0.12.0) | `cost_id` PK FK cascade, `plan_id` FK cascade, `automatic`, `applied`, what was due before (`due_date`, `due_day`, `due_km`, `last_done_date`, `last_done_km`) and after (`next_date`, `next_km`, `ended`); unique (`plan_id`, `due_date`) where automatic | The cost that completed a plan, for the undo. *Why not columns of `costs`: the previous release keeps the table it knows, and the audit log must not hold dates of a plan* |
| `plan_snoozes` (since 0.12.0) | PK (`plan_id`, `user_id`), `until` | "Remind me later", per person |
| `vehicle_photos` (since 0.23.0) | `vehicle_id` PK, FK cascade; `version` (UUID, another one with every picture), `picture` (JPEG, at most 512 KiB, `CHECK`), `created_at` | In the database, so the container stays read-only and a dump is a full backup. Apart from `vehicles`, so no list reads a picture; see "The photo of a vehicle" |
| `vehicle_boards` (since 0.18.0) | PK (`vehicle_id`, `user_id`), both FK cascade; `board` (jsonb object) | A person's own tiles for one vehicle; a row only where they chose, see "The tiles each user chooses" |
| `vehicle_notifications` (since 0.12.0), `vehicle_reminders` (view) | PK (`vehicle_id`, `user_id`), `enabled`; the view adds the default | A row only where someone chose; else the owner gets the reminders and nobody else |
| `reminders_sent` (since 0.12.0) | unique (`user_id`, `plan_id`, `subject`, `due_date`, `due_km`), nulls not distinct; `stage` (1 early, 2 due, 3 overdue), `sent_at` | One row per occurrence with the highest stage told: each stage once, never back |
| `inbox_entries` (since 0.12.0), `inbox_visible` (view, 0.15.0), `inbox_readable` (view) | `id`, `user_id` FK cascade, `kind`, `vehicle_id` FK set null, `plan_id`, `cost_id` FK cascade, `subject`, `due_date`, `due_km`, `stage`, `actor_id`, `role`, `vehicle_name` (only `access_removed`), `device_name` (only `channel_stopped`, 0.13.0), `channel` (which one was added or has ended, 0.14.0; null: push messages), `version`, `created_at`, `updated_at`, `read_at`, `resolved_at` | IDs, not texts. The view leaves out what its person may not read now; list and count both use `inbox_visible`. `inbox_readable` is as release 0.14.0 reads it: without the kinds of 0.15.0, which it would count without listing them, and with the reminders of archived vehicles |
| `push_devices` (since 0.13.0) | `id`, `user_id` FK cascade, `session_id` FK cascade, `endpoint_hash` (SHA-256, unique), `sealed`, `user_agent`, `language`, `last_sent_at`, `attempts`, `refusals`, `next_attempt_at`, `paused_at` | A browser with push messages. `sealed`: address and keys, encrypted with `SECRET_KEY`, bound to the person and the address |
| `push_outbox` (since 0.13.0) | PK (`device_id`, `entry_id`), both FK cascade; `created_at` | What a device has not been told yet; no texts |
| `notify_channels` (since 0.14.0) | `id`, `user_id` FK cascade, `kind` (`mail`, `telegram`, `discord`), unique (`user_id`, `kind`); `sealed`, `sealed_name`, `language`, `confirmed_at`, `code_hash`, `code_expires_at`, `code_attempts`, and `last_sent_at`, `attempts`, `refusals`, `next_attempt_at`, `paused_at` as for devices | Reminders by mail, Telegram, Discord. `sealed`: address, chat ID or webhook, encrypted with `SECRET_KEY`, bound to the person and the kind; `sealed_name`: what its owner knows it by, likewise. Either confirmed or waiting for a code (`CHECK`) |
| `channel_outbox` (since 0.14.0) | PK (`channel_id`, `entry_id`), both FK cascade; `created_at` | As `push_outbox` |
| `imports` (since 0.9.0) | `id` (UUIDv7 from the client, `CHECK`), `user_id` FK users (set null), `file_kind` (`csv`, `xlsx`, `ods`), `created_at` | One import. No file name and no text of the file |
| `import_vehicles` (since 0.9.0) | `import_id` FK cascade, `vehicle_id` FK cascade, `position`, `fuel_stops` (how many were stored), `undone_at`; PK (`import_id`, `vehicle_id`) | Its part on each vehicle: undone one by one, because the owner of a vehicle may undo that part alone |
| `exchange_rates` (since 0.4.0) | `rate_date` (from 1999-01-04), `currency` (never EUR), `eur_rate` NUMERIC(18,8) (> 0), `fetched_at`; PK (`rate_date`, `currency`) | Units of the currency per 1 EUR, as published. Public data, no reference to or from other tables |

`fuel_stops`:

| Column | Type | Rule |
|---|---|---|
| `id` | uuid | Client- or server-generated UUIDv7 (`CHECK`) |
| `vehicle_id` | uuid FK cascade | |
| `create_hash` | bytea, nullable | SHA-256 of the checked create request, to recognise a repeat (below); null for imported stops |
| `import_id` | uuid FK, set null | The import it came with; null for a typed stop (0.9.0) |
| `occurred_at`, `local_date`, `utc_offset_minutes` | timestamptz, date, smallint | Kept to the microsecond; from 1886, not more than one day in the future (checked by the app); offset -12:00 to +14:00; `local_date` must be the date of `occurred_at` at that offset (`CHECK`) |
| `odometer_km` | NUMERIC(8,1), nullable | >= 0. Null only when the user marks it unknown (a stop added later); the form asks for it otherwise |
| `trip_a_km`, `trip_b_km` | NUMERIC(7,1), nullable | >= 0 (0.7.0). The trip meters as read; nothing that follows from them is stored |
| `is_full` | boolean | Default true |
| `missed_previous` | boolean | Default false; set by the user only: a fuel-up before this stop was not logged |
| `volume_l` | NUMERIC(7,3) | > 0 |
| `price_entry` | `total` or `unit` | Which price the user typed; that one is authoritative |
| `pump_total` | NUMERIC(12,3) | >= 0, in the stop's currency; 0: free (0.15.0), then so is `pump_price_per_l`, nothing was paid and there is no coupon (`CHECK`) |
| `pump_price_per_l` | NUMERIC(9,3) | >= 0 |
| `coupon_per_l` | NUMERIC(7,4), nullable | > 0 when set |
| `paid_total` | NUMERIC(12,3) | >= 0, derived or typed |
| `paid_entry` | `calculated` or `typed` | Typed: stored unchanged, 0 or more; may be above `pump_total` (since 0.7.0). Calculated: at most `pump_total` (`CHECK`) |
| `currency` | char(3) | |
| `fx_rate`, `fx_source`, `fx_rate_date` | NUMERIC(18,8), (`same`, `ecb`, `manual`), date | Vehicle currency per 1 unit of stop currency; `same` is always 1; the date is set for `ecb` only |
| `paid_total_vehicle` | NUMERIC(12,3) | >= 0, and 0 only when `paid_total` is (`CHECK`). Derived: what statistics use |
| `fuel_type`, `fuel_type_other` | nullable, text (1 to 50) | Override of the vehicle's; the typed name only with `other` (`CHECK`) |
| `station_name`, `station_lat`, `station_lon`, `station_osm_id` | text (1 to 100), NUMERIC(9,6) x2, text (1 to 64); all nullable | A name, a pin or both. Latitude and longitude both or neither; `station_osm_id` (`node/1`, `way/1`, `relation/1`; since 0.8.0) is that of a station taken over from the map, only with a name |
| `tags`, `note` | text[] (max 10, each 1 to 30), text (1 to 1000, line breaks allowed) | Tags: trimmed, runs of spaces as one, repeated ones (ignoring case) dropped |
| `created_by`, `updated_by`, `version`, `deleted_at` | FK users, set null | Index (`vehicle_id`, `occurred_at`) where not deleted |

Since 0.8.0 also `stations`, `places` and `station_data`, since 0.19.0 `station_motorway`: public data of OpenStreetMap that comes with the image, see section 10. Nothing
refers to them, and the nightly dump leaves their rows out.

`fuel_stops` does not refer to `exchange_rates`: a stop keeps its own copy of the rate and its date. *Why: nothing that
is fetched later can change a saved stop.*

**Writing fuel stops** (`/vehicles/{vehicle_id}/fuel-stops`, decided 2026-12-21)

- Every write (create, edit, delete, restore) first locks the vehicle's row and checks the role again on it. A change
  of the vehicle's currency locks the same row and then counts the stops. *Why: the currency lock and the odometer
  order depend on several rows; two requests at once must not pass both checks.*
- Deleted stops count for the currency lock until they are purged. *Why: they can be restored, and their stored
  rates point to the currency they were saved with.*
- The client sends only what was typed: `price_entry` with that one price, `paid_total` only with `paid_entry =
  typed`. A derived value is refused (`not_allowed`, or as an unknown field), not silently ignored. `odometer_km`
  must be sent; `null` says "unknown".
- Create with an ID, compared by `create_hash` (what was typed, in one form: `45.50` is `45.5`), so an edit since
  does not turn a late retry into a conflict:

| The ID belongs to | Answer |
|---|---|
| no stop | 201, or an error; nothing is stored then and the ID can be used again |
| the user's own stop on this vehicle, same request | 200 with the stop as it is now; nothing changes, and the rules that depend on other stops are not checked again |
| the user's own stop on this vehicle, other request | `409 stop_exists`: read it and edit it |
| the user's own stop on this vehicle, deleted | `409 stop_deleted` (whatever the request) |
| any other stop (another vehicle or another user, deleted or not) | `409 id_taken`, always the same answer, nothing about the stop |

- Edit: replaces all fields, `version` as for vehicles; nothing changed means no new version and no audit entry. The
  exchange rate stays (also when the date changes) unless another one is typed, the stop's currency changes, or the
  client asks for the ECB rate of the stop's date (`refresh_fx_rate: true`, which also gives up a typed rate; together
  with `fx_rate` it is refused: `not_allowed`).
- **A field added later** (0.7.0, the trip meters): left out of an edit it stays as it is, `null` empties it. *Why: an app that is
  still open from before the update edits a stop without knowing the field, and must not delete what somebody else entered.* The
  older optional fields keep their rule (left out = emptied). In `create_hash` such a field counts only when it has a value, so a
  repeat of an older request stays a repeat. `station_osm_id` (0.8.0) follows the same rule, but left out it stays only as long as
  the place stays: at another place it is another station. The app sends a trip meter with a new stop only when one is entered, so that a stop
  without one can still be sent after going back to 0.6.1.
- Restore undoes a delete until the purge; it checks the odometer order again (`409`, the stop stays deleted) and is
  harmless on a stop that is not deleted.
- **Deleting with a gap** (decided 2026-12-23): `DELETE` takes `on_gap`, which says what to do when the deletion would
  distort the consumption (section 5, "Deleting a stop").
  - Left out: delete, whatever it does to the consumption, as up to 0.4.0. *Why: old clients keep working, and it is
    also the answer "just delete".*
  - `ask`: `409 consumption_gap` with `next_stop` (ID, `version`, `local_date`: the stop that would get the mark) and
    nothing changed; without a gap the stop is deleted at once. *Why no separate question first: the usual deletion stays
    one request, and the answer cannot be out of date, because it is found under the lock.*
  - `mark` with `next_stop` and `next_version`: deletes and sets `missed_previous` on that stop, in one transaction. If
    it is not that stop in that version any more, `409 consumption_gap` names the one it is now. If there is no gap any
    more, it only deletes.
  - Two audit entries: `fuel_stop_deleted`, and `fuel_stop_updated` with the field `missed_previous` for the marked stop.
- **Undoing it**: a restore also takes back the mark its deletion set, in the same transaction, and only that one: the
  mark is recognised by the marked stop's `updated_at`, which equals the deleted stop's `deleted_at` (both are the time
  of their common transaction). Any change of the marked stop since then moves its `updated_at`, and the mark stays.
  *Why so: it needs no column and nothing from the client, so it also works when the answer to the deletion got lost.
  When in doubt the mark stays: a stretch without a value is better than a wrong one.*
- The list is ordered like the calculations, newest first, 50 per page unless `limit` says otherwise; the cursor is the last stop's ID and keeps
  working when that stop is deleted. Consumption is calculated from all stops of the vehicle for every answer.
- Audit entries (`fuel_stop_created`, `_updated`, `_deleted`, `_restored`) hold the stop's and the vehicle's ID and
  the names of changed fields.

**Costs** (`/vehicles/{vehicle_id}/costs`, 0.10.0): the rules of the fuel stops, by the same code where the thing is the same.

| Route | Needs | Does |
|---|---|---|
| `POST /costs` | write | Create, repeatable with the client's ID: the table above with `cost_exists` and `cost_deleted` |
| `GET`, `PUT`, `DELETE /costs/{cost_id}`, `POST /costs/{cost_id}/restore` | read; write | As for a stop, without `on_gap` |
| `POST /costs/batch` | write | `delete` or `restore` 1 to 200 costs, one result each (section 5, "Several stops at once"); nothing is ever `refused` |
| `GET /costs/years` | read | Section 5, "Summary and month totals" |
| `GET /history`, `GET /history/months` | read | Stops and costs in one list, and its months (below) |
| `GET`, `POST /export-costs.csv` | read | All costs, or those of a selection (`X-Exported-Costs`) |

- `amount` must be sent; `null` says "no amount recorded". Then no currency and no rate are kept, and a later amount in a foreign currency
  needs a rate again.
- **Odometer**: checked against the stops of other days when it or the time is typed (`409 odometer_out_of_order`), not when something else
  is edited and not at a restore. *Why: a stop saved since may contradict it, and that must not keep anybody from correcting an amount or
  undoing a deletion.* `odometer_fits` in the answer tells, calculated for every answer.
- **Limit**: see "Limits per account" (`409 too_many_costs`).
- **The admin's switch** (`costs_enabled`): `403 costs_off` for a new cost, checked after the repeat, so an answer that got lost is still
  given. Everything else works as before. *Why: a switch must not make data unreachable or change totals.* The personal switch
  (`costs_hidden`, `PATCH /me`) is only told to the app.
- **The vehicle's currency** is locked by costs as by stops (`409 currency_locked`). A trigger on `vehicles` refuses the change too. *Why
  in the database as well: release 0.9.0 starts on this schema and asks for stops only.* It also purges vehicles without knowing
  costs; the foreign key takes them along. One thing it cannot know: undoing an import there deletes a vehicle the import created also when it
  has costs (soft, for 30 days); from 0.10.0 on a cost keeps such a vehicle.
- **The history** has one order for all entries: `occurred_at`, at the same instant stops before costs, stops in their own order, costs by ID;
  the list is that, newest first. Paging goes by the place of the last entry, whose cursor names kind and ID (`cost.<id>`), so nothing comes
  twice or is lost when the kinds are mixed or the entry is deleted meanwhile. Filters: `kind` (`all`, `fuel`, `costs`, and since 0.12.0 `parts`: costs of the categories part and tyres, and any with a warranty), `year`, `q` (for costs
  the title, vendor, note and tags). `matching`, `years` and the months follow the filter as in the list of stops, which stays as it is
  for the released app.
- **The stops of a station** (0.24.0): `station` with the ID of a stop (`last_stop_id` in `/stations` and `/stats/stations`) leaves the fuel stops at its station, and no costs. What is one station is decided by
  `src/stations.rs`, as everywhere. *Why a stop's ID: a station is worked out from the stops and has no ID of its own; its name is not enough, chains have many of one name.* The answer names the station (`station`); it is null when the stop
  is unknown, on another vehicle or names none, and then nothing matches. A stop that is deleted still stands for its station until it is purged. *Why: otherwise deleting the newest stop in this very list would empty it.*
- Audit entries: `cost_created`, `_updated`, `_deleted`, `_restored`, with IDs and names of fields only. A payment the app writes has
  no actor.

**Plans, reminders and inbox** (0.12.0). A plan is something that comes due; a cost completes it.

| Route | Needs | Does |
|---|---|---|
| `GET /plans` | read | All plans the user may know of, ended ones too, by the day they come due; and the odometer with its estimate. Not paged: at most 500 |
| `POST /plans` | write | Create, repeatable with the client's ID (`plan_exists`, `plan_deleted`, `id_taken`) |
| `GET`, `PUT`, `DELETE /plans/{plan_id}`, `POST /plans/{plan_id}/restore` | read; write | As for a cost. `kind` stays |
| `PUT`, `DELETE /plans/{plan_id}/snooze` | read | "Remind me later" for oneself, up to a year |
| `POST /costs` with `completes` (`plan_id`, `version`) | write | The cost and the plan that moves on, in one transaction. `amount` `null`: done without a cost |
| `PUT /reminders` | read | One's own switch for the vehicle; the vehicle tells it as `reminders` |
| `GET /inbox`, `GET /inbox/count`, `POST /inbox/seen` | signed in | One's own inbox; not below a vehicle |

- **A plan for the owner only** does not exist for anybody else. Reading, editing, deleting, restoring and putting off answer `404 not_found`
  as for an ID that was never given, `completes` answers `unknown`, a client ID it has taken `id_taken`. It is in no list and no backup of others.
  Only the owner sets the mark (`owner_only`: `not_allowed`); without a word it is on for a contract the owner makes. The costs that completed it are
  ordinary costs for the others: no `plan`, and `automatic` is false. A payment the app writes for it carries neither title nor vendor, because everyone sees the cost.
- **`completes` names the plan's version.** *Why: two people who tick off the same service at once must move it on once.* The second gets `409
  plan_changed`; an ended plan or one with nothing due `409 nothing_due`.
- **Undo.** Deleting the cost moves the plan back, restoring it moves the plan on again, another date or odometer of the cost works out the next one
  again. Each only while the plan stands where that cost put it: a later completion or an edit by hand wins. With several costs the order of the undos
  does not matter once all are undone or back (`plans::settle`); with only the later one of two back, the plan stands where the earlier one found it. A payment the app wrote moves nothing back: it would write it again.
- **"Remind me later"** holds every reminder of the plan until that day, but not a notice deadline that would be over by then. *Why: missed, it costs another term.*
- **Editing** what is due ends everybody's "remind me later" and removes open entries about the old date. An ended plan opens again with another due date or term.
- **Costs switched off** for the instance: no new plans and no completing (`403 costs_off`), the hourly job does nothing. Plans that are there can be read,
  changed, deleted and restored; the inbox stays readable. Switched on again, the job catches up. Whoever has hidden costs for themselves gets no entries about plans and payments; the API answers the same.
- **"Today"** is the day in the user's `time_zone` (`PATCH /me`), on the server. *Why not from the client as for the summary: the list, the reminders and the entries must agree.*

**The hourly job** (`reminders::run`, first a minute after a start): one transaction per vehicle, with the vehicle locked as for every write.

1. Writes the payments of `auto_log` plans that are due where the owner is, each on its day at noon (today: now), and moves the plan on; missed ones too, at
   most 60 per plan and run. Without an exchange rate, or when the vehicle or its owner has as many costs as possible, the payment waits; two days later people are told that it is due.
2. Moves `term_end` of a contract that renews itself on, or ends the contract, once no payment up to the end is open. The entries about its notice deadline are resolved. Payments after the end of one that does not renew are none.
3. Tells everyone with reminders on, whose clock says 09:00 to 20:00, the highest stage each plan has reached (section 5, "Plans").

- An archived vehicle is left out, by the list the job starts from and again under the vehicle's lock ("Archive" below).
- The mark in `reminders_sent` and the entry in the inbox are written by one statement. A crash leaves both or none; a run that was missed is caught up, because the job
  looks at everything due up to now. Running twice, or two instances at once, does nothing more: the job's lock, the vehicle's lock, the mark and the unique key of a payment each see to it.
- A stage that had passed for more than two days when a person last set the dates is not told. *Why: typing in old services must not start a burst.* The same goes for the entries about payments.
- A vehicle that fails does not hold up the others; the job then runs again after 30 minutes. The log gets counts, nothing of a plan.

**The inbox** holds what the app said to a person. Nothing is ticked off there.

- `plan_due` (one entry per plan and occurrence: a later stage changes it and makes it unread again), `cost_logged`, and about sharing `access_granted`, `access_changed`,
  `access_removed`, `ownership_received` (to the person it happened to), `member_joined` (by link), `member_left` (to the owner); `vehicle_archived` and `vehicle_reactivated` (to the members, shown only while it is true; 0.15.0); `channel_stopped` and `channel_added` about the ways of reminders (below). One's own actions are not told. A second entry of the same kind about the same
  vehicle and person replaces the first, so nobody can push everything else out of someone's inbox.
- Rights are checked when it is read. Losing access deletes the person's entries of the vehicle and leaves `access_removed` with its name; so does deleting the vehicle for its members. A plan made `owner_only`, and a transfer, delete the entries of those who may not know of it any more.
- Completing a plan resolves and reads its entries for everyone; undone they are open again, not unread.
- `POST /inbox/seen` names each entry with its `version`. *Why not a time: the job may store an entry a moment after the list was read, with an earlier time; it would be read unseen.*
- Kept 90 days after they last said something new, at most 200 per person; the purge removes the rest.
- Audit entries: `plan_created`, `_updated`, `_deleted`, `_restored`, `_done`, with IDs and names of fields only. Reminders and the inbox are not audited.

**Push messages** (0.13.0, `src/push/`) are copies of what the hourly job says; the inbox stays the record.

| Route | Does |
|---|---|
| `GET /me/push` | One's own devices, the public key for the browser, whether push is on for the instance |
| `POST /me/push/devices` | Switches it on for this browser or confirms it (session, language, end of a pause). At most 20 per person |
| `DELETE /me/push/devices/{device_id}` | Ends it |
| `POST /me/push/devices/{device_id}/test` | Sends a test message at once and answers `sent`, `gone`, `refused` or `unreachable`; 5 an hour |

- **Queue.** The statement that writes the entry of a reminder also writes a row per device into `push_outbox`. A job looks every minute, takes the devices something waits for
  (`SKIP LOCKED`), sets their next attempt five minutes ahead and only then sends: two instances send nothing twice, and after a crash it goes on. A message can then come twice; it has the
  same `tag`, so the second takes the place of the first.
- **The message is made when it is sent**, from what its person may read at that moment (`inbox_readable`). What was read, done or taken away meanwhile is left out; everything of one run is one
  message. Only `plan_due` is sent: payments the app entered and changes of sharing are in the inbox alone.
- **Hours:** 09:00 to 21:00 of the person's day. What could not be sent for 48 hours is dropped.
- **Failures.** 404 and 410: the device is removed. Another refusal: again after 1, 5, 30 and 120 minutes, and after the fifth the device is paused until it is switched on again. Both
  leave `channel_stopped` in the inbox. No connection, 429 and 5xx count for neither. *Why: a server without internet for a morning must not switch off everybody's reminders.*
- **Addresses** come from the browser, so from a user. Only `https` on the standard port at the services of Apple, Google, Mozilla and Microsoft (`push/service.rs`), checked when it is stored and before
  each request, and no redirect is followed. *Why: otherwise a user could make the server ask addresses inside its network.*
- **Encryption** by RFC 8291, signature by RFC 8292 (`push/crypto.rs`, tested against the example of the standard). The key of the instance is derived from `SECRET_KEY` (HKDF, `gefuel-vapid-v1`). *Why not a
  file of its own: nothing more to keep; and with another `SECRET_KEY` the stored addresses cannot be read anyway.* The signature names `PUBLIC_URL` as whom to turn to, as the standard wants.
- **Who gets it.** A device belongs to the session that switched it on. Signing out, ending the session, a new password (the other devices), a reset, a disabled account, and someone else who signs in
  over the session delete it, by the foreign key: also if the previous release runs again. A session that runs out does not (`db/sessions.rs` takes the device off it before): the reminder is then needed most. The app links the device again after every sign-in, also one without a reload (`push.svelte.ts`), and before it asks to sign out all others:
  that ends every device not linked to the session in hand, so also those whose session ran out. *Why those too: nobody can tell whose hands they are in.* A browser that another account
  switches on changes hands.
- Audit entries: `push_device_added`, `push_device_removed`. The log gets counts, and for a refusal the name of the service and the status.

**Mail, Telegram and Discord** (0.14.0, `src/channels/`) are further copies of the same reminders, one channel of each kind per person. Queue, hours, waits, pause and the
message made at sending time are those of push messages; the constants are shared, the tables are not. *Why tables of their own: a device belongs to a session and there are many, a channel belongs to the person; and push stays as released.*

| Route | Does |
|---|---|
| `GET /me/channels` | One entry per kind: `offered`, `state` (`none`, `pending`, `confirmed`), `target` (what its owner knows it by: `a…@example.org`, the first name in the chat, the name of the webhook), `paused` |
| `POST /me/channels/{kind}` | Sets it up. `mail`: sends a code. `telegram`: answers a link to the bot. `discord`: sends a first message to the webhook; when it arrives the channel counts. A confirmed one must be removed first (`409 channel_exists`), one that waits is replaced |
| `POST /me/channels/mail/confirm` | The code from the mail. `code`: `wrong`; after five `409 code_expired` |
| `DELETE /me/channels/{kind}` | Ends it, also while the kind is switched off |
| `POST /me/channels/{kind}/test` | A test message at once: `sent`, `gone`, `refused`, `unreachable`; 5 an hour for each kind. One that arrives ends a pause |
| `POST /channels/unsubscribe/{token}` | Ends the mails without signing in (below) |

- **Offered** is a kind when its switch is on (`mail_reminders`, `telegram_reminders`, `discord_reminders`, all off at first) and its settings are there. Otherwise nothing is
  sent and nothing can be added; channels stay.
- **Text**: that of push messages, with a line per plan when the person wants details, and a link to the inbox. Mails are plain text. Foreign text cannot format, mention or link in Discord
  (every sign escaped, `allowed_mentions` empty), nor become a header of a mail (encoded words).
- **Mail** goes out by SMTP (`lettre`, rustls; without its `builder`, whose dependency has a licence that `deny.toml` does not list, so `channels/mail.rs` writes the few headers). STARTTLS is required, never tried. An address
  is confirmed by a six-digit code that is typed into the settings. *Why not a link: on an iPhone it would open Safari and not the installed app.* The code counts 30 minutes and five attempts, counted before
  they are compared; stored is a keyed hash. 10 wrong codes a day end it for a person, over all their codes. 3 codes an hour per person, and 3 a day to one mailbox whoever asks (`mail_code_limits`, under a keyed hash; without what stands after a plus sign). *Why: nobody
  fills a stranger's mailbox with several accounts.* At most 10 mails in any minute for the instance, of which reminders leave 2 to people who wait for a code. The mail with the code holds nothing that anybody typed. The row is stored before the mail goes out and removed when it did not.
- **Unsubscribing** (RFC 8058): the token is the channel's ID and an HMAC of it with a key derived from `SECRET_KEY` (HKDF, `gefuel-unsubscribe-v1`); nothing is stored. Another address is another channel, so
  an old mail cannot end the new one. Mail providers call the route without cookie, `Origin` or JSON, so it is public and the one exception to the cross-site check (`csrf.rs`). It answers `204` for every token, 30 a minute per network, and only `POST` counts: programs that open the links of a mail
  end nothing. The person's inbox says so. The text of the mail links to the app's page `/unsubscribe#<token>`.
- **Telegram**: the link `https://t.me/<bot>?start=<code>` holds a one-time code (128 bits, 10 minutes, stored as a hash). While one is open, one instance asks the bot for messages, else nobody does. It holds a lease of 90 seconds that it renews (`job_leases`). *Why no job lock: it would keep a transaction open for minutes.* 5 links an hour per person. Only a private chat is linked; kept are its ID and the first name, to show it. The first message names the Gefuel account. *Why: a stranger who was sent the link learns what it is and can block the bot.*
  *Why no webhook of our own: the instance need not be reachable from the internet.*
- **Discord**: only `https://discord.com/api/webhooks/<digits>/<secret>`, taken apart and written anew, checked again before each message; no redirect is followed. The address is never shown again; the name of the webhook is asked for once and shown.
- **Failures.** Gone, so removed: Telegram 403 (blocked), Discord 401 and 404. A refusal counts against the channel only when its owner can help it. For a mail that is a refusal of the recipient (at `RCPT TO`), or an answer to the whole mail with 5.1.x or 5.2.x; never one at the sign-in, of the sender (5.1.7, 5.1.8) or by policy (5.7.x). *Why: otherwise one wrong password would pause everybody.* The app goes through SMTP step by step, because the errors of `lettre`'s transport do not tell the step. A wrong bot token is
  "no connection", too. `channel_stopped` in the inbox names the channel.
- **Secrets in addresses.** Telegram has the bot's token in the address of a request, Discord the webhook's secret. Errors are logged without the address, answers of a server never; a test reads everything the libraries say at the level `trace`.
- **Another `SECRET_KEY`.** A target that cannot be read is neither removed nor counted as failed: it is looked at again every two hours, with one warning in the log per run. With the old key it works again.
- **A new channel is told**: `channel_added` in the inbox, and a short message to the person's channels that were there before and to their devices with push messages. *Why: whoever gets into an account could otherwise read along unseen. Why not the password again: the notice reaches the person also when the password is known.* Sent once, beside the answer; a mail only within the 10 a minute.
- **Who loses channels.** A password reset by an admin or `gefuel admin reset-password` removes all of the person's channels and open codes, with `channel_stopped` in the inbox. One's own new password and signing out keep them: a channel belongs to the person, not to a device.
  Disabling an account drops what waits and open codes; the channels stay for when it is enabled again.
- Audit entries: `channel_added`, `channel_confirmed`, `channel_removed` (without an actor: by the link in a mail, on the server, or because it is gone), with the channel's ID only.

**Imports** (`/imports`, 0.9.0): many stops at once from a spreadsheet, which the browser reads. The server never gets the file.

| Route | Does |
|---|---|
| `POST /imports` | `mode` `check`: says what has to be settled and stores nothing. `store`: everything or nothing, in one transaction |
| `GET /imports`, `GET /imports/{id}` | The user's imports and those of others into vehicles the user owns (only these vehicles), newest first, at most 100: per vehicle how many stops were stored, are left and were changed since, and whether the user can undo it |
| `POST /imports/{id}/undo` | Takes back what the user may take back |

- **Request**: the import's `id`, `file_kind` and `vehicles`, each with `vehicle_id`, `fuel_stops` (`{row, stop}`, where `stop` is what a
  typed stop sends, with its own ID) and, for a vehicle the import creates, `new` with the fields of a new vehicle; it then gets the ID `vehicle_id`.
- **Checks** are those of a typed stop, by the same code, for all rows at once: the answer names only the rows with something to settle
  (`errors`, `duplicate_of`, `neighbours`). The order of the readings is checked in one pass over the vehicle's stops and the rows together
  (`odometer_conflicts`). A row the vehicle has already (same day and litres, and the same reading or amount; that both were free counts only when one has no reading) is refused as `duplicate_of`
  unless it says `allow_duplicate`. *Why refused and not left out silently: the browser has counted the rows; between check and store somebody
  may have logged the same stop.* `store` with anything to settle answers `422 import_refused` with the same list, and nothing is stored.
- **Rights**: those of a typed stop on every vehicle named (404, 403 for the whole request), and again under each vehicle's lock. Vehicles are locked
  in the order of their IDs. Everybody may create vehicles, so also with an import.
- **A repeat**: the same import ID again gives the import as it is now, whatever the request says, also when it was undone since. Two at the same
  time: the second waits in the database for the first. An ID of somebody else's import is `409 id_taken`. After an undo the file is imported under
  new IDs, for the import and for its stops.
- **An archived vehicle** (0.15.0) refuses the whole import, also its check (`409 vehicle_archived`). An undo leaves the part on it, like a part on a vehicle one may not change any more (`can_undo` is false); with
  nothing else left to undo it answers `409 vehicle_archived`.
- **Exchange rates** are fetched before the transaction, at most 20 seconds in all; a row whose rate is missing gets `fx_rate_required`.
- **Limits**: 5000 stops, 20 vehicles, 4 MiB of body on this route, one import at a time per user and instance of the app (another one gets `429`), 30 requests a minute.
- **A place for a large body** (`api/arriving.rs`, 0.24.0; imports and photos together): 8 are read at once, at most 2 of one person (`429`), else `503 busy`. An import has 90 seconds to
  arrive. All of it is checked before a byte of the body is read. *Why: whoever sends slowly would otherwise hold up to 4 MiB of memory for as long as they like, as often as they like.*
- **Undo**: the stops that are left are deleted like any others, also those changed since, and purged after 30 days. In the same transaction the stops that need it
  get the mark "a stop before this one is missing" (section 5, "Deleting several stops"). Whoever imported needs the right to change stops at that moment; the
  owner of a vehicle undoes the part on it. A vehicle that the import created goes too if the user owns it and nothing else is on it: no other stop and no cost (also none
  that is deleted but not purged yet), no date or contract, no plate, nobody it is shared with. No time limit; a repeat changes nothing.
- The audit log gets one entry per import (`import_stored`, `import_undone`) with the vehicles' IDs and counts, none per stop; `vehicle_created` and
  `vehicle_deleted` as always. Neither it nor the log holds a text of the file.
- When a vehicle is purged, its part of the import goes too; an import without parts is deleted by the purge. When an account is deleted, its imports stay for the owners of the vehicles.

**Archive** (0.15.0): a vehicle that was sold or scrapped. It stays readable for everyone who sees it, and nothing of it changes.

| Route | Needs | Does |
|---|---|---|
| `POST /archive` (`version`, `reason`, `date`, optional `odometer_km`, `sale_price`) | owner | Archives. `reason`: `sold`, `scrapped`, `other`; `sale_price` in the vehicle's currency, only with `sold`. Archived already: with the same values answered as it is, so a repeat is safe, with others `409 vehicle_archived` |
| `POST /reactivate` (`version`) | owner | Takes it back into use; what was typed goes. One in use is answered as it is, so a repeat is safe |

- `GET /vehicles` lists archived vehicles too; `archived` is null or holds what was typed. What is still open before archiving (contracts, dates) is in `GET /plans`, for the owner
  with the plans that are for the owner only.
- **The rule stands in one place**, `access/vehicle.rs`: every requirement type is refused with `409 vehicle_archived` unless it says otherwise (`IN_ARCHIVE`). *Why this way round: a new route that writes is refused without
  anybody thinking of it.* Rights come first (404, 403). Whoever locks the vehicle asks again under the lock; a test walks every route with an archived vehicle.

| In the archive | |
|---|---|
| Works (`Read`) | Reading and exporting everything; leaving; one's own switch for reminders and "remind me later" |
| Works (`OwnAlways`) | Reactivating, deleting the vehicle, removing a member, a lower role, listing and revoking links |
| Works for what waited (`LogStop`) | A new fuel stop typed before the vehicle was archived |
| Refused (`Write`, `Own`) | Everything else: changing, deleting and restoring stops; costs, plans, plates, the vehicle itself; a higher role, new members and links, the search for people, handing the vehicle over; archiving again with other values |
| Refused outside `/vehicles/{vehicle_id}` | Imports into it and their undo; joining by a link (`404 invitation_invalid`, like every link that is void); choosing it as default vehicle (`unknown`) |

- **A stop that waited still arrives**: it was typed on a phone without a connection, and that may be the only copy. The server tells it from one typed afterwards by its ID, a UUIDv7 that the phone makes when the stop is typed: a new stop is taken
  only if the ID is from before the moment of archiving, the stop is not after that moment, and its day as entered is not after `date`. Without an ID of the client it is refused. (The phone's clock decides; one that is wrong can cost a stop the way in,
  which then stands in the app as needing attention, and the owner can reactivate.) A repeat is answered before the archive is asked, and for a stop that will not be taken no exchange rate is fetched. Its reading may be above the final one that was typed.
- Known and accepted for the archive (reviewed 2026-12-27): the three conditions for a stop from a phone are a check of plausibility, not a barrier: a member who may write could forge the time in an ID and add an old stop, never one after `date`. A
  reminder that was queued just before a long archive is not pushed or mailed later (the inbox has it). If a payment of the app cannot be entered (no rate) and the vehicle is archived twice meanwhile, the payments between the two times are left out.
- **`date`** is not after today (where the owner is) and not before the newest fuel stop (`before_last_stop`); `odometer_km` is not below any stop (`below_last_stop`). Costs may be later. *Why: a last bill, or a payment the app
  entered before somebody thought of archiving, comes after the sale; a fuel stop does not.*
- **Not handed over while archived.** *Why: the new owner would get a vehicle that does nothing; reactivating first is one step.*
- **Nothing is thrown away when a vehicle is archived**, only left out while it is. *Why: a mistaken tap that is taken back must change nothing for anybody.* A test compares everything before and after.
  - Links to the vehicle lead nowhere meanwhile (`404 invitation_invalid`) and work again afterwards, until they run out.
  - Entries about plans are neither listed nor counted (`inbox_visible`) and are back as they were. What waits for a device or a channel stays in its queue and is not sent (`claim`, `queued`); after two days it is dropped as always.
  - Taken back within a day: whoever had it as default vehicle has it again, unless they chose another one meanwhile (`archived_defaults`); and only members who have read that it was archived are told that it is back.
- **Deleted entries** are purged after 30 days in the archive, too. Nothing can be restored there; the app offers restoring only as "undo" right after deleting.
- **At the same time**: archiving locks the vehicle's row, then the people, like deleting. A stop or a cost that is being written is there before, and counts for `date`; one that waited is refused.
- **Plans rest.** The job writes no payments, renews and ends no contracts and tells nothing.
- **Reactivated** (`plans::wake`), what a person has to do is due, and what the app does by itself is not caught up. "In between" are the days after the one it was put into the archive (`archived_at`, not the typed `date`) and before today, where the owner is:

| Plan | Afterwards |
|---|---|
| a person ticks it off, repeating or not, by date or kilometres, also the payment of a contract | due as it was. The job tells it once, one entry per plan with push and channels, however many of its dates have passed. *Why not on to the next date: an inspection would be skipped for two years without a word* |
| the app enters it (`auto_log`), due in between | goes on with its first date from today on. Nothing is entered for the days in between |
| the app enters it, due on the day of the archive or before and not entered yet | still due: the job enters that one, then goes on after the days in between (`rest_from`, `rest_until`, which an edit of the date clears) |
| the app enters it once, due in between | due, without `auto_log`: a person ticks it off or deletes it |
| contract | the next run renews its term up to today in one step, or ends it once nothing is open |

  "Remind me later" until a day in between is over, and the plan is told like the others. What had been told before is not told again.
- **The default vehicle** is never an archived one (below); reactivated later than after a day counts as when a vehicle is restored.
- Audit entries: `vehicle_archived` (names of the fields), `vehicle_reactivated`, and `plan_updated` for each plan that was moved. Never a value.
- Release 0.14.0 on this schema takes an archived vehicle for one in use: it can be changed there, and its job enters payments, also those a rest leaves out, and sends reminders. Default vehicles, the currency while there is a sale price, and the inbox are kept right by the database.

**The purge** (`jobs::purge`, decided 2026-12-22): the only code that removes vehicles, stops, costs and plans for good.

- What goes: vehicles, stops, costs and plans with `deleted_at` more than 30 days (720 hours) ago. The limit is computed once per run, by
  the database's clock, which also wrote `deleted_at`. A stop, a cost or a plan has its own 30 days, whether its vehicle is deleted or not.
  With a vehicle go, by foreign key, its plates, memberships, invitations and all its stops, costs and plans, also those not deleted or
  deleted a day ago. *Why: without the vehicle nobody can see or restore them.*
- The costs that completed a purged plan stay, as ordinary costs. Old entries of the inbox go in the same run, uncounted.
- Old records go in the same run, too, uncounted (decided 2026-12-30): entries of the audit log after 365 days, and invitations 90 days after
  they were used or revoked, or ran out. An open invitation stays. *Why: they name people and what they did, and nobody needs them for ever.*
- What stays: everything else, unchanged. Accounts are not touched: a deleted vehicle is nobody's default any more, and a
  member's default is settled by the rule below, which changes nothing here.
- All in one transaction, vehicles before stops (the order of every write). Each `DELETE` checks `deleted_at` itself on the
  locked row: a restore that came first wins and the row stays, one that comes during or after the purge gets `404`.
  Waiting for a row longer than 10 seconds ends the run without any change.
- Until the purge has run a restore works, also after more than 30 days. After it the vehicle's currency can be changed
  again if no stop and no cost is left.
- The first run after each start that got through writes one `info` line with the counts, also when nothing was deleted;
  later runs without anything to delete only a `debug` line and never an audit entry. *Why: a job that never says anything
  looks like one that does not run.*
- The log and the audit log (`deleted_data_purged`, without actor and target) hold four counts, vehicles, stops, costs and plans, and nothing
  else; the audit entry only when something was deleted. Older audit entries keep the IDs of what is gone; they never held contents.
- It runs hourly, for the first time 15 minutes after a start. *Why: whoever sees after an update or a restored backup that
  something is wrong can still stop the app; and `./dev migrate-check` compares row counts right after a start.*

**The default vehicle** (`users.default_vehicle_id`, FK to `vehicles`, set null when a vehicle is purged) is any vehicle
the user can see, owned or shared; a user may have no vehicle at all (an invited user waits for a shared vehicle or adds
their own). The database keeps the rule in one function, `settle_default_vehicle`, which triggers run whenever a vehicle
is created, deleted, restored, archived, reactivated or changes owner and whenever a membership starts or ends (so leaving a vehicle and being
removed from it are covered without the sharing code doing anything):

- a default the user can still see stays;
- otherwise the user's only visible vehicle becomes the default if there is exactly one, else there is none;
- an archived vehicle counts as one the user does not see (0.15.0).

`PATCH /me` accepts only a vehicle the user can see (locked `FOR SHARE` while the request runs, so a concurrent
delete waits); `null` means "none chosen", which for a user with exactly one vehicle is that vehicle. `GET /me` reports
the default only while the user can see it. *Why in the database: deleting, leaving, removing, transferring and the
purge job all change visibility; a rule kept in one place cannot be forgotten in one of them.*

**Later, shape fixed now**

| Table | Columns | Notes |
|---|---|---|
| `api_tokens` (M3) | `id`, `user_id` FK, `name`, `kind` (`personal`, `device`), `prefix`, `token_hash`, `scopes` text[], `vehicle_id` (optional limit), `expires_at` (required), `last_used_at`, `revoked_at` | The auth code already has the seam (section 6) |

### Limits per account (0.20.0)

So that one account of a public instance cannot fill the server. The values are fixed, far above what a person needs, and there is no setting for them.

| What | At most | Counted under the lock of | Answer |
|---|---|---|---|
| Vehicles of an owner, archived ones included | 100 | the owner's row | `409 too_many_vehicles`; at a transfer `409 recipient_has_too_many_vehicles` |
| Fuel stops of a vehicle | 20 000 | the vehicle | `409 too_many_fuel_stops` |
| Fuel stops of all vehicles of an owner | 100 000 | an advisory lock for the owner | the same |
| Costs of a vehicle; of all vehicles of an owner (since 0.10.0; the second 0.20.0) | 20 000; 100 000 | as for fuel stops | `409 too_many_costs` |
| Plans of a vehicle (since 0.12.0) | 500 | the vehicle | `409 too_many_plans` |
| Plates of a vehicle (since 0.2.0) | 10 | the vehicle | `409 too_many_plates` |
| People a vehicle is shared with | 50 | the vehicle | `409 too_many_members`, also for the person who follows a link |
| Open invitations of a user (since 0.1.0) | 20 | the user | `409 too_many_open_invitations` |
| Devices with push messages (since 0.13.0) | 20 | the user | `409 too_many_devices` |
| Devices signed in | 50 | the user, whose row the sign-in locks | none: the one that was not used for the longest time is signed out, audit `session_ended` (reason `too_many_devices`) |
| Networks remembered of a user | 200 | | none: the ones used last stay |
| One import | 5000 fuel stops, 20 vehicles, 4 MiB; one at a time, 30 a minute with checks (0.24.0) | memory | `422`, `413`, `429`, `503 busy` |
| Entries in the inbox (since 0.12.0) | 200, 90 days | | none: the purge removes the rest |
| Photo of a vehicle (0.23.0) | one; 2 MiB sent, 2560 px a side, 5 megapixels, 512 KiB stored; 6 a minute per person, one at a time | the vehicle | `413`, `422`, `429`, `503 busy` |
| Per stop and cost | 10 tags of 30 characters, a note of 1000 | | `422` |

- **Only adding is refused.** What is there stays, visible and editable, also when it is above a limit; a deleted entry can still come back. A transfer looks only at the number of vehicles: it adds nothing to the server. A repeat of a request that was stored succeeds as always.
- **Deleted counts** until it is purged after 30 days, or deleting and adding in turn would have no end. A cost that a contract writes by itself waits like one without a rate.
- **Race-free**: counted in the transaction that adds, after the lock. The lock of an owner is always taken after those of vehicles and users, so nobody waits in a circle (`db/limits.rs`).
- **Import**: the check says it, too, before anything is stored.
- Stations and tags have no table of their own: they come from the fuel stops and are limited with them. Settings, the choice of tiles and the like are one row per person or per person and vehicle.
- **Not limited**: the audit log and used, ended and revoked invitations. Only the 300 requests a minute hold them back; the purge removes them after 365 and 90 days.
- *Why the total for an owner: 100 vehicles with 20 000 entries each would be gigabytes. 100 000 fuel stops with long notes are about 150 MB.*

### The photo of a vehicle (0.23.0)

- **The server trusts none of the bytes** (`photo.rs`). It reads the type from them (JPEG, PNG; nothing else is compiled in), looks at the size in pixels before anything is
  decoded, decodes, shrinks to 1600 px, turns the picture as the camera was held and writes a new JPEG. Nothing that was sent is stored. *Why: a new file has no place, time or
  camera in it, and nothing hidden behind the picture; and what goes out to others is always what the server wrote.*
- **HEIC and WebP are refused by the server.** *Why: HEIC needs a library in C, and patents are on it. The decoder for WebP takes the memory for the size that stands inside the file, up to 400 MB, before
  anything can check it.* People still choose WebP: the app makes a JPEG of whatever the browser can read. The file field asks for JPEG, PNG and WebP; an iPhone then hands over a JPEG.
- **One at a time, off the request threads,** and with the frugal way to shrink (`thumbnail`). *Why: a picture of 5 megapixels takes up to 55 MB for a moment (a progressive JPEG with four channels, which its decoder keeps twice), and the container has 256 MB.*
  Another one waits up to 10 seconds, then `503 busy`. The rate is checked before a byte of the picture is read, it needs a place for a large body, and it has 60 seconds.
- **The app makes the picture small first** (`vehicles/photo.ts`, a canvas with 1600 px, JPEG): a phone on the road sends a few hundred KB instead of several MB.
- **`GET /vehicles/{vehicle_id}/photo`** for every role, `private, no-cache` with the version as `ETag`: the browser keeps the picture and asks each time, so whoever lost the access gets `404`, not the copy. The vehicle says `photo_version`;
  the app puts it into the address. `PUT` and `DELETE` are the owner's, not in the archive. The vehicle's own `version` stays. Audited as `vehicle_updated` with the field's name.
- **The cross-site check** takes `image/jpeg` and `image/png` on this one route with `PUT` and nowhere else; a form cannot send them, and a foreign page would need a preflight, which never succeeds.
- **The switch** (`instance_settings.photos_enabled`, on by default): off, every vehicle answers as if it had none and `PUT` gets `403 photos_off`; what is stored stays. The page shows nothing of it; through the API its owner can
  still remove it. *Why on: a photo is seen only by people the owner shares the vehicle with. The switch is for public instances that do not want to host pictures.*
- It goes along at a transfer and is purged with the vehicle.

## 5. Calculations

All in `gefuel-calc`, as pure functions over plain values. The server is authoritative and stores the results. The
PWA has the same functions in TypeScript (`frontend/src/lib/calc/`) for the preview before saving and for offline
use. Both implementations run the same test vectors from `testdata/calc/*.json`. *Why: two implementations cannot
drift apart unnoticed.*

### Pricing and coupon

Input: `volume_l`, either `pump_total` or `pump_price_per_l` (`price_entry` says which), optional `coupon_per_l`,
the currency's decimals `d`.

| Step | Formula | Rounding |
|---|---|---|
| Typed total | `pump_price_per_l = pump_total / volume_l` | 3 decimals |
| Typed price per litre | `pump_total = volume_l x pump_price_per_l` | `d` decimals |
| Amount paid | `paid_total = pump_total - volume_l x coupon_per_l` (no coupon: `= pump_total`); the user may type it instead (`paid_entry = typed`), e.g. when the receipt differs by a cent | `d` decimals, once, at the end |
| Pump total for an amount after the discount (the form, 0.7.0) | `after + volume_l x coupon_per_l`; one unit less when the amount paid calculated from it would not be `after` again | `d` decimals |
| Paid price per litre (display, charts) | `paid_total / volume_l` | 3 decimals |
| Savings on the stop's page (0.7.0, display only): discount | `pump_total - (pump_total - volume_l x coupon_per_l)`, the inner amount rounded as above; 0 without a coupon | `d` decimals |
| Savings: rest (rounding, difference) | the calculated amount `- paid_total`; negative: more was paid | exact |

- The typed value is stored unchanged; the other one is derived by the server. *Why: the receipt's number is
  never altered by a round trip.*
- The coupon rule follows the decision log (pump total minus litres x coupon). It differs by rounding from
  "litres x (price - coupon)"; only the first is used.
- Savings: `pump_total = paid_total + discount + rest` always adds up exactly. *Why: rounding the discount by itself could show a
  cent that does not fit the amounts next to it.* Function `savings`, not stored and not in the API: the page calculates it. The sums of a period are in the API (`saving_stats`, 0.18.0).
- Errors, as `{field, code}`, all input errors at once: volume or coupon 0 or negative, price or typed paid amount negative
  (`not_positive`); a coupon or a typed paid amount for free fuel (`not_allowed`); more decimals than allowed, trailing zeros not counted (`too_many_decimals`: volume 3, price per
  litre 3, total `d`, coupon 4); above the column's limit (`too_large`); a derived total or price per litre that
  rounds to 0 (`not_positive`); calculated `paid_total <= 0` after rounding (`coupon_too_large`).
- **Free fuel** (0.15.0): the typed price, in total or per litre, is 0. Everything that follows is 0. *Why a fuel stop and not a cost: without its litres the consumption
  of the stretch would look too low.*
  - No coupon and no typed paid amount above 0: `not_allowed`. Typed as 0 it says the same twice and is stored as `calculated`. A positive price that only rounds to 0 is a typing mistake, not free
    (`not_positive` as before), and so is a coupon that takes off all of it (`coupon_too_large`).
  - A typed paid amount of 0 with a price at the pump is allowed: a voucher for all of it. The price is one, and counts as one; nothing was paid.
  - Litres count for the consumption, the money as 0 in totals and in the cost per 100 km. As a price it does not count: not in `recent_prices`, not as the last price of a station.
  - In another currency it needs a rate like any stop. *Why no exception: a rate that is made up would stay on the stop when it gets a price later; and a free stop can be entered in the vehicle's currency.*
  - Going back to 0.14.0: it is shown, counted, exported, deleted and restored; the station can be changed. An edit is refused (`not_positive`) until a price is typed.
- **What the form asks for and what is stored** (0.7.0). The form speaks of two prices after the discount, "price paid" and "effective
  price" (see [ux.md](ux.md)); database and API keep `pump_total` (before the discount) and `paid_total`. No column was added.

| In the form | Sent |
|---|---|
| Price paid alone | `pump_total` = price paid + discount, `paid_entry` `calculated` |
| Price paid and effective price | `pump_total` = effective price + discount, `paid_entry` `typed` with the price paid |
| Price per litre | `pump_price_per_l`; `typed` only when an amount paid was entered |

  - The stored stop gives back exactly the typed amounts. *Where litres x coupon ends in half a cent, simple rounding would be a cent
    off* (table B below).
  - Two pump totals can belong to one amount after the discount. The form keeps the one it started with and sends it again while it
    fits, so an edit of something else does not change a stored total, and a repeat stays the same request.
  - Up to 0.6.1 the form asked for the total **before** the discount. A draft from then is recognised (it has `pump_total` and no
    `paid`) and converted; what cannot be calculated is left empty and never taken for the other meaning. Requests in the outbox are
    complete and stay as they are.
- A typed `paid_total` may be above `pump_total` (0.7.0; refused before). Some cents more are the till's rounding and nothing to ask
  about. From 1 unit of the currency above the effective price on (10 in one without decimals) the form asks, for a new stop and when
  editing, and saves after the question. A stored stop is asked about again only when litres, price, discount, currency or amount
  paid were changed. There is no hard limit. *Why: some pumps add a card fee; how much is not ours to know.* Totals and cost per
  100 km count what was paid; consumption uses litres only, the price charts the price at the pump.
- Going back to 0.6.1 with such a stop: it is shown, counted, exported, deleted and restored like any other. 0.6.1 only refuses
  to save an edit of it (`paid_above_total`) until the amount paid is lowered or taken out. `./dev upgrade-check` reads one.
- Plausibility (litres above tank size, unusual price, large odometer jump, consumption outside 2 to 30 L/100 km)
  gives warnings in the form that the user can confirm. The server only enforces hard limits.

### Currency

- `fx_rate` = units of the vehicle's currency for 1 unit of the stop's currency. `paid_total_vehicle = paid_total x
  fx_rate`, rounded to the vehicle currency's decimals.
- Same currency: `fx_rate = 1`, `fx_source = same`.
- Automatic rate: the ECB euro reference rates. Cross rate `= eur_rate(vehicle currency) / eur_rate(stop currency)`
  (EUR itself is 1), rounded to 8 decimals.
- Which day: the newest published rate with `rate_date <= local_date`, at most 7 days back; the date used is stored
  in `fx_rate_date`. *Why: the ECB publishes on working days around 16:00 CET, so weekends, holidays and "today,
  before publication" take the last working day.*
- No rate found (currency not covered, gap over 7 days, provider off): the rate must be typed; the API answers
  `fx_rate_required`. A typed rate is stored as `manual` and never replaced.
- The rate is fixed when the stop is saved. It changes only when the user edits the stop and asks for a refresh.
  *Why: old numbers do not move.*
- Source: the backend looks at start and every 3 hours whether the newest published rates are there, and asks the ECB only
  if not: for `eurofxref-daily.xml` when just the last publication is missing, for the 90-day file on the first start and
  after a gap. Weekends and the six holidays of the ECB's payment system have no publication. The full history file is
  fetched when someone asks for a rate or saves a stop on an older date that is not covered (once: afterwards every date
  is). The request carries no user data. `FX_PROVIDER=none` switches it off; stored rates then do not count either.
- That request waits up to 10 seconds for the file, before anything is locked, then goes on without it; the download goes on
  and serves the next one. After a failure no request asks the ECB again for 10 minutes. If newer rates should exist but
  cannot be had, the newest stored one within the 7 days counts, and its date is shown.
- Fetching (`ecb`): only the three fixed `https://www.ecb.europa.eu` addresses, no redirects, a time limit and a size limit
  per file. Reading is strict: one unexpected element, attribute, date, currency or number, a date twice or a file cut off,
  and nothing of the file is taken. A rate the ECB corrected replaces the stored one; saved stops keep theirs.
- `GET /exchange-rates?from=&to=&date=` (any signed-in user) answers what a stop of that date would get: `rate` and
  `rate_date`, or `reason`: `off`, `not_covered` (currency or time without ECB rates), `loading` (being fetched; the form asks
  again every 3 s), `unavailable` (not here and not to be had right now). The form shows it; the save decides by itself.
- Offline: the PWA keeps the last rate it has seen per pair of currencies. A foreign-currency stop entered offline is queued without a
  rate (the preview is marked "about") or with a typed one; the server sets the rate when it syncs, using the
  stop's local date.
- A vehicle's currency can be changed only while the vehicle has no stops. *Why: stored rates point to it.*
- Order of precedence (decided 2026-12-21): same currency gives `1`/`same` even when a rate was typed; else a typed
  rate (`manual`, checked like a column value: positive, at most 8 decimals, below `NUMERIC(18,8)`'s limit, errors on
  field `fx_rate`); else the ECB rate. `fx_rate_date` is set only for `ecb`.
- A rate whose converted amount rounds to 0 or exceeds `paid_total_vehicle` is refused on `fx_rate` (`not_positive`,
  `too_large`).
- Both ECB rates of a cross rate come from the same publication date: the newest date in the 7-day window on which
  both currencies (EUR is always 1) have a rate. *Why: a cross rate from two different days is not a rate anyone
  published.* "At most 7 days back" includes the 7th day (stop on the 13th, rate of the 6th: used).

### Consumption

Input: a vehicle's stops that are not deleted, sorted by `occurred_at` (ties: odometer, then `id`).

Definitions:

- **Anchor**: a stop with `is_full = true` and a known odometer. Only anchors start or end a calculation.
- **Segment**: from one anchor to the next. Litres = all `volume_l` of the stops after the first anchor up to and
  including the second (partial fills included). Distance = difference of the two odometers.
- **Break**: a stop with `missed_previous = true` (a fuel-up before it was not logged, so litres are missing).
- A segment is **void** if any stop after its first anchor, up to and including its second, is a break; or if its
  distance is not positive.
- `consumption = litres / distance x 100`, only for segments that are not void.

Where the flag belongs: **on the stop itself**, and it voids the whole segment that contains this stop, up to the
next anchor.

- Flagged full stop with odometer: the segment ending at it is void; it is an anchor, so the next segment starts
  clean ("a new calculation starts").
- Stop without odometer (decided 2026-12-20): it is not an anchor, but its litres count in the segment it lies in,
  like a partial fill. It does not void anything. *Why: its litres are known, so the segment stays exact; only the
  stop itself cannot be a measuring point.* A full stop without odometer counts the same way, because the tank is
  full at both anchors of the segment anyway.
- The wrong reading of the flag would be "it resets the litre counter at this stop": the next full stop would then
  pair the distance since the last anchor with only part of the litres. The segment rule avoids that.
- A void segment drops its distance **and** its litres from consumption, so averages stay correct. Its money still
  counts in all cost statistics.

Further rules:

- Averages over a period: sum of litres divided by sum of distance over the non-void segments ending in the period
  (by the end anchor's `local_date`), never the mean of per-segment values.
- Cost per 100 km: the same segments, with `paid_total_vehicle` instead of litres.
- Shown per stop: an anchor shows the consumption of the segment it ends; partial fills show none.
- Entering, editing or deleting stops out of order needs no repair, because nothing derived is stored.
- Odometer order is validated when writing (create, edit, restore): a stop's odometer must lie between the nearest
  earlier and later known odometers (by time). Otherwise `409 odometer_out_of_order` with both `neighbours` (ID,
  time, odometer), so the form can say what is wrong. Equal readings are allowed (two fills without driving in
  between; that segment is void, C10). Stops at the same instant never conflict, because they are ordered by their
  odometer.
- **Full tank at purchase** (0.9.0): with `purchase_full_tank` and a `purchase_odometer_km` the purchase is an anchor before all stops, without litres of its
  own (`FullAtPurchase`). The segment from there to the first anchor follows the same rules, and the kilometres per year start at that reading. Without
  the switch, or without the reading, everything is as if there were none. It does not count while a stop contradicts it: one dated before the purchase
  date, or with a lower reading. *Why: then nobody knows what was in the tank, and no number is better than an invented one.* Deleting a stop in this segment asks and marks like
  in any other.
- Results are kept unrounded for sums and rounded to 2 decimals in the API (shown with 1).
- Details fixed with the functions (2026-12-21): the functions sort the stops themselves (`occurred_at`, then the
  odometer with unknown ones last, then `id`), so callers pass them in any order. A segment's money is the
  `paid_total_vehicle` of the same stops as its litres. A per-100-km value is one division of exact sums, rounded half
  away from zero to 2 decimals. A period summary has two kinds of totals: stop count, litres and money of every stop
  whose own `local_date` is in the period (void segments and stops before the first anchor included: the money was
  spent), and distance, litres and money of the non-void segments ending in it, which give L/100 km and cost per
  100 km.

### Deleting a stop

Decided 2026-12-23. Deleting a real stop keeps the distance and loses its litres, so the consumption looks too low;
deleting a duplicate corrects it. The app cannot tell them apart, so it asks, but only when it matters.

- **A deletion distorts** when the deleted stop has an anchor before it and a stop after it, and the segment that then
  runs across its place would count: no break in it, and a positive distance. The segment that is still open (no full
  tank yet after the deleted stop) counts too. *Why: it closes later, and nobody would think of the deletion then.*
- **The mark** (`missed_previous`) goes to the stop right after the deleted one, whatever kind it is. It lies in that
  same segment, so exactly this one becomes void; all others stay as they are.
- The rule looks at the stops without the deleted one, so these need no rule of their own:

| # | Deleted stop | Note? |
|---|---|---|
| D1 | Partial fill or stop without odometer inside a segment | yes: its litres count there |
| D2 | Full stop in the middle | yes: its two segments become one without its litres |
| D3 | The first anchor, or a stop before it | no: no segment runs across its place |
| D4 | The newest stop | no: nothing is wrong yet, and there is no stop to mark |
| D5 | A stop after the last anchor, with other stops after it | yes: the open segment |
| D6 | Another stop of the segment is a break | no: it is left out already. A valid neighbour segment is lost with it, but nothing is wrong |
| D7 | The deleted stop is itself the only break | yes: its mark goes with it, and the segment would count again |
| D8 | The distance across its place is not positive | no: void anyway |

- D4 leaves a gap that only the next stop closes: if a real newest stop is deleted, "a stop before this one is missing"
  has to be set by hand there. *Why no note: the newest stop is mostly deleted because it was just mistyped, and the app would
  have to remember the deletion without a place for it.*
- Only the server evaluates the rule (`stop_after_gap`), so there is no TypeScript twin. *Why: the history is paged and the
  copy on the device has 50 stops; the browser would have to guess.* Stops that wait on a device do not count.

### Deleting several stops

For 0.6.0. The same question as for one stop, asked once, about the consumption without **all** of the stops together.

- **What counts are the stops that are really deleted.** The server first sorts out, under the lock, which stops are as the
  client saw them. Only these are taken out of the timeline; a stop that is skipped because it changed stays in it and can
  itself be the one to mark, one that is already gone was decided when it was deleted. A deletion is never refused by a
  rule, so this is known before anything is written, and asking writes nothing.
- **Every place gets its own mark:** deleted stops next to each other are one place, and the stop right after it is marked
  if the segment there would count (rules D1 to D8, applied to the stops that are left). *Why not one mark per segment,
  which would be enough for the numbers: the mark says "a stop before this one is missing", which is true at every
  place, and a partial undo can then take back each one alone.*

| # | Deleted stops | Marks |
|---|---|---|
| M1 | Neighbours, also across a full tank | one, on the stop after the last of them |
| M2 | Several places, in one segment or in several | one per place |
| M3 | One of the segments is void anyway | none there |
| M4 | The only break goes too | yes: the segment would count again |
| M5 | The first anchor (or all before the place) goes too | none: no segment runs there any more |
| M6 | The newest stops go too | none for them (D4) |

- **Undoing it** (`flags_after_restore`): a mark that the deletion set goes when no stop of the same deletion is missing in its
  segment any more. If only a part comes back, for example because one stop no longer fits, the other marks stay. If a
  restored full tank then separates a missing stop from its mark, the restored stop after the missing one is marked instead.
  Marked stops that were changed since are left alone, as for one stop. The same rule serves the restore of a single stop.
- **A second deletion in a segment that such a mark already voids** asks nothing (M3), so the mark stands for its stops too
  (`settle_deletions`). When the first deletion is undone, those stops join it (they get its time): the mark stays, or moves,
  until they are back as well. The marks of every later deletion are looked at in the same way, because a restored full tank can separate them, too.
- **Limit, accepted:** where the deletion had nothing to ask (M3, M5, M6) or the answer was "just delete", a partial
  undo marks nothing, because nobody said that a real stop is missing. Undoing everything is always exact.
- Tested against brute force: every line of up to five stops with every set of deleted stops, and every partial undo.

### Functions

In `backend/crates/calc/src/` (`pricing.rs`, `fx.rs`, `consumption.rs`, `odometer.rs`; server only: `costs.rs`, `plans.rs`, `stats.rs`, `distance.rs`, `savings.rs`, `tiles.rs`), mirrored in camelCase in
`frontend/src/lib/calc/` (dates as ISO strings there, instants as RFC 3339 strings, IDs as strings). Steps 5, 8 and
13 call them directly.

| Function | Input | Output |
|---|---|---|
| `resolve_fx` | stop and vehicle currency, `local_date`, typed rate (optional), ECB rows (`EurRate`: `rate_date`, `currency`, `eur_rate`; any dates, any order) | `Fx {rate, source, rate_date}` or `{field: fx_rate, code}` (`fx_rate_required`, or a check of the typed rate) |
| `ecb_rate`, `cross_rate` | as above; two rates per EUR | the ECB `Fx` or none; the rate rounded to 8 decimals |
| `convert_to_vehicle` | `paid_total`, `fx_rate`, vehicle currency decimals | `paid_total_vehicle` |
| `segments` | `FullAtPurchase` or none (like every function that measures segments, also below); the vehicle's stops (`ConsumptionStop`: `id`, `occurred_at`, `local_date`, `odometer_km`, `is_full`, `missed_previous`, `volume_l`, `paid_total_vehicle`) | segments oldest first: start and end stop, end `local_date`, distance, litres, money, `void`; L/100 km and cost per 100 km (none when void) |
| `stop_consumptions` | the vehicle's stops | every stop in order with none, `void` or its L/100 km |
| `stop_after_gap` (server only) | the vehicle's stops, the ID of the one to delete | the stop to mark as "a stop before this one is missing", or none when the deletion distorts nothing |
| `stops_after_gaps` (server only) | the vehicle's stops, the IDs of those to delete together | the stops to mark, oldest first |
| `flags_after_restore` (server only) | the stops as they are after a restore, those of the same deletion still missing, the stops with its marks, the restored ones | marks to take back, restored stops to mark |
| `settle_deletions` (server only) | the stops as they are after a restore, the restored ones, every deletion since the oldest one undone (stops still missing, its marks) | marks to take back, restored stops to mark, stops that join an earlier deletion |
| `check_odometer_order` | the vehicle's stops (`OdometerStop`: `id`, `occurred_at`, `odometer_km`; an entry with the ID of the stop itself is skipped), the stop | in order, or `previous` and `next` (each optional) |
| `odometer_conflicts` | many stops in any order | every stop out of order with `previous` and `next`, as `check_odometer_order` says of each against the others; one pass over the sorted list |
| `period_summary` | the vehicle's stops, `from` and `to` local dates (inclusive, each optional) | `PeriodSummary` as described above, with the number of measured segments |
| `year_summaries` (server only) | the vehicle's stops | per calendar year, newest first: its period summary and the kilometres between the readings |
| `CostPeriod` (server only, `costs.rs`) | stops and costs, one by one | their counts, litres, fuel and other costs, categories: the one rule for a month, a year and a filtered history |
| `cost_per_km` (server only) | everything paid, kilometres or none | 2 decimals, or none |
| `cost_years` (server only) | the vehicle's stops, its costs (`DatedCost`: `local_date`, `category`, `amount_vehicle` or none) | every year with a stop or a cost, newest first: its `CostPeriod`, those of its twelve months, cost per km, and the year of `year_summaries` unchanged |
| `next_due`, `renewed_until`, `notice_deadline`, `add_months` (server only, `plans.rs`) | what is due, the interval, when and at which reading it was done; the term of a contract | what is due next, or nothing; the end of the running term; the last day to give notice |
| `Odometer` (server only) | the readings of stops and costs, the day | the last reading, km per day, the estimate for a day, the day of a reading and (0.18.0) the kilometres of a year at today's pace, from readings 90 days apart |
| `due_stage`, `notice_stage`, `due_standing`, `notice_standing` (server only) | what is due or the deadline, the lead, the `Odometer`, the day | the stage a reminder is at and since when; how a list shows it |
| `Period::range` (server only, `stats.rs`) | a period (`Last3Months`, `Last12Months`, `Year`, `All`), the day as a `Clock` (today, and when the vehicle was archived; also for the functions below), the dates of the first and last stop (`stop_dates`) | `PeriodRange`: its dates, the span to compare with, whether it is the running year, how it is cut (`Entries`, `Months`, `Years`); `buckets()` with each month or year, its dates in the period and its state (before the first stop, over, running, ahead, after the archive); `months()` for a mean per month |
| `totals` (server only) | the vehicle's stops, a period, the day | `Totals`: `period_summary` of the period and of the span compared with, and one of each bucket, all by the same code |
| `compare` (server only) | two sides (`Measured`: stretches, kilometres, litres or money) | `TooLittle`, `Same`, `Less` or `More`: 3 stretches and 1,000 km on both sides, 3 % |
| `consumption_stats` (server only) | the vehicle's stops, a period, the day | `Totals`, the comparison, every measured stretch as a point with the mean of three, lowest and highest, summer and winter half, the stretches that do not count with the reason, stops before the first and after the last measuring point |
| `fuel_cost_stats` (server only) | the same, the decimals of the vehicle's currency | `Totals`, the comparison of fuel per 100 km, the months that count and the mean per month, the stops as entries for 3 months |
| `stop_stats` (server only) | the vehicle's stops, a period, the day | `Totals`, the medians of days between stops, litres per stop and kilometres per tank with how many values each has, stops after a missing one |
| `price_stats` (server only) | the vehicle's stops as `PriceStop` (`id`, `occurred_at`, `local_date`, `odometer_km`, `currency`, `fuel` (that of the vehicle for a stop that names none), `pump_price_per_l`, `paid_total`, `volume_l`), a period, the day | currency and fuel of the lines, pump and paid price per stop, lowest and highest of each, how many stops are left out as free, another currency, another fuel |
| `distance_stats` (server only, `distance.rs`, 0.18.0) | the vehicle's stops, a period, the day | the kilometres from reading to reading (the same walk as in `year_summaries`) of the period, of the span compared with and of each quarter or year (`PeriodRange::in_quarters`), per day, the ways for 3 months, stops without a reading |
| `savings_in`, `saving_stats` (server only, `savings.rs`, 0.18.0) | the `savings` of a stop with its rate and the amount paid in the vehicle's currency; the vehicle's stops as `SavingStop`, a period, the day | the same in the vehicle's currency; paid, discount, rest and vouchers of the period, of the span compared with and of each month or year, the stops for 3 months, whether there ever was any |
| `mean_tile`, `since_tile`, `recent_tile`, `price_tile`, `fuel_month_tile`, `per_tank_tile`, `year_compare_tile`, `cost_tile`, `distance_tile`, `savings_tile` (server only, `tiles.rs`) | what the function of the page needs, the day | the number of the page for the tile's dates, its base, `TilePeriod` (the dates, and since when it is logged) and `TileMissing` or none |

### Plans

Rules of 0.12.0, tested as a table of cases in `calc/tests/plans.rs`.

- **What comes next.** `repeat_from` `done`: the day it was done plus the interval; `schedule`: the last due date plus the interval, leaving out what has passed by then. Months keep the day that was typed (31 January, 28 February, 31 March).
  By kilometres in the same way, from the reading typed with the cost, else from the estimate for that day. With a date and kilometres each moves by its own interval; the one without an interval goes. A task without anything left ends; a contract does not.
- **Estimate.** Km per day between the first and the last reading of the last 90 days, at least 14 days apart; else the same over all readings; else none. A cost whose reading a fuel stop contradicts does not count.
  An estimate may say "soon" and "due", never "overdue". Without one a plan by kilometres is told at each new reading inside the lead until it was told.
- **Stages** per occurrence: early (the lead begins), due, overdue (7 days after the date or after the first real reading at the mark). Contracts: early 60 days (or the plan's own lead) and due 14 days before the notice deadline, nothing after it.
- **Lead**: the plan's, else the person's, else 30 days and 1000 km. One that is not the plan's own is at most 7 days per month of the interval and a fifth of its kilometres. *Why: 30 days ahead of a monthly payment would be always.* A contract's own lead is for its notice deadline, not for its payments.
- A list says "overdue" from the first day after the date, a reminder after a week.

### Statistics

Rules of 0.16.0 in [statistics.md](statistics.md), "The history behind each number"; tested as tables of cases in `calc/tests/stats.rs`.

- **No second rule for a number.** `period_summary` and the statistics add up through the same three steps (`PeriodSummary::add_stop`, `add_segment`,
  `finish`), and "the last 12 months" is one function (`months_until`). A test compares every period and every bucket with `period_summary`,
  `year_summaries` and the months of `cost_years`.
- **The clock comes in** as `today`, the user's date. The functions take the stops in any order.
- **Linear.** The stretches are calculated once per call, then every stop and stretch goes into its bucket by its date (the number of its month or
  year), without searching. `year_summaries` does the same since 0.17.0. A test runs everything, the tiles too, over 1,000 and over 5,000 stops and counts how often an ID is compared or copied: five times the
  stops may not cost eight times the work. No clock in the test.
- **Exact.** Sums and medians are exact; values per 100 km (2 decimals), prices (3) and the mean per month (the currency's decimals) are rounded once.
  The 3 % of a comparison are checked on the sums, without a division.
- **No text.** A comparison is a kind, a reason is a kind, a bucket is a key with dates; the page words them.

### Summary and month totals (API)

Calculated for every answer from the vehicle's stops, all read in one snapshot; nothing derived is stored. Everyone with
a role for the vehicle may read them, also in the archive. Periods go by the stops' `local_date`.

- `GET /vehicles/{vehicle_id}/summary?today=YYYY-MM-DD`. The client sends the user's date, because the server does not know the
  time zone; accepted from 1886 to tomorrow in UTC (`422` on `today`: `required`, `invalid`, `out_of_range`).
  - `averages`: `period_summary` from the same day a year earlier (28 February for a leap day) to `today`, both
    included. `full_period` is false while the first stop is later than that day; `from` is then the first stop's
    date. `segment_count` 0 means no average.
  - `last_30_days`: amount paid and stops of the 30 dates up to and including `today`.
  - `last_stop` (the normal answer for a stop, in its own currency), `last_odometer` and `last_coupon_per_l` (with its
    currency): the newest stop, the newest with a known reading, the newest with a coupon, also when they are older
    than any period.
  - `recent_prices`: pump prices of up to 6 of the newest stops that were not free, in the currency of the last of them, oldest first, so a
    line never mixes currencies.
  - `tiles` (0.17.0): only when the query has `tiles=` with IDs separated by commas, an object with one entry for each. All other fields stay as they are for good: an
    older app reads them, and so does a newer one whose server went back to an older release. Rules in [statistics.md](statistics.md), "The tiles each user chooses".
    - Every entry has `state` (`ok`; `too_little`: show what is missing; `not_possible`: leave the tile out), `missing` (`null` when `ok`; `stop`, `full_tanks`, `prices`,
      `months`, `stops`, `readings`, `year_before`, `distance`, `costs`, `savings`, `station`), `period` (`from`, `to`, `since`: the first entry when that is later than `from`) and `value`,
      then what belongs to the tile: its base, at most 12 points, the amount compared with. Each ID has its type in the API document.
    - **An unknown ID in the query is left out of the answer and is no error**; so is a repeated one. *Why not `422`: the app and the server are not always of the
      same release (an open tab after an update, a server that went back), and one tile the server lacks must not take the whole overview away. The page sees by
      the missing entry which one it is, and leaves that tile out.* When a choice is stored it is the other way round, see below.
    - **Releases up to 0.16.0 refuse the parameter itself** (`422`, `today`: `invalid`, as for every unknown one). So the app sends `tiles` only when `GET /me` has `board`,
      which came with it, and asks once more without `tiles` after such a `422`.
    - Prices, costs, savings and stations are read from the database only when a tile needs them, in the same snapshot.
- `GET /vehicles/{vehicle_id}/years` (0.7.0): for every year with a stop its number of stops, litres, amount paid, kilometres driven, consumption
  and cost per 100 km (rules: [statistics.md](statistics.md)). Calculated from all stops at every request with `year_summaries` in
  `gefuel-calc`, access like the summary. *Why no `today`: every year is there as it is; which one is the current one the app knows.*
- `GET /vehicles/{vehicle_id}/costs/years` (0.10.0): for every year with a stop or a cost `total`, `fuel_total`, `other_total`, `stop_count`, `volume_l`,
  `cost_count` and `groups` with their categories (only those with a cost), the same for each of its twelve `months`, `cost_per_km`, and in `fuel` the year exactly as `/years` gives it (`null`
  without a stop). `/summary` and `/years` stay about fuel. *Why its own endpoint: the released app reads the others.* Whatever needs these numbers later calls `api::costs::load_years`.
- `GET /vehicles/{vehicle_id}/stats/consumption`, `/stats/fuel-costs`, `/stats/price`, `/stats/stops` (0.16.0): the history behind each tile. Rules in
  [statistics.md](statistics.md); every one is a function of `gefuel_calc::stats`, `api/stats.rs` only asks and words the answer.
  - Query: `today` as for the summary, and `period=3m|12m|all` or `year=YYYY` (1886 to 9999); neither: `12m`. `422` on `today`, `period` (`invalid`,
    `not_allowed` beside `year`) and `year` (`invalid`, `out_of_range`). Any other name below `/stats/` is a `404`.
  - *Why four routes and not one with a tagged answer: the page knows which statistic it asks for, so its answer has one type and nothing to tell apart.*
    What is the same has the same type in each: `StatPeriod`, `StatTotals`, `StatBucket`.
  - `period`: the dates (`span`), those compared with, `running`, the grain, the dates of the first and last stop, and the `years` with a stop.
  - `totals`, `compared` and every bucket hold the same numbers: stops, litres, paid, mean price paid per litre, and the measured stretches with their
    kilometres, consumption and fuel per 100 km. `totals` or `compared` is `null` when its dates end before the first stop: nothing was logged, which is not
    "nothing paid". A verdict is a code (`too_little`, `same`, `less`, `more`) and `null` without `compared`; `paid_total` and the number of stops have none.
  - Prices are shown stop by stop in every period, without buckets and without a comparison; their currency is that of the lines, not always the vehicle's.
  - What does not count is given as numbers or entries with a reason, stops with their ID, so that the page can lead to them.
  - The admin's switch for costs changes nothing here: this is fuel.
- `GET /vehicles/{vehicle_id}/stats/distance` (0.18.0): the same query, `StatPeriod` and bucket states, a module of its own (`api/stats_distance.rs`). `period.grain` is
  `quarters` here where the others say `months` (keys `2026-Q4`). `totals` is `null` and a bucket's `driven_km` too when no way ends there; `compared_km` is `null` unless
  the readings go back to the first day compared with. `year_estimate` and `archive_km` do not depend on the period.
- `GET /vehicles/{vehicle_id}/stats/savings` (0.18.0): the same query and `StatPeriod`. It has `possible`: `false` when the vehicle never had any savings, then the app does
  not offer the page. Its stops are read only when asked for, also for the tile.
- `GET /vehicles/{vehicle_id}/stats/stations` (0.18.0): the same query and `StatPeriod`, but neither buckets nor a comparison (`grain` is `entries`). It groups with `src/stations.rs`,
  lists 100 stations at most and says in `left_out` what the others add up to.
- `GET /vehicles/{vehicle_id}/fuel-stops/months`: stops and amount paid per calendar month, newest first. *Why from the
  server: the history is paged, so the client cannot add up a month.* It takes the filters `year` and `q` of the list
  (0.6.0); the months then count only the stops that match, and months without any are left out. *Why: a head that says
  "5 stops" above two rows looks like an error, and so the months always add up to `matching`.*
- Totals and averages are in the vehicle's currency and use the amount paid.

### Stations (API, 11b)

`GET /vehicles/{vehicle_id}/stations?q=&limit=`, for everyone with a role for the vehicle. Nothing is stored (no table,
no migration): the answer is made from the vehicle's stops that are not deleted and have a station name
(`src/stations.rs`, plain code with unit tests, no floating point). Each entry: `name` (as written on the newest stop of
the group), `lat` and `lon` (those of the newest stop of the group that has some, else `null`), `visits`,
`last_visit` (the date as entered on the newest stop), `osm_id` (0.8.0, `null` without one), and of the newest stop that was not free (0.11.0; `null` when all were, 0.15.0) its date `last_price_date` (0.15.0) and `last_price_per_l` at the
pump, `last_currency` and, only when it was not the vehicle's, `last_fuel_type` with `last_fuel_type_other`.

- **The same OSM ID is the same station** (0.8.0), before every other rule and whatever the names and places: the user's name
  wins, and a new name for a station of the map is only the name on the stops. Two IDs are two stations, also with one name side
  by side. A stop without an ID joins a station with an ID only by the rule below, by name and place. *Why never by the place alone:
  more than half of the Swiss stations have another one within 500 m, 15 % within 100 m.*

- Also behind the statistic of the stations (0.18.0), there with the visits of a period.
- **Grouping**: by name, ignoring case and repeated spaces. The same name in places further apart than 500 m is
  several stations (chains have many): a stop with coordinates joins the nearest group of its name whose newest member
  is within 500 m, else it starts one, going through the stops by time. The distance is a flat approximation in whole
  numbers: millionths of a degree, 111 195 m per degree of latitude, the cosine of the mean latitude from a table of
  whole degrees, the shorter way over the 180th meridian. A stop without coordinates joins the group of its name that
  has the member nearest in time (a tie goes to the larger, then the older group); if no stop of that name has
  coordinates, they are one group.
- **Order**: most visits first, then the most recent visit, then name and place, so the answer is the same every time.
- `q`: a part of the name, ignoring case and repeated spaces; every other character stands for itself (`%`, `_` and
  `\` have no special meaning, there is no SQL pattern behind it). Up to 100 characters (`422` on `q`: `too_long`).
  `limit` 1 to 100 (the most is for "Nearby", section 10), default 5 (`422` on `limit`: `invalid`, `out_of_range`).
- *Why derived and not a table: a shared vehicle then has one list for everyone, a deleted or corrected stop corrects
  it at once, and there is nothing to keep in step or to purge. A vehicle has some thousand stops at most, so reading
  them is cheap; if that ever changes the grouping can move into a job without changing the answer.*

### Export (API, step 15)

Three `GET` endpoints, all in the access matrix: `/vehicles/{vehicle_id}/export-costs.csv` (0.10.0, the same for costs), `/vehicles/{vehicle_id}/export.csv` (`VehicleAccess<Read>`: every role;
a vehicle one cannot see gives the one `404` of section 7) and `/me/export.json` (the signed-in user). Formats and
columns: [data-model.md](data-model.md). Plain functions in `src/export.rs` (unit tests), queries in `src/db/export.rs`,
the endpoints in `src/api/export.rs`.

- **Snapshot.** One `REPEATABLE READ` read-only transaction per export, so vehicles, plates and stops belong together
  even while others log stops.
- **Memory.** The stops are read row by row (`fetch`, no `fetch_all`) and written into a body stream in chunks of about
  32 KiB through a channel with room for two: memory is a few chunks, however many stops there are (a test with 10 000
  stops checks that the file arrives in many small pieces and without `Content-Length`). A client that does not read
  for a minute, or an export that takes ten minutes, is dropped and its transaction ends. At most four exports run at
  once (each holds a database connection); another waits up to five seconds, then `429` with `Retry-After`.
- **Failure.** What can fail before the first byte (no access, unknown vehicle) gets the usual JSON error. A failure later
  aborts the response, so the client sees a broken download and never a file that looks complete but is cut off.
- **Headers.** `Content-Type` `text/csv; charset=utf-8` or `application/json`, `Content-Disposition: attachment;
  filename="..."` with an ASCII name (letters, digits, `-`, `.`: nothing from the vehicle's name can end the header or
  hold a path), `Cache-Control: no-store` (also set for all of `/api`), `X-Content-Type-Options: nosniff`.
- **Audit.** `vehicle_exported` (target: the vehicle, detail the format) and `backup_exported` (detail: the number of
  vehicles); never contents. *Why: an export of everything is something an admin may need to see when an account is
  taken over.*
- **No migration.** Everything is read from existing tables. Every `fx_source` value is written as stored.

### Several stops at once (API, 0.6.0)

One endpoint, `POST /vehicles/{vehicle_id}/fuel-stops/batch` (`VehicleAccess<Write>`), for the actions on a selection:

- Request: `action` (`delete`, `restore`, `set_station`), `stops` (1 to 200 pairs of `id` and `version`, no ID twice), for
  `set_station` the station fields of a stop, for `delete` `on_gap` and `next_stops`. Unknown actions and more than 200
  stops are `422`, and so is a field that belongs to another action.
- Answer: `200` with one result per stop, in the order of the request: `done` (with the new `version`), `skipped`
  (`changed` with the present stop, or `gone`) or `refused` (with the code the single endpoint gives, e.g.
  `odometer_out_of_order` with the neighbours). A request that is wrong as a whole (sign-in, access, shape) and the question
  about consumption (`409`) are ordinary errors, and nothing was done.
- One transaction with the vehicle's lock, one savepoint per stop. *Why: a stop that is refused must not undo the others,
  and a crash must not leave half an answer.* The database decides stop by stop with the same functions as the single endpoints:
  no second set of rules. The vehicle's stops are read once and kept up to date in memory, not read again for every stop.
- Each stop gets its own audit entry, like a single action, and so does each mark.
- **Delete**: only a stop in exactly the version sent. `on_gap` as for one stop, see "Deleting several stops":
  `ask` answers `409 consumption_gap` with `next_stops` (every stop to mark, oldest first) and changes nothing; `mark` with these
  `next_stops` deletes and marks in the same transaction. If a stop that needs a mark now is not among those sent, or not in
  that version, the answer is `409` again with the present list and nothing is done; one that needs no mark any more is ignored.
- **Restore** (undo) with exactly the stops that were `done` and the versions the deletion answered, from the oldest stop to the
  newest. A stop that no longer fits is `refused` and stays deleted. One that is there already is `done` as it is, like in the
  single endpoint. One that was deleted *again* since (another version) is `gone`: that was somebody's later decision.
- **Set station**: replaces name and pin and nothing else; without coordinates the old pin goes, it belonged to the other
  station. A name is required, so a forgotten field cannot empty 200 stations. A stop that has exactly this station already is
  `done` without a new version, also when its version is another one: there is nothing to overwrite.
- **A repeat after a lost answer is harmless**: stops that the first request deleted are `skipped`/`gone` (a deletion always
  raises the version by one, so the undo is still possible with the sent version plus one), restored ones and those with the
  new station are `done`.
- The client always sends the IDs and versions it means, never "everything that matches". *Why: what the person saw and
  counted is what changes, also when somebody else logs a stop meanwhile.* "Select all that match" therefore first loads
  the missing pages (at most 200 per page) and more than 200 go in several requests, one after the other, with the results
  added up. The first request that fails ends it: the rest is not tried, and what got no answer is reported as not known, not as failed.
- **The question for more than 200 stops** is asked once, before the first deletion: `POST /vehicles/{vehicle_id}/fuel-stops/gaps`
  (`VehicleAccess<Write>`, 1 to 5000 pairs of `id` and `version`) answers with the `next_stops` of a deletion of all of them and changes
  nothing. *Why its own request: `ask` deletes when there is nothing to ask, so the question for the second part would come
  after the first part is gone.* The answer then holds for every part, and the parts go **from the newest to the oldest**:
  - "Leave them out": every part marks what it needs itself (`ask`, and at `409` `mark` with the list in the answer), so the consumption is
    right after every part, also when the next one fails. In this order a mark never lands on a stop that a later part deletes. The marks can differ
    from those of one single deletion (one more on a stop that ends up as the first, or one fewer in a stretch that is left out
    already); the numbers are the same.
  - "Only delete", or nothing to ask: the parts go without marks. If nothing was asked and it breaks off in between, the report
    says that the consumption may look too low until the rest is gone too.
  - The undo goes the other way round, from the oldest part to the newest, so the part that set a mark takes it back last. A stop that is
    refused in one part is not known to the marks of another: then a stretch may count that should not (rare; more
    than 200 stops, and a stop logged in between).
- **An answer that got lost**: the app remembers which versions it sent. When the next attempt finds these stops gone, they count as
  deleted by it, and the undo includes them.
- Duration, measured on a vehicle with 2,000 stops (release build, database on the same machine): the question 10 ms; 200 stops
  deleted with 200 marks 0.6 s, restored with them 0.45 s, given a station 0.4 s. That long another *write* to the same vehicle
  waits; reading and other vehicles do not. `tests/server/history.rs` has the measurement (ignored in normal runs).
- CSV of a selection: `POST /vehicles/{vehicle_id}/export.csv` (`VehicleAccess<Read>`) with `ids`, 1 to 5000; same columns, limits,
  breaking off and audit entry as the whole export (with the number of stops). A stop that vanished is missing in the
  file; the header `X-Exported-Stops` says how many are in it, counted in the same snapshot, and the app tells the difference.
  This route and its sibling for costs take a body of up to 256 KiB and `gaps` one of up to 384 KiB, every other one 64 KiB.
- The list gets the filters `year` (dates as entered) and `q` (part of the station name, the note or a tag) and `limit` up to
  200. `q` ignores case, accents and repeated spaces (`name_search_key`, as for people); there is no pattern behind it, so `%`
  and `_` are ordinary characters. "ß" and "ss" are different.
  - `matching`: number, litres and amount paid (vehicle's currency) of everything that matches, on every page.
  - `years`: every year with stops, newest first, whatever the filter says: the choices the page offers.
  - Consumption is always calculated from all stops of the vehicle, never from the filtered ones.

### Test tables

Pricing (2 decimals unless said):

| # | Case | Expected |
|---|---|---|
| P1 | 42.37 L, typed total 78.81 | price 1.860 |
| P2 | 42.37 L, typed price 1.859 | total 78.77 |
| P3 | 2.50 L, typed price 1.850 (midpoint 4.625) | total 4.63 |
| P4 | 40.30 L, total 70.00, coupon 0.05 (midpoint 67.985) | paid 67.99, paid price 1.687, pump price 1.737 |
| P5 | 42.37 L, total 78.81, coupon 0.05 | paid 76.69 |
| P6 | no coupon | paid = total |
| P7 | 10 L, total 0.40, coupon 0.05 | `coupon_too_large` |
| P8 | currency with 0 decimals: 30.55 L, typed price 171 | total 5224 |
| P9 | volume 0, negative, 4 decimals; total with 3 decimals in a 2-decimal currency; negative price; coupon 0 | errors |
| P10 | P5 with paid typed as 76.70 | paid 76.70 kept, paid price 1.810 |
| P11 | Typed paid amount above the pump total (78.81, paid 80.70); 0; negative | kept, paid price 1.905; kept, paid price 0.000; error |
| P12 | Free: total 0, price 0, 0 decimals; paid typed as 0; with a coupon; with an amount paid | everything 0; the same; `not_allowed` on `coupon_per_l`; on `paid_total` |

Savings (`savings` in the same file):

| # | Case | Discount, rest |
|---|---|---|
| R1 | 25.00 L, total 50.00, coupon 0.04, paid 48.95 | 1.00, 0.05 |
| R2 | R1, paid as calculated | 1.00, 0.00 |
| R3 | P4 (midpoint 2.015) | 2.01, 0.00 |
| R4 | R1, paid 49.02 | 1.00, -0.02 |
| R5, R6 | No coupon, total 55.52, paid 55.50; paid 57 | 0.00, 0.02; 0.00, -1.48 |
| R7 | Paid = total | 0.00, 0.00 |
| R8 | Currency with 0 decimals | whole amounts |
| R9 | Free | 0.00, 0.00 |

Pump total for an amount after the discount (`before_coupon` in the same file); the amount calculated from it is the given one again:

| # | Case | Pump total |
|---|---|---|
| B1, B2 | 72.90 without a coupon; 40 L x 0.05 | 72.90; 74.90 |
| B3 | 12.34 L x 0.03 (0.3702), 20.00 | 20.37 |
| B4, B5 | Half a cent: 40.3 L x 0.05 (2.015), 68.00; 12.5 L x 0.05 (0.625), 21.87 | 70.01; 22.49 |
| B6, B7 | 0 decimals with half a unit; 3 decimals | 5091; 6.262 |

Currency:

| # | Case | Expected |
|---|---|---|
| F1 | Stop and vehicle in the same currency | rate 1, `same` |
| F2 | Stop EUR, vehicle CHF, EUR-CHF 0.9412, paid 60.00 | 56.47 |
| F3 | Stop CZK (24.500), vehicle CHF (0.9412), paid 1500.00 | rate 0.03841633, 57.62 |
| F4 | Stop CHF, vehicle EUR | rate 1.06247344 |
| F5 | Stop on a Sunday, rates up to Friday | Friday's rate, `fx_rate_date` = Friday |
| F6 | Stop today before publication | Previous working day |
| F7 | Newest rate 8 days old; currency not in the list | rate required |
| F8 | Typed rate | used as typed, `manual` |
| F9 | Conversion result on a midpoint (0.125) | 0.13 |

Consumption (F = full, P = partial, odometer / litres):

| # | Case | Expected |
|---|---|---|
| C1 | F 10000; F 10600 / 42 | 7.00 |
| C2 | F 10000; P 10300 / 20; F 10800 / 36 | 7.00 for the whole segment |
| C3 | Only one stop; first stop partial | no value; litres before the first anchor are ignored |
| C4 | F 10000; F 11500 / 40 flagged; F 12000 / 35 | first segment void, second 7.00 |
| C5 | F 10000; P 10900 / 20 flagged; F 11400 / 30; F 11900 / 35 | first segment void, second 7.00 |
| C6 | F 10000; stop without odometer / 40; F 11000 / 45; F 11500 / 35 | first segment 8.50 (85 L / 1000 km), second 7.00 |
| C7 | Stop without odometer as first stop; as last stop | before the first anchor: ignored; after the last anchor: counted once the segment closes |
| C17 | F 10000; full stop without odometer / 30; F 11000 / 40 | 7.00 (70 L / 1000 km) |
| C8 | The stops of C2 inserted in every order | same result |
| C9 | Edit a full stop to partial; delete an anchor; delete a flagged stop | segments merge or become valid again |
| C10 | Two full stops with the same odometer | void, no division by zero |
| C11 | Odometer going down (must not pass validation; the function still must not fail) | void |
| C12 | Segments 500 km / 30 L and 1000 km / 80 L | average 7.33, not 7.00 |
| C13 | Period borders: segment counted by its end anchor's local date | in exactly one period |
| C14 | Void segment in a period | excluded from consumption, included in cost |
| C15 | Two stops at the same time | stable order |
| C16 | Cost per 100 km with a foreign-currency stop | uses `paid_total_vehicle` |

Full tank at purchase (reading 9500 unless said):

| # | Case | Expected |
|---|---|---|
| B1 | F 10000 / 30; F 10600 / 42 | 6.00, 7.00 |
| B2 | P 9700 / 10; without odometer / 10; F 10000 / 15 | 7.00 (35 L / 500 km) |
| B3 | F 10000 / 30 flagged; F 10600 / 42 | void, 7.00 |
| B4, B5 | A stop dated before the purchase; a reading below it | the purchase does not count: none, 7.00 |
| B6 | First full stop with the reading of the purchase | void, no division by zero |

Odometer order (earlier stop a at 10000 km, later stop b at 11000 km, unless said):

| # | Case | Expected |
|---|---|---|
| O1 | First stop of the vehicle | in order |
| O2 | 10500 between them | in order |
| O3 | 9999.9; 11000.1 | conflict with a and b |
| O4 | Only an earlier, only a later stop | conflict with that one, the other is none |
| O5 | The same reading as a neighbour | in order |
| O6 | Unknown odometer | in order |
| O7 | Neighbours without odometer in between | skipped, a and b count |
| O8 | Edit: compared without itself; moved past its neighbour | in order; conflict |
| O9 | Same instant as another stop | in order |
| O10 | Several stops at a neighbour's instant | the nearest reading counts |
| O11 | Different UTC offsets | instants are compared, not clock times |
| L1 to L4 | Whole lists in one pass: empty; in order; one reading too high; several stops at one instant | the same as each stop against all others; the O cases run through it too |

The vectors split some rows into cases (`C3a`, `C9a` to `C9c`, `C15a` to `C15c`, `F7a` to `F7d`, ...) and add a few
edge cases; `testdata/calc/*.json` is the full list.

## 6. Authentication

### Passwords

- Argon2id, 64 MiB memory, 3 passes, 1 lane, 16-byte salt, PHC string. *Why: at or above current OWASP and RFC 9106
  guidance; about half a second on a small ARM board.* Measured in M0; the parameters are constants.
- Hashing runs off the async threads, at most 2 at a time. At most 32 more wait, each for at most 5 seconds; beyond
  that the answer is `503` with code `busy` and `Retry-After: 5`, and the attempt does not count as a failure.
  *Why: a login flood cannot use up memory or pile up requests without end.*
- A hash with older parameters is redone at the next login, only if the stored hash is still the one that was
  checked (a password changed in between is never overwritten). Accepted risk: a login against a hash with older,
  cheaper parameters answers faster than one against a current hash, which tells that the account exists and has
  not logged in since the parameters changed. Such hashes disappear with the next login.
- Usernames: ASCII letters, digits, `.`, `_`, `-`, 1 to 64 characters. Typed in any case, stored and compared in
  lower case. *Why: no look-alike Unicode names, one form for pauses and uniqueness.*
- Rules: 12 to 128 characters, no composition rules, not in a built-in list of the most common passwords, not the
  username.
- Unknown usernames take the same time and get the same answer as wrong passwords.

### Sessions

| Topic | Decision | Why |
|---|---|---|
| Storage | Server-side; the cookie holds 32 random bytes, the database only their SHA-256 | A database dump cannot be used to log in |
| Cookie | `__Host-gefuel_session`; `HttpOnly`, `Secure`, `SameSite=Lax`, `Path=/` | Not readable by scripts, HTTPS only, bound to the host |
| Lifetime | 30 days without use (extended on use), 180 days at most | A phone at the pump must not ask for a login; stolen cookies still end |
| Rotation | New ID at login, after the TOTP step, on password change, on linking a new single sign-on identity (the new session keeps the old step-up time). A password change ends all other sessions; so do switching TOTP on (confirm) and off (the current session stays). A TOTP reset by an admin or `gefuel admin reset-totp` ends all sessions of that user | No session fixation; a lost phone or a borrowed session does not outlive a change of the second factor |
| Step-up | Password, TOTP, single sign-on links and tokens can be changed only within 10 minutes of typing the password or signing in anew at the identity provider: `sessions.authenticated_at` is set at password login and password change, from the ID token's `auth_time` at an OIDC login (none: no step-up, so a silent sign-in with an old provider session gives none), and anew by `POST /me/reauthenticate` (the password again, counted and paused like a wrong current password) or a `reauth` flow through the provider (`POST /me/oidc/reauthenticate`); otherwise `403 reauthentication_required` | A borrowed unlocked phone cannot take over the account |
| Sign-out without a connection | The app sends it before anything else with the next connection, and lets nobody in before (section 8) | The cookie outlives the tap on "Sign out" |
| Overview | Settings list the user's sessions (device, signed in since, last use) with "sign out" (0.20.0; `GET /me/sessions`, `DELETE /me/sessions/{id}`), and sign out all others at once (`DELETE /me/sessions`, audit `other_sessions_revoked` with their number). No step-up: ending a session gives nobody anything. Somebody else's session answers `404`. The push messages of a signed-out device end with its session | Lost phone |
| Other cookies | Only one more, during an OIDC redirect: `__Host-gefuel_flow`, 10 minutes, deleted at the callback | Strictly necessary; binds the login to the browser that started it |

### CSRF

- Every request that is not `GET` or `HEAD` and carries the session cookie must have `Sec-Fetch-Site: same-origin`,
  or, if that header is missing, an `Origin` equal to `PUBLIC_URL`. Otherwise 403.
- Bodies must be `application/json`; no CORS headers are ever sent; `GET` never changes anything.
- Requests with a bearer token and no cookie are exempt. *Why: no browser adds a bearer token by itself.*
- `POST /channels/unsubscribe/{token}` is exempt (0.14.0): a mail provider sends a form there, without a cookie. The route does not look at who is signed in.
- No CSRF tokens. *Why: the checks above cover it without state in the page.*

### TOTP

- RFC 6238: SHA-1, 6 digits, 30 seconds, one step of tolerance, 160-bit secret. *Why: works with every
  authenticator app.*
- The secret is encrypted with `SECRET_KEY` (XChaCha20-Poly1305, random 24-byte nonce, the user ID as associated
  data), behind a one-byte format version. A used time step cannot be used again (`last_used_step`, checked
  under a row lock, so the same code sent twice at once passes once). A changed `SECRET_KEY` makes TOTP codes
  and recovery codes fail; an admin's reset or `gefuel admin reset-totp` is the way back.
- Set-up (`POST /me/totp/setup`, needs the step-up): the server sends the secret as text, the `otpauth://` URI (a
  link that opens the authenticator app on the same phone) and the QR code as rows of modules, which the page
  draws as one SVG path (no image service, no inline markup). `POST /me/totp/confirm` with a code switches it on
  and returns 10 recovery codes once (12 characters of Crockford's base 32, 60 bits, shown as `xxxx-xxxx-xxxx`;
  stored as HMAC-SHA-256 of user ID and code under a key derived from `SECRET_KEY` with HKDF-SHA-256, info
  `gefuel-recovery-v1`). *Why: a database dump alone does not allow testing guesses offline.* A set-up that is
  not confirmed does not count and is replaced by the next one. `POST /me/totp/recovery-codes` (step-up and a
  current code) replaces the recovery codes with 10 new ones.
- Login with TOTP: the password step answers `202` (`{"second_factor": "totp"}`) and creates a `totp_pending`
  session that can only call `POST /auth/totp` (a public route that needs that session); success turns it into a
  new active session (new ID). It lives 5 minutes from its creation and for 3 wrong codes, and is never
  extended; while it lives, other requests are refused without removing its cookie, except `POST /auth/logout`,
  which ends it ("Back" on the code step). A recovery code is accepted in place of a TOTP code. Only a complete
  login makes a network known. If TOTP was removed while the session waited, the answer is
  `401 totp_reset` (sign in again), not a failure.
- Wrong, replayed and malformed codes are counted and paused like wrong passwords (the same rules), under their
  own key per user (`totp:<id>`), so a known password does not help against the pause. Known networks are not
  exempt from the account-wide pause for codes. *Why: whoever reaches the code step has the password; the
  exemption protects owners against strangers, not against someone who knows the password.*
- Besides the pauses, wrong codes are counted per account until a code is accepted (`failed_codes`, not
  limited to a day). From 100 on, TOTP codes are refused (`422`, `code: locked`); a recovery code still signs in
  and clears the count, as do an admin's reset and `gefuel admin reset-totp`. The successful TOTP step reports
  the count (`failed_code_attempts`), and the start page tells the user when it is above 0. *Why: with 3 codes
  per password step and the pauses, guessing 6 digits is slow but would otherwise never stop.*
- Switching off needs the password and a code (or a recovery code). An admin can reset another user's TOTP
  (`DELETE /admin/users/{id}/totp`, needs the admin's step-up, audit log), not their own (that goes through the
  settings with password and code). `gefuel admin reset-totp` does the same from the host.
- A login through OIDC does not ask for Gefuel's TOTP. *Why: the identity provider is responsible for its own
  second factor.*

### OIDC (optional per instance)

- On when `OIDC_ISSUER`, `OIDC_CLIENT_ID` and `OIDC_CLIENT_SECRET` are set. Authorization code flow with PKCE
  (S256), `state` and `nonce`; scopes `openid profile email`; ID token signature, issuer, audience, expiry and nonce
  are checked.
- Discovery happens on first use, not at startup. *Why: the app must start while the identity provider is down.*
  The provider metadata and keys are cached for an hour, then used further while one refresh runs in the
  background; a token signed with an unknown key fetches them again (at most every 10 seconds). A failed
  discovery is remembered for 15 seconds (requests do not queue up behind one slow attempt after another), and
  one fetch runs at a time. Only asymmetric signatures are accepted; multiple audiences are refused, and `azp`,
  if present, must be the client ID. Outbound requests follow no redirects, time out after 10 seconds
  (discovery: 15 seconds in all) and read at most 1 MiB. The issuer must be `https://`; `http://` only for a
  provider on the loopback address or while `PUBLIC_URL` itself is `http://localhost` (development, browser tests).
  With an `https://` issuer, every endpoint (authorization, token, keys) and every request must be `https://`
  too. The web app opens only an `http(s)://` authorization URL.
- RFC 9207: an `iss` in the provider's answer must be the issuer; if the discovery document says
  `authorization_response_iss_parameter_supported`, it must be there.
- Linking and the step-up through the provider (`purpose` `link`, `reauth`) ask for `prompt=login` and
  `max_age=0` and accept only an ID token whose `auth_time` is at most 60 seconds old. *Why: a borrowed,
  unlocked phone with a session at the provider must not link the borrower's own identity (a permanent way in
  without TOTP) or pass the step-up silently.*
- Redirect URI: `PUBLIC_URL` + `/api/v1/auth/oidc/callback`.
- Routes: `POST /auth/oidc/start` (public, same-origin, rate limited like the login; returns the provider's URL
  and sets the flow cookie), `GET /auth/oidc/callback` (public; a top-level GET from the provider, so no origin
  check: the single-use `state` bound to the flow cookie protects it; it answers with a redirect to the page the
  flow came from, with `?oidc=linked`, `?oidc=reauthenticated` or `?oidc_error=<code>`), `GET /me/oidc`,
  `POST /me/oidc/link` (step-up), `POST /me/oidc/reauthenticate` (`409 no_linked_identity` without a linked
  identity; the identity the provider vouches for must be one of the user's, else `other_identity`),
  `DELETE /me/oidc/{id}` (step-up; refused with `409 last_sign_in_method` when the user could no longer sign in).
- First password for a provider-only account: `POST /me/password` without `current_password` works only while the
  account has no password and needs the step-up (`403 reauthentication_required`: the provider's `auth_time` or
  `POST /me/oidc/reauthenticate`). The new password follows the usual rules, every session of the user ends and
  a new one starts for this browser (it keeps its `auth_method`), audit `password_changed` with
  `first_password: true`; same rate limit as a password change, but nothing is guessed, so nothing is paused. A
  user who has a password must still send `current_password` (`422 required`). Admins cannot set a password for
  such an account (`409 single_sign_on_only`). From then on the password form works for it, with TOTP if it is
  on (TOTP set-up already works for provider-only accounts through the step-up). Under `break_glass` the
  password form stays closed for a non-admin, so the password only helps again after the setting is `all`.
  *Why: the provider may be down or gone, and a second way in should not depend on an admin.*
- A login through the provider creates a new session (the old cookie's session ends); its step-up time is the
  token's `auth_time`. Linking a new identity replaces the session and keeps its step-up time; linking one that
  is the user's already changes nothing. The web app's step-up asks for the password, offers "confirm with
  {provider}" when an identity is linked, and only that when the user has no password.
- A disabled user, or an identity linked to nobody, gets the same answer (`not_linked`).
- Every refusal of a callback that used up a flow is audited (`oidc_login_failed`); one without a flow (forged,
  replayed, stale) is logged and audited at most once a minute per network.
- The settings show the `display_label` next to each link, so a link to someone else's account stands out. It
  is never used to find an account.
- Linking: an identity is the pair (issuer, subject). It is linked to a user in exactly three ways: a logged-in
  user connects it in the settings; a person accepts an invitation with it; or `OIDC_SIGNUP=open` creates a new user
  at first login. **Never by matching email addresses.** *Why: an email claim must not take over an account.*
- The identity provider only says who someone is. Roles and vehicle access stay in Gefuel.
- Logout ends the Gefuel session only.

### Break-glass

- Instance setting `password_login`: `all` (default) or `break_glass` (only admins with a local password may use
  the password form; everyone else uses single sign-on).
- The app refuses any change that would leave no enabled admin with a local password. `break_glass` is in force
  only while OIDC is configured (without it everyone uses the password form) and can only be chosen then
  (`PUT /admin/instance/password-login`, step-up, audit log). The password form answers
  `403 password_login_disabled` to a non-admin only after the password was found correct, and audits it
  (`password_login_refused`, at most once a minute per user). *Why: a wrong password is counted and paused as
  always, and a correct one leads to a clear message instead of a dead end.*
- Switching to `break_glass` while enabled users without admin rights have no linked identity answers
  `409 users_without_single_sign_on` with their number (`affected_users`) unless the request says
  `confirm: true`; the administration shows the number and asks. Sessions that are open stay open (also those of
  users signed in with a password); only new password sign-ins of non-admins are refused.
- `gefuel admin enable-password-login` sets `password_login` back to `all` from the host (audit log).
- Admin user list (`/admin`, `GET /admin/users`, 100 per page in username order): role, disabled, the sign-in
  methods (password, TOTP, number of linked identities) and the last activity; never anyone's vehicles. Admins can
  disable and enable a user (disabling ends their sessions), grant and remove admin rights, reset another user's
  password to a generated one-time password (shown once; must be changed at the next sign-in; ends their sessions,
  removes their links to single sign-on and lifts their login pauses) and reset their TOTP. Not for other admins: the password and TOTP of another
  enabled admin are never reset through the API (`409 target_is_admin`; remove the role first, or use the host
  command line), so one admin cannot take over another's account; and an account that signs in only through
  single sign-on gets no password this way (`409 single_sign_on_only`). Every change needs the step-up and is
  audited. Changes that concern users run one at a time (the settings row is locked), and under that lock the
  acting admin is checked again (`403 forbidden` if another admin has just disabled or demoted them). The app
  refuses to disable or demote the last enabled admin (`409 last_admin`) and, while `password_login` is
  `break_glass`, the last enabled admin with a password (`409 no_break_glass_admin`). One's own account is changed
  in the settings (`409 own_account`), except that an admin may give up the admin rights while another admin
  remains.
- `gefuel admin reset-password <user>` and `gefuel admin reset-totp <user>` run inside the container
  (`docker compose exec`). *Why: whoever controls the host can always get back in; nobody else can.*
- `reset-password` sets a generated password (shown in the terminal only) or the first line of standard input
  (`--password-stdin`), requires a change at the next login, ends the user's sessions, revokes their open invitations,
  removes their links to single sign-on, lifts their login pauses
  and writes `password_reset` to the audit log. `reset-totp` removes the user's TOTP and recovery codes, ends
  their sessions, revokes their open invitations, lifts the pauses from wrong codes and writes `totp_reset` to the audit log.
  *Why the links go with a password reset: whoever knew the old password may have linked their own identity. Where password
  login is limited to admins, the links of everyone else stay, because the new password would let nobody in.* Unlinking an
  identity in the settings ends the user's other sessions that began at the provider.
  Both need only `DATABASE_URL` and print nothing about other users.

### First run

- At startup with an empty `users` table (in one transaction, under a lock): create `admin` as instance admin with
  `must_change_password`. The password is `INITIAL_ADMIN_PASSWORD` (at least 12 characters, else startup fails), or
  20 random characters written once to the log in a clearly marked line. This is the only secret the app ever logs.
- As long as that generated password was never used, every start creates and prints a new one. *Why: a lost log
  line is no dead end.* A start within 60 seconds of the last generation keeps it (another replica starting at
  the same moment) and logs where to find the line.
- The line starts with `GEFUEL FIRST RUN` and is written straight to stdout in the log format, not through the
  logger: no log level hides it and no log layer copies it. `users.initial_password_generated_at` marks such a
  password; a login with it or any new password clears it.
- **There is no setup endpoint without login.** The wizard is the normal app, reachable only after logging in as
  `admin`. Whoever reaches a fresh instance first cannot claim it without access to the environment or the log.
- A session of a user with `must_change_password` can only call "change password" and "log out"; this is enforced
  in the same central place as all access (section 7).
- Wizard: 1. new password (and optionally a different username than `admin`), 2. instance name, language, default
  currency, 3. TOTP (recommended, can be skipped), 4. connect single sign-on if configured, 5. first vehicle (M1).
  Then `setup_completed_at` is set.
- API (M0 step 10): step 1 is `POST /me/password` with an optional `new_username` (instance admins only); step 2
  is `PUT /admin/instance`; `POST /admin/setup/complete` sets `setup_completed_at`. `GET /me` says
  `setup_pending` (an admin, setup not finished), and the app's routes `/login`, `/password`, `/setup` follow it.
- `GET /api/v1/instance` is public and returns only: instance name, languages, whether OIDC is on and its display
  name, the password-login mode, and the source address of a modified version (section 8). No version, no user data.
- The app's version is only in the answers to signed-in users (`app_version` in `GET /me`, for the page "About Gefuel"). It is not
  compiled into the web app either: its files are public. *Why: a version helps an attacker pick exploits.*

### Rate limiting and lockout

| Limit | Value | Kept in |
|---|---|---|
| Per client network (IPv4 address, IPv6 /64) on login, password change, TOTP, invitation and setup endpoints | 10 per minute | Memory |
| The same, per IPv6 /48 | 30 per minute | Memory |
| The same, for all networks together | 60 per minute | Memory |
| Once those are used up (0.20.0): for all known networks together, those with a successful login to any enabled account in the last 90 days | 30 per minute | Memory (whether a network is known: database) |
| Whoever is signed in, or has typed the right password and now the code, instead of the two lines above (0.20.0) | 10 per minute per user, 30 for all users together | Memory |
| Per account and client network | after 5 failures in a row: 1 minute pause, doubling up to 15 minutes | Database |
| Per account over all networks | 20 failures per hour: 15 minutes pause, except for networks with a successful login to that account in the last 90 days (no exception for TOTP and recovery codes) | Database |
| Wrong TOTP codes per password step | 3, then the password step ends | Database |
| Wrong TOTP codes per account since the last accepted one | 100, then only recovery codes (or a reset) | Database |
| Every API request, before the session is looked up | 600 per minute per client network | Memory |
| Tiles of the map (0.8.0), instead of the line above and the one below | 2400 per minute per client network, 1200 per session | Memory |
| Codes for a mail address (0.14.0) | 3 per hour per user | Memory |
| Mails (0.14.0) | 10 in any minute for the instance | Memory |
| Codes to one address (0.14.0) | 3 per day, whoever asks | Database |
| Wrong codes for a mail address (0.14.0) | 5 per code, 10 per day per user | Database |
| Links to the Telegram bot (0.14.0) | 5 per hour per user | Memory |
| Test messages (0.13.0, 0.14.0) | 5 per hour per user, for push and for each other channel | Memory |
| Ending mails by the link in them (0.14.0) | 30 per minute per client network | Memory |
| Everything else | 300 requests per minute per session or client network | Memory |

- Pauses, never permanent locks (the one exception: TOTP codes after 100 wrong ones, with recovery codes and
  resets as the way out); a correct login from another network stays possible during a network-bound
  pause. *Why: the known username `admin` must not make it easy to lock the owner out.*
- Known networks: after a successful login the app stores a hash of the client network for that account. Such a
  network is not affected by the account-wide pause (its own per-network pause still applies); unknown networks are.
  *Why: an attacker spreading guesses over many networks cannot lock the owner out of the places they normally log
  in from.* If the owner is locked out anyway (new network during an attack), `gefuel admin reset-password` (M0 step
  10) is the way back in.
- **Strangers cannot keep everybody out (0.20.0).** Every one of these requests first needs room in the limits of its network (and /48). Then it draws from one of three budgets:
  - Signed out (login, single sign-on, opening and accepting an invitation as a new person): the 60 of everybody. Once strangers have used them up, a known network draws
    from a reserve of 30. The database is asked only then and only for a network that has not used up its own 10 (one look into an index, `login_known_networks_network_idx`),
    less work than the attempt itself would be.
  - Signed in (password change, step-up, second factor, linking single sign-on, joining a vehicle), and the code step after the right password: a budget of its own, 10 per user
    and 30 for all users. It never touches the 60, so strangers can use up nothing of it.
  - *Why the budgets are bounded: checking a password costs time and memory.* All three together allow 120 a minute, twice as many as before; strangers alone still
    reach 60. *Why not only limits per network: a few hundred rented addresses would then keep the processor busy.*
  - What is told: a refused known network gets the same answer and the same `Retry-After` as an unknown one. That a network goes on during an attack while others do not shows
    that somebody signed in from there. Only who is in that network can see it, only about it, and not which account.
  - What remains: during such an attack a new place, a new account and a network unused for 90 days have to wait. Whoever has an account and signed in from
    several networks can use up the reserve and the budget of the signed-in (3 networks, 3 accounts); disabling the account takes its networks out. Somebody in the same network
    (a hotel, a mobile provider that shares an address) can use up its 10 a minute, also for people who are signed in there.
- Every attempt is recorded as a failure **before** the password is checked, under a database lock on the
  account key, and removed again on success. *Why: a burst of parallel guesses all count; none slips past the
  pause.*
- Unknown usernames are counted and paused exactly like real ones.
- The current password at a password change is counted and paused like a login, keyed by the user's ID. After 10
  wrong current passwords in one session, that session ends (`401`). *Why: a borrowed unlocked phone cannot be
  used to guess the password.*
- Answers are `429` with `Retry-After`. Failures and pauses go to the audit log; refusals by the strict limits and
  during a pause too, at most once per minute per network, or per account when it is known (signed in, or after the
  right password): then the entry names it as the actor and the log its ID.

### API tokens (M3; native apps later)

- Format `gfl_<prefix>_<secret>`, 32 random bytes; shown once; stored as SHA-256 with the prefix for lookup.
- Always expiring (default 90 days, at most 1 year), revocable, with `last_used_at`.
- Scopes such as `vehicles:read`, `stops:read`, `stops:write`, `widget:read`; optionally limited to one vehicle. A token
  can never do more than its user, never admin actions, never account changes.
- Sent as `Authorization: Bearer`. Native apps get a `device` token through a login in the system browser (designed
  with the first native app).
- From M0 the code knows a `Principal` that is either a session or a token, so tokens are added without touching
  the endpoints.

## 7. Authorization

### Roles

| Action | Read-only | Member | Owner | Instance admin (not a member) |
|---|---|---|---|---|
| See the vehicle, its stops, costs, plans (not `owner_only`), stations and statistics; export | yes | yes | yes | no |
| Add, edit, delete, restore stops and costs (any of the vehicle, not only one's own) | no | yes | yes | no |
| Add, edit, delete, restore plans (not `owner_only`); mark one done | no | yes | yes | no |
| See and change `owner_only` plans; set the mark | no | no | yes | no |
| Switch the vehicle's reminders on or off, put a plan off, each for oneself | yes | yes | yes | no |
| Import fuel stops (0.9.0); undo one's own import | no | yes | yes | no |
| Undo somebody else's import into the vehicle | no | no | yes | no |
| Edit the vehicle, plates | no | no | yes | no |
| Share, change roles, remove members, transfer ownership, archive, reactivate, delete the vehicle | no | no | yes | no |
| Leave the vehicle | yes | yes | after transferring | no |
| Users, invitations to the instance, instance settings, audit log | no | no | no | yes |

- While a vehicle is archived the rows that change something are refused, with the few exceptions in section 4, "Archive".
- An instance admin sees how many vehicles a user has, never their contents.
- The list of stations (section 5) is made of the vehicle's stops and belongs to the vehicle: everyone with a role for it
  reads the same list, including what other members logged. It names no user.
- A user who owns vehicles cannot be deleted until the vehicles are transferred or deleted (`vehicles.owner_id` is
  `ON DELETE RESTRICT`; a deleted vehicle counts until it is purged).
- Deleting a vehicle (owner only) is soft: it disappears for every member at once, open invitations to it end, and
  the default vehicle of everyone who had it follows the rule in section 4.

### One place that decides

- Every `/api/v1` route is in one of three routers: `public` (a short, explicit list), `authenticated`, `admin`.
  A layer on the whole API rejects anything not in the public list without a valid principal.
- Handlers get access through extractor types, so the check is in the function signature:
  `CurrentUser`, `AdminUser`, and `VehicleAccess<Read>`, `VehicleAccess<Write>`, `VehicleAccess<Own>`; for what an archived vehicle allows, too,
  `VehicleAccess<LogStop>` and `VehicleAccess<OwnAlways>` (0.15.0).
- All vehicle data lives under `/api/v1/vehicles/{vehicle_id}/...`. `VehicleAccess` loads the role of the principal for
  that vehicle from the view `vehicle_access` (owner and members; deleted vehicles have no roles): no role gives **404**
  (the vehicle's existence is not revealed), a role that is too low gives 403. Writes that need the owner also filter on
  `owner_id`, so a transfer between the check and the write finds nothing.
- Audit entries about vehicles name the vehicle by ID and list changed field names only, never values: admins read the
  audit log and must not see vehicle contents.
- Database functions for vehicle data take a `VehicleAccess` value, not a bare vehicle ID, and that value can only be
  created by the extractor. Child rows are always fetched with `WHERE id = $1 AND vehicle_id = $2`. *Why: a handler that
  forgot the check does not compile, and an ID from another vehicle finds nothing.*
- Token scopes and `must_change_password` are checked in the same extractors.

### Invitations

- No email in the MVP: an invitation is a link with a random token (32 bytes, stored as hash, valid 7 days, single
  use, revocable). The inviter shares it themselves (share sheet, QR code).
- The token is in the URL fragment (`/invite#...`) and sent to the API in a request body. *Why: it never appears in
  proxy or server logs.*
- Vehicle invitation: created by the owner with a role (`member` or `read_only`). The page shows only the vehicle's
  name, the inviter's display name and the role. A logged-in user accepts with one tap; it never creates an account.
  The rules are in "Sharing a vehicle" below.
- Instance invitation: created by an admin, or by any user while `invite_new_users` is `everyone`; lets a new
  person create an account (password, or single sign-on when configured). Creating one needs the step-up; at
  most 20 open invitations per user (both kinds together); an optional note says who it is for. The link is shown
  once. Admins see and revoke all open instance invitations, other users their own. An invitation stops working when
  its creator is disabled or may no longer invite (`everyone` switched back to `admins` for a user who is no admin).
  Disabling a user and an admin's password or TOTP reset of a user (the account may be in the wrong hands) revoke all
  open invitations of that user for good, removing the admin role while `invite_new_users` is `admins` those to the
  instance (`revoked_at`; enabling the account or granting the role again does not bring them back); the audit entry
  counts them (`invitations_revoked`). Accepting locks, always in this order, the settings, the vehicle, the users involved (by ID)
  and the invitation, and checks all conditions after that, so a concurrent change waits or wins. *Why one order: two
  requests that lock the same rows the other way round would block each other.*
- New usernames (accepting an invitation, `OIDC_SIGNUP=open`) may not be one of a short list of reserved names
  (`admin`, `root`, `system`, `gefuel`, `support`, …; `422 reserved`; a suggestion from the provider gets a number
  instead). Display names, notes and the instance name refuse control characters and invisible format characters
  (Unicode category Cf: bidi overrides and isolates, zero-width characters, …); names from the provider have them
  removed.
- The page `/invite` reads the token from the fragment, takes it out of the address bar and the history at once
  (the browser's own `history.replaceState`: SvelteKit's function stores the page's first address in the entry's state)
  and keeps it in memory only; the page is served with `Referrer-Policy: no-referrer`.
  `POST /invitations/check` shows who invited; `POST /invitations/accept` creates the account with username,
  optional display name and password and signs it in (a session the browser had before ends);
  `POST /invitations/accept/oidc` starts a sign-up at the provider (`prompt=login`), and the callback checks the
  invitation and the username again, creates the account without a password and links the identity. The display
  name is the typed one; left empty, the provider's `name` claim (cleaned like any label, then checked with the same
  rules as a typed name; one that fails is ignored), else the username (the flow keeps the display name as
  typed, possibly none). While
  `password_login` is `break_glass`, only the provider way is offered (the password way answers
  `403 password_login_disabled`).
- The public invitation endpoints are rate limited like the login (10 per minute and network). A wrong, used,
  revoked, expired or malformed token gets one answer (`404 invitation_invalid`); refusals are audited at most
  once a minute per network. The token is never written to logs or the audit log.
- Setting `invite_new_users`: `admins` (default) or `everyone`. It decides who may create instance invitations (above)
  and nothing else; vehicles are shared with existing accounts only.
- There is no user search or list for non-admins, except for owners who share a vehicle while an admin allows
  `share_from_list` (below; off by default). *Why: no way to find out who has an account.*

### Sharing a vehicle

Two ways, each switched on or off for the whole instance by an admin (`instance_settings`; changed with
`PUT /admin/instance`, a change needs the step-up; signed-in users read them in `GET /me`):

| Setting | Default | On | Switched off |
|---|---|---|---|
| `share_from_list` | off | The owner picks a person from the accounts of the instance; they are a member at once and can leave at any time | `403 sharing_from_list_off`, which tells nothing about accounts |
| `share_by_link` | on | The owner makes a link that someone with an account accepts | `403 sharing_by_link_off` for new links; the open ones are revoked for good |

*Why the list is off by default: an instance does not show its accounts to its users before an admin wants that. Why two
switches: a private instance wants the short way, a public one must not list its users.* With both off nobody new gets
access; those who have it keep it.

**An account always comes first.** A link to a vehicle never creates one, whoever made it: a new person first accepts an
invitation to the instance, then gets the vehicle. *Why: who may get an account is one decision in one place.*

Routes below `/vehicles/{vehicle_id}`; for the owner only unless noted:

| Route | Does | Refusals of its own |
|---|---|---|
| `GET /member-candidates` (`search`) | Accounts that can be added: user ID and display name, at most 50 (`more` says there are others); the username only where two enabled accounts have the same display name | `403 sharing_from_list_off`; 60 per minute and user |
| `GET /members` | Everyone with access: who the vehicle is shared with (user ID, display name, role; never a username; the owner is not listed) | |
| `POST /members` (`user_id`, `role`) | Adds an account from the list; needs the step-up | `403 sharing_from_list_off`; `409 own_vehicle`, `already_member`; `422 user_id: unknown` (no such account or a disabled one, the same answer) |
| `PUT /members/{user_id}` (`role`) | Changes the role, from the member's next request on | 404 when the user is no member |
| `DELETE /members/{user_id}` | Ends the membership at once; the stops they logged stay | 404 when the user is no member |
| `POST /invitations` (`role`, optional `note`) | New link, shown once; needs the step-up | `403 sharing_by_link_off`, `409 too_many_open_invitations` |
| `GET /invitations`, `DELETE /invitations/{invitation_id}` | Open links of this vehicle; revoke one | 404 when it is not open or not of this vehicle |
| `POST /leave` | Everyone with access: ends one's own membership | `409 owner_cannot_leave` |
| `POST /transfer` (`user_id`) | Makes a member the owner; needs the step-up | `422 user_id: not_a_member`; `409 user_disabled` |

- The search looks for a part of the display name and ignores case and accents (`name_search_key` in the database).
  Members, the owner and disabled accounts are left out. Usernames are not searched.
- Vehicle links are visible to the vehicle's owner only: admins find them neither in `GET /invitations` nor can they
  revoke them one by one.
- **Accepting a link.** `POST /invitations/check` answers for both kinds (`kind`; for a vehicle `vehicle_name` and
  `role`). `POST /invitations/join` accepts a vehicle link with the signed-in account:

| Case | Answer | The link |
|---|---|---|
| no role yet | 200 with `vehicle_id` and `role` | used |
| the same user again (the answer got lost) and still with access | 200, the role as it is now | stays used |
| the owner | `409 own_vehicle` | stays open |
| a member, with the same role or another one | `409 already_member`; the role stays | stays open |
| an invitation to the instance | `409 instance_invitation` | stays open |
| wrong, used, expired, revoked; vehicle deleted or handed over; inviter disabled; links switched off | `404 invitation_invalid`, one answer for all | |

  The sign-up routes refuse a vehicle link like a wrong token (`404 invitation_invalid`).
- *Why a link never changes a role: the owner sees and changes roles in the member list; a forgotten link must not lift
  a read-only member, nor lower one.*
- **Void.** Deleting the vehicle, transferring it and switching links off revoke the open links for good, also when the
  vehicle comes back to the old owner or links are switched on again. Besides that, a link is open only while the
  vehicle is not deleted or archived, belongs to the one who made it, and links are on.
- **Transfer.** Only to a member whose account is enabled. The old owner stays as `member`; the new owner can change
  that. Default vehicles stay: both see the vehicle before and after, so the transfer puts back what the triggers of
  section 4 clear between its steps. *Why the step-up: only the new owner can give the vehicle back.*
- **At the same time.** Locks are taken in one order: settings, vehicle, users (by ID), invitations. Adding, inviting and
  accepting check the settings again under the lock, so nothing slips in after a way was switched off. Every change of
  members, owner or stops locks the vehicle's row, and the role is read by a statement of its own after that. *Why: a
  statement that waited for the lock still sees the memberships from before the wait, so a member removed or set to
  read-only meanwhile could still write.* A write that waited for such a change gets 404 or 403; a change that waited
  for a write comes after it.
- Audit: `vehicle_member_added`, `invitation_created`, `_revoked`, `_accepted` (`via`: `signed_in` for a vehicle),
  `vehicle_member_role_changed`, `vehicle_member_removed`, `vehicle_left`, `vehicle_transferred`; vehicle and user IDs
  and roles only.
- A disabled member keeps the membership (and has it again when enabled). A disabled owner's vehicles stay as they are
  for the members; nobody else can manage them until the account is enabled again.

### Tests that prove deny by default

- A test walks every route in the OpenAPI document: without a principal, every route outside the public list
  answers 401. A new route is covered automatically.
- For every vehicle route: a logged-in user without a role gets 404, and each role gets exactly what the table above
  says (generated from one matrix in the test code). The same walk with an archived vehicle: what changes something answers `409 vehicle_archived`,
  unless it is on a fixed list. The routes that write and name no vehicle in their path are a fixed list, too.
- Child IDs from another vehicle (stop of vehicle B under vehicle A's path) give 404.
- Admin routes give 403 to non-admins; admins get 404 on other people's vehicles.
- A session with `must_change_password` or `totp_pending` is refused everywhere else (`totp_pending` may still
  log out).
- The public list itself is compared against a fixed list in the test, so adding to it is a visible change.

## 8. Frontend

### Stack

| Purpose | Choice | Version | Why |
|---|---|---|---|
| Framework | SvelteKit with Svelte 5, `adapter-static`, single-page mode (`ssr = false`, fallback `index.html`) | 3.5, 5.63, 4.0.1 | Static files, no Node.js in production |
| Build | Vite | 8.4 | |
| Language | TypeScript, strict | 6.0 (7.x exists; wait until the Svelte tooling supports it) | |
| i18n | Paraglide JS | 3.5 | Typed message functions, unused texts drop out of the bundle |
| Map | `maplibre-gl` (BSD-3), `@protomaps/basemaps` (BSD-3, its design CC0) | 6.23.1, 5.7.2 | Section 10; used only in `src/lib/map/` |
| Offline store | `idb` | 8.0.4 | Thin, typed IndexedDB wrapper (ISC, no dependencies of its own) |
| Icons | Own inline SVG line icons (`src/lib/ui/icons.ts`, drawn by `Icon.svelte`) | - | About twenty icons: no dependency, no icon font, no CDN |
| QR code of a sharing link | `uqr` (MIT) | 0.1.3 | Encodes in the browser; small, no dependencies. Bundled, so it stands in `dependencies` like `idb`, which `./dev audit` checks |
| Tests | Vitest, Playwright, `axe-core`, `fake-indexeddb` | 5.1, 1.66.1, 4.14, 6.2.9 | |

- SvelteKit 3 specifics (found in step 5): there is no `svelte.config.js`; the adapter is passed to
  `sveltekit({ adapter })` in `vite.config.ts`. `$lib` is gone; `package.json` maps `#lib/*` to `src/lib/*`.
- Paraglide's language plugin is installed as a dev dependency and referenced by local path, so builds never fetch
  modules from a CDN. The generated `src/lib/paraglide/` is not committed.
| Lint | ESLint, Prettier, `svelte-check` | 10, 3.10, 4.8 | |
| API types | `openapi-typescript` (generated from `backend/openapi.json`) | 7.13 | One contract |

No UI framework and no CSS framework. *Why: an iOS-like look is a small set of own components; less to update.*

### Routes

`/` dashboard, `/add`, `/history`, `/history/[id]`, `/costs`, `/costs/plans`, `/costs/contracts`, `/costs/parts`, `/inbox`, `/more`, `/vehicles`, `/vehicles/new`, `/vehicles/[id]`,
`/prices`, `/stations`, `/settings`, `/settings/fields`, `/settings/export`, `/install`, `/about`, `/admin`, `/login`, `/password` (forced password change), `/setup`, `/invite`.

- `/costs` (0.10.0) is what `/stats` was up to 0.9.0; exactly `/stats` leads there for good. `/stats/<name>` is not used, so that full statistics
  can live there later. The year shown is in the address (`?year=2025`), without one the newest.
- `/history/[id]` is the page of a fuel stop and, with `cost-` before the ID, of a cost: one route, so on the desktop the sheet stays open from
  one kind to the other. `/add?kind=cost` opens the form for a cost.
- The one place that asks whether costs are offered (`costs_enabled`, `costs_hidden`) is `src/lib/costs/offered.ts`.
- **Plans (0.12.0)** (`src/lib/plans/`) open in one sheet in the root layout (`PlanSheet.svelte`, `page.state.plan`), over whatever page is shown; `openPlan` and `newPlan` are the only ways in.
  The plan, "remind me later" and the form are steps in the browser's history. A form with something typed that "Back" has closed is put back and asks.
  - `plans.svelte.ts` keeps the lists of the vehicles in memory, for the overview, "Costs", its pages and the form for a cost. Nothing of it is stored on the device.
  - The server says what is due and since when (`state`, `due_state`, `notice_state`); the browser makes words of it and works out the notice deadline only while it is typed.
  - *Done* sends the cost with the plan's version. "Without a cost" keeps its request until there is an answer, so a repeat is the same one. `plan_changed` and `nothing_due` load the plan
    again and save nothing. A new plan has the ID of the app; after a lost answer and an edit, `plan_exists` becomes an update.
  - The form for a cost opened from a plan (`adding.completing`) is on the plan's vehicle and has a draft per plan.
- **The inbox (0.12.0)** (`src/lib/inbox/`): the count is asked for at the start, when the app comes back to the foreground and after what changes plans. The last one is kept in
  `localStorage` with the account's ID, for a start without a connection, and goes at the sign-out. The entries are never stored. Seen entries are sent when the inbox is left or the app
  goes to the background, with `keepalive`. If that fails they are new again.
- **Push messages (0.13.0)** (`src/lib/push/`, `service-worker.ts`): the message has the declarative format (`web_push` 8030), which newer systems show by themselves; the service worker reads the same
  fields for the others. It always shows something, or the browser would end the subscription. A tap opens the inbox; an open app goes there itself, so that a form that is not saved asks first.
  `localStorage` keeps for whom and which device this browser is. At the start the app compares that with the server and the browser (`rules.ts`): it ends the subscription for another person or a device that was
  removed, and renews it after a new sign-in or address. It never asks for the permission by itself.
- **The time zone** (`src/lib/plans/zone.ts`) is sent quietly with `PATCH /me` once per start of the app when the account has none or another one. *Why no question: it follows the
  person's device, and with devices in two zones the one started last is right.* What the server refuses is tried again at the next start.
- The page of price links (`/prices`) is switched on or off for the instance by an admin (`instance_settings.fuel_price_links`,
  `PUT /admin/instance`, no step-up: it only hides links; signed-in users read it in `GET /me`, nothing public names it). The
  one place the app asks is `src/lib/prices/enabled.ts`; off, neither entry is shown and `/prices` leads back to "More".
- The page for finding stations (`/stations`, 0.11.0) is switched the same way (`instance_settings.station_finder`, off by default,
  `src/lib/finder/enabled.ts`). The switch hides the page and closes no endpoint: the dialog in the form asks the same ones.
- The root layout loads `/api/v1/me`, `/api/v1/instance` and (signed in) `/api/v1/vehicles`, and redirects to `/login`
  or `/setup`. This is convenience only; the server decides. Vehicles that could not be loaded are `null`, which the
  pages show as an error, never as "no vehicle".
- Phone: bottom tab bar (dashboard, history, add in the middle, costs, more) and a top bar with the vehicle
  switcher. From 1100 px the sidebar takes the place of both (see "Desktop layout").
- "More" leads to the vehicles, the settings, the administration (admins only), signing out, the appearance, the help and
  "About Gefuel", and the language.
- The navigation is shown on the tabs and the pages below them (`/vehicles`, `/vehicles/[id]`, `/prices`, `/stations`, `/settings`, `/install`, `/about`, `/admin`),
  on the form `/vehicles/new` only as the sidebar of the desktop, and not on the pages before the app starts (`/login`, `/setup`, `/password`,
  `/invite`). `src/lib/shell.ts` decides it in one place.
- "Back" goes up one level, never straight to the dashboard from a deeper view. A page opened from a tab goes back to
  that tab; opened directly (link, reload, return from the identity provider) it goes to its parent (`/vehicles`,
  `/prices`, `/stations`, `/settings`, `/install`, `/about` and `/admin` to `/more`, `/vehicles/[id]` and `/vehicles/new` to `/vehicles`).
  The page of a stop or cost, the page of a vehicle and the inbox go back to whatever page of the app they were opened from (the parts, the inbox, a push
  message over any page), and only opened directly to `/history`, `/vehicles` and `/`. On the desktop a stop or cost is a sheet beside the table: closing it shows the table.
  The app remembers in memory where each page was opened from (`src/lib/nav.ts`), so coming back to a page does not
  change where its "Back" leads. `/vehicles/new` returns to whatever page it was opened from. Saving a new stop always
  leads to the dashboard on the phone (on the desktop whoever saves stays). A view inside a page (an opened list item, such as a user in the
  administration, the form or the delete question on a vehicle's page, the form on a stop's page, the vehicle sheet, or
  the sheet with the vehicle types)
  is a history entry of its own, so the phone's back gesture and the button lead to the same place.
- **Sharing** (`src/lib/sharing/`) has no route of its own: it is a section of `/vehicles/[id]`, and each sheet (add a
  person, link, one member, leave) is a history entry (`page.state.sharing`). *Why: who has access belongs to the vehicle,
  and nothing links to it.*
  - A new link is in memory only while its sheet is open. Its QR code is made in the browser (`uqr`, MIT, no dependencies
    of its own) and drawn as one SVG path; no request carries the link.
  - The search asks the server 250 ms after the last key; an answer that a later search overtook is dropped.
  - A step-up with the password runs the refused request again. One at the provider loads the page again: what was chosen
    (IDs, search text and role, never a link) waits in `sessionStorage` for up to 10 minutes, bound to the account
    (`src/lib/sso/resume.ts`). The provider returns to `/settings`, one of the fixed pages a flow may return to, and the
    root layout goes on to the vehicle. The sheet is open again as it was; the user taps once more. *Why not by itself:
    nothing that gives someone access starts from a page load.*
- **A link to a vehicle** on `/invite`: like every invitation the token leaves the address at once and stays in memory.
  Only when the reader taps "Sign in" the tab keeps it in `sessionStorage` (`src/lib/invitations/pending.ts`; 30 minutes
  at most), because the provider's page replaces the app. After the sign-in (password, code, new password or provider all
  end on `/`) the root layout goes back to `/invite`, which takes the token out again. Signing out removes it.
- **Access that changes while the app is open**: the root layout compares the vehicles of two loads and names in a
  message what is gone or has another role, unless the user did it themselves (`src/lib/vehicles/access.ts`). Pages load the
  vehicles again when the server answers 403 or 404.
- A stop's address (`/history/[id]`) does not name its vehicle: the page asks for it on the active vehicle first, then
  on the others the user sees, so a link also works for a stop of another vehicle. "Not there" is said only when every
  vehicle answered so.
- The history (`src/lib/history/history.svelte.ts`) keeps the loaded rows in memory for one account and vehicle, so
  coming back from a stop finds the same rows and scroll position; they are loaded again in the background, also when
  the app comes to the foreground. Pages of 50 load shortly before the end scrolls into view, with a button as
  fallback. A page that could not be loaded is told there, at the end of the list; rows that could not be loaded again are told above it, and
  what is on the screen stays in its place. Counts and totals of the months always come from `GET .../fuel-stops/months`, never from the loaded rows.
- **Editing a stop** is a view inside its page with a history entry of its own and `StopForm`, on the phone without the
  navigation. With unsaved changes "Cancel" and the back gesture lead to the question whether to discard them. There is
  no draft for an edit.
  - What the form does not show is sent back as stored: a tag with a comma in it while the tags are untouched. The exchange rate is left out unless it or the currency changed, so the stop keeps its rate and source; an emptied typed rate and the button for another day's rate send `refresh_fx_rate`.
  - After a version conflict the same merge as in the vehicle's form (`src/lib/history/edit.ts`); price and its kind,
    odometer and "unknown", coupon, currency and rate, fuel and its name, and the coordinates count as one field each. A
    conflict with exactly what was typed is an earlier attempt whose answer was lost, and counts as saved.
  - The coordinates are part of the form's values (`station_lat`, `station_lon`, both or neither), whether they came
    from the stored stop, from a station picked in the list or from the device. Another name than the picked
    station's drops those of that station; coordinates that were the stop's own stay while the name is corrected.
  - The coordinates come from the browser's location (`geolocation=(self)` in the `Permissions-Policy`), asked for only
    on the tap, rounded to 6 decimals, sent to the own server only.
- **Deleting a stop** asks nothing: the history opens with a message that offers "Undo" for 10 seconds (restore). A
  refused restore names the neighbours. "Not there" after an attempt without an answer counts as deleted.
  - The app always sends `on_gap=ask`. Only the answer `consumption_gap` opens a sheet (`GapSheet.svelte`, a history entry of
    its own) with "delete and leave the stretch out" (`mark`), "just delete" (without `on_gap`) and "Cancel". Both
    choices close it and go on like every deletion, with the same message and the same "Undo".
  - The next stop changed meanwhile: the sheet opens again and says so.
  - Without a connection nothing is deleted, as before. A stop that is only on the device never gets here.
- **Vehicle types in the API**: the one field for clients is `vehicle_kind` (15 values, in answers and requests; left out
  at creation: `car`). `vehicle_type` stays for clients up to 0.2.0, which may still be cached on a phone after an update:
  answers carry it with one of the five values they know, and a request with only `vehicle_type` changes the kind only if
  it names another type than the stored one. Without either, an edit is refused (`vehicle_kind`: `required`). An app that
  meets a kind it does not know shows "Other" with the neutral icon. The audit log names the field `vehicle_kind`.
- After a version conflict the vehicle's form merges field by field (`src/lib/vehicles/form.ts`): typed values stay,
  untouched fields take the current value (a fuel and its typed name together), both are named, and the next save sends the current version.
- The active vehicle is the account's default vehicle (`default_vehicle_id`); choosing one in the vehicle sheet sets it
  with `PATCH /me`. With several vehicles and no default the app asks and never guesses. *Why: a stop must not end up on
  the wrong vehicle.* Without an active vehicle, or on a vehicle the user may only read, the add button is dimmed
  (`aria-disabled`).

### Source code

- `SOURCE_URL`: where the source of the running version is; default `https://github.com/madotha/gefuel`. Only `https://`, with a
  host, without user name or password; anything else stops the start with a message like every wrong setting. It is meant for
  whoever runs a modified version (AGPL, section 13).
- Signed in, the app reads it in `GET /me` (`source_url`, always set), next to `app_version`.
- `GET /instance`, which is public, carries `source_url` only when the setting is set, else `null`. The sign-in page and the
  invitation page then show the link. *Why also before the sign-in: section 13 speaks of "all users interacting with it
  remotely", without an exception for people who are not signed in, and on these two pages they do interact: they type a password or
  create an account. It binds modified versions only, so an unmodified one shows nothing there. This is a careful reading,
  not legal advice.* The address tells nothing about the version unless the person who sets it writes one into it.
- The addresses of the help, the release notes, the licence and the issues are fixed (`src/lib/about/links.ts`) and always those of
  Gefuel itself.

### Dashboard

- Plans that press (0.12.0) are loaded beside the summary, which waits for them up to 0.4 s the first time, so the tiles below do not move.
- `src/lib/dashboard/`: `Dashboard.svelte` loads the summary, `view.ts` turns it into texts. The only thing calculated
  in the browser is the number of days since the last stop.
- Loaded when the page opens, after every refresh of the app's data and when the app comes back to the foreground. A late
  answer to an older request is ignored; another vehicle starts from nothing, so numbers never stand under the wrong
  name.
- While loading, the same cards stand there without numbers, so nothing moves when they arrive. If a refresh fails, the
  numbers stay with a hint that they may be out of date; if the first load fails, those stored on the device ("Offline queue") are
  shown with the same hint, and without any only the error with "try again".

### Languages

- `messages/de.json` (base) and `messages/en.json`; no text in components.
- Language: the account's setting, else the browser's language, else German.
- Test: both files have the same keys, the same placeholders per key and no empty texts; `npm test` (part of
  `./dev check`) fails on a missing key.
- Numbers, money and dates are formatted with `Intl` using the browser's region. *Why: German in Switzerland and
  in Germany write numbers differently.*

### Design system

- Own components in `src/lib/ui/`, styled with CSS custom properties (colour, spacing, radius, type scale) and
  presentational only: texts, resolved addresses and callbacks come from the caller. Shell: tab bar, top bar, vehicle
  pill, vehicle sheet, sheet (stands on the on-screen keyboard), update notice. Vehicles: icon slot (the tinted square),
  plate badge. Content: avatar (initials), person name (with `@username`), hero card, stat tile, sparkline tile, list group
  with cells, month header, stop row, status pill (value, partial, pending, strong), empty state, info card, notice (error,
  warning, info).
  Forms: button, text field, text area, select field (native picker, for a fixed list), segmented control (two or three
  options in one line), picture choice (tiles with an icon, radio buttons with arrow keys), disclosure (optional fields), number row, switch row, form footer with the calculated value.
  Message (`Toast.svelte`, shown with `toast.show()` from `src/lib/toast.svelte.ts`; it survives a navigation).
- Icons get a thinner line the larger they are (24 grid): 2 up to 35 px, 1.8 from 36 px, 1.5 from 64 px.
- System font stack. *Why: looks native on each platform and loads no font.*
- **Tokens** live in `src/app.css` only, in groups: accent, neutrals, finish, fonts and type scale, spacing, shape,
  phone rules. Everything teal derives from `--accent` (`color-mix()`; the second gradient colour is the accent
  turned by 28 degrees in OKLCH), so a custom colour later sets one token. No component holds a teal of its own.
- **Finish** (glass, gradients, shadows, background wash; the look is described in [ux.md](ux.md)): one token block
  for light and one for dark. Another finish is another set of values there, not a change in components.
- **Glass rules**: blur only on the two bars, the sheet and the form footer (class `glass`), never on cards, which
  are slightly translucent without blur. While a sheet is open the bars below it are solid (one blurred layer at a
  time). `prefers-reduced-transparency: reduce` and browsers without `backdrop-filter` get solid surfaces,
  `prefers-reduced-motion: reduce` no transitions. The blur itself is written out in the `.glass` rule, not in a token,
  because older Safari versions ignore custom properties in `-webkit-backdrop-filter`.
- **Motion** (0.6.1; what moves and why: [ux.md](ux.md), "Motion"): `src/lib/motion` knows nothing of this app, so another SvelteKit app
  can take the folder over. Every duration, curve and strength is a custom property `--motion-...` in `app.css`, which the
  components' styles and the helpers read; another app sets its own values there (heavier: longer times; no overshoot: another
  `--motion-spring`, and `--motion-glide-over: 0`). It also needs the classes `give` and `marker` from `app.css`.
  - `move()`: one movement per element, a newer one takes over from where the old one is (`whereIs()`). Its end also comes from a clock,
    because Safari does not always resolve `animation.finished`.
  - `swipeable()`: a row follows the finger across and uncovers something; the browser scrolls (`touch-action: pan-y`), and only a clearly
    horizontal way takes the row. `OneOpen`: the next one closes the last. `--motion-swipe-...`
  - `leave()`: what closes is closed at once, and an inert copy of it slides out in the top layer. *Why a copy: a dialog kept
    open for its way out would hold the focus and the taps, and a page that is left would have to stay.* `takeOver()`: opened again meanwhile,
    it starts where the copy is. Passwords and chosen files are not in the copy, and pictures are painted, not loaded again.
  - `follow()`: the gliding marker; at rest the chosen element has its mark from the styles, so nothing is measured. `pullable()`:
    pulling down. With `scrolls` the handle is what scrolls: `touch-action` allows scrolling, and `touchmove` is prevented from the first bit of
    a way down on. *Why the first: Safari decides about scrolling there, and knows no `touch-action` for one direction.*
  - `Gaps`: a list of groups with entries (the history's months). `before()` right before the change measures where everything stands, `after()`
    lets what has another place come from the old one; `stepsOf()` decides that without a browser. Only entries in view are moved, a group
    moves as a whole, and what is on its way goes on from there. `--motion-gap-...`
  - `drawIn()` and `fadeIn()`: attachments for a chart; they run when the element is made, so not with new numbers. Drawing animates
    `stroke-dashoffset`, no transform. *Why: a line that is scaled or uncovered does not look drawn, and it is one small line.* `--motion-draw-...`
  - `turning()`: page changes (0.7.1). The root layout marks what changes with `data-page`: around all pages, and inside "More" on the desktop around
    the open section; the innermost part that stays is moved. `movePages()` (`src/lib/nav.ts`) calls it, `wayTo()` and `wayBy()` (`src/lib/shell.ts`) say which
    page is deeper. The new page is in place before it moves, so SvelteKit's scroll position and focus stay as they are. It moves only after a tap or a step in
    the history, not when the app leads on by itself, and not when the browser has shown the change (`hasUAVisualTransition`). `--motion-page-...`
    A `transform` takes along what is `position: fixed` inside: the top bar corrects its place by `--page-scrolled`, which `turning()` sets while the page moves;
    a sheet beside the page and the bar of a selection call `settlePages()`, which ends the movement. Fading uses no `transform`.
  - Sheets move with `transform` and `opacity` only, and are solid while they move (no moving blur).
  - The browser tests run with reduced motion, set in `tests/fixtures.ts`; only `tests/motion.spec.ts` has the movements.
- **Contrast**: WCAG AA everywhere, AAA for key numbers, against the worst case behind the glass (black in light mode,
  white in dark mode). axe checks the pages but cannot judge text over glass or gradients, so
  `src/lib/theme.test.ts` reads the tokens from `app.css` and computes every text and surface pair in both modes.
- The sheet is a native modal `<dialog>` (the page behind it is inert); it keeps the focus inside, closes with Escape,
  the scrim, the close button or the back gesture, and gives the focus back.
- **Theme** (M1 step 11c): light and dark by `prefers-color-scheme` or by the user's override. `<html data-theme="light|dark">`
  alone picks the values: the dark tokens stand once in `:root[data-theme='dark']` (no media query repeats them, no
  `light-dark()`, so no browser support is needed beyond custom properties) and `color-scheme` follows, so native
  pickers, date fields, scrollbars and form controls match. The attribute is never `system`: `src/lib/appearance`
  resolves it (`matchMedia`) and follows the system while "System" is chosen. *Why not `light-dark()`: shadows and
  gradients cannot take it, and the contrast test would read two values per token.*
  - **First paint**: one inline script in `app.html`, before `%sveltekit.head%` and the style sheet, reads the device's
    mode (`localStorage` key `gefuel-theme`), sets the attribute, `theme-color` and the `color-scheme` meta. The CSP
    allows it as it allows SvelteKit's own start script, by the hash of its bytes (computed from the built
    `index.html` at start, `security.rs`); the policy is not weakened. `src/lib/appearance/theme.test.ts` runs that
    script and `paint()` side by side, so they stay equal.
  - **Which value counts** is written in [ux.md](ux.md) ("Theme"): the account once loaded, except a choice not saved
    yet (`gefuel-theme-unsaved` holds the account id; the save is retried at the next load). Saves are queued, so quick
    taps arrive in order. `PATCH /me` takes `color_mode` (`system`, `light`, `dark`; `422 unknown` otherwise).
  - `theme-color` is one meta tag (no `media`), set by the script and by `paint()`.
- Phone rules built into the components: targets at least 44 x 44 px, inputs at 16 px, safe-area insets, `100dvh`,
  reduced motion respected. Text sizes are in `rem`; with very large text on a narrow phone the tab bar shows only its
  icons (the names stay for screen readers).
- Two fixed breakpoints: 700 px and 1100 px.

### What's new (0.6.0)

What people see: [ux.md](ux.md), "What's new after an update".

- `src/lib/news/news.ts`: one list per release with news (message keys, a mark for "admins only"), newest first, at most five lines. The
  texts are ordinary messages, so the test for equal keys in both languages covers them.
- **Which release a list belongs to is told by the server**: `news_releases` in `GET /me`, from `NEWS` in `version.rs`, in the same order;
  `scripts/repo-check.sh` compares the numbers of both. *Why: the app's files are public and must not name its version (section 7).* App and
  server can be of different releases for a while: the lists are put side by side from the oldest one, and what only one side has is left
  out.
- Column `users.news_seen` (text, nullable; expand only): the newest version whose list the person has closed. `GET /me` has it,
  `PATCH /me` sets it: a plain `X.Y.Z`, never newer than the running release (`422 out_of_range`), and an older one than the
  stored one changes nothing (a device that was not updated yet must not bring an old list back). Accounts made from now on
  start with the running version (without `-dev`). For existing accounts it is empty, so
  they see the list of the release that brings this. *Why in the account: on the device alone the sheet would come again on every
  phone and browser, and after clearing the browser's data.*
- Shown when the newest entry is newer than `news_seen`, but no entry newer than the running server. A version in preparation
  (`0.6.0-dev`) counts as the release it becomes. Versions are compared as numbers, never as text. When saving "seen" fails, the
  sheet stays closed until the app is opened again.

### Installing as an app (0.6.0)

What people see: [ux.md](ux.md), "Installing as an app".

- `beforeinstallprompt` is kept from the first moment (it comes once, early) and used on the button's tap; `appinstalled` and
  `display-mode: standalone` (iOS: `navigator.standalone`) say that it is installed. Route `/install`, inside the shell.
- Column `users.install_hint_closed_at` (timestamptz, nullable; expand only), in `GET /me`, set through `PATCH /me`. *Why in the
  account: "Not now" would otherwise come back on every device and after clearing the browser's data.*
- `PATCH /me` takes `install_hint_closed: true` and the server sets the time, the first one counts; `false` is refused (`422 invalid`).
  The installed app sends it at its first start.
- "Not on the first visit": the account is older than a day (`created_at` in `GET /me`) and the vehicle shown has a stop. *Why: no counter of visits is needed, and
  who has logged a stop knows what the app is for.*
- One place decides what the dashboard shows besides its content: a stop that needs attention, then "What's new", then this card;
  never two at once. A pure function with unit tests (`src/lib/dashboard/extra.ts`).

### Desktop layout (0.6.0)

What it looks like and why: [ux.md](ux.md), "Desktop".

- The line is 1100 px, read in one place (`src/lib/ui/desktop.svelte.ts`, `matchMedia`; CSS for everything that needs no other
  markup). Below 1280 px the sidebar is the rail. The addresses are the same on phone and desktop: `/history/{id}` is a page on the
  phone and the table with an open sheet on the desktop, so links, reload and "Back" work on both.
- **"More"** (`src/lib/more/MoreNav.svelte`): the root layout puts the list of the sections beside `/vehicles`, `/prices`,
  `/settings`, `/settings/fields`, `/settings/export`, `/install` and `/about`; the pages stay the same. `/more` itself shows the vehicles there, without
  a redirect, so "Back" and a narrower window find the phone's page under the same address. `/settings/export` is new, because the
  export is a section of its own; on the phone it stays part of the settings and nothing links to that address. The layout keeps
  the same elements on both sides of the line, so what is typed on a page survives a change of the window.
- **The sidebar's choice** changes the default vehicle like the vehicle sheet (`src/lib/vehicles/pick.svelte.ts`). A vehicle's page
  goes along to the chosen vehicle, a stop's page to the history: neither may show one vehicle while the sidebar marks another.
- **The history** is drawn by the layout of `/history` and `/history/{id}` (`History.svelte`), so the table stays while stops open
  and close. `/history/{id}` puts the same content into the page or into the sheet; `Movable.svelte` moves the elements when the
  window crosses the line. *Why move instead of drawing anew: what is typed, unfolded or on its way stays without every form
  having to hand its state up.*
- However many stops are shown one after the other in the sheet, they are one step in the browser's history (`src/lib/history/open.ts`).
- **The filter** (`year`, `q`) lives in `history.svelte.ts` and in the address of both pages. The first change is a step in the
  browser's history, the next ones replace it. The search asks 250 ms after the last key; an overtaken answer is dropped.
- **Leaving a form beside the page** (`src/lib/leave.ts`): open forms register, and links, rows and the vehicles ask them first. One
  `beforeNavigate` in the root layout covers all links.
- **The new stop** is `AddSheet.svelte` in the root layout, open while `page.state.addStop` is set; this state survives a reload. Every link
  to `/add` opens it over the current page, on the phone too (0.7.2). `/add` itself, opened by its address, goes to the dashboard and
  opens it there; without any vehicle only the dashboard, which says what to do. *Why the address does not say `/add` while the sheet is open:
  a reload would then lose the page behind it.*
  - Below 1100 px it is a modal sheet from the bottom, `tall` in `Sheet.svelte`: its height, the top that stays, a solid
    ground (no glass: numbers are typed over a whole page, and it scrolls), and pulling anywhere. With the keyboard open
    it stands on it, below the status bar.
  - The first field gets the focus from `showModal()` itself (`start`, `autofocus`), straight from the invisible field that holds the
    keyboard. *Why: with the title in between iOS may close the keyboard, and opens it again only for a tap.*
  - A link inside the form that leads back to it ("Adjust fields") does not close it first (`leadsBack` in `leave.ts`): the history entry keeps
    its state, and "Back" opens the form with its draft.
- **Editing a vehicle or a plate** takes the place of the page, in one column, as on the phone.
- **The administration** opens a user as a history entry of its own (`page.state.user`) on both layouts; walking from one to the
  next replaces it.
- Selection, filter and the open stop live above the two layouts, so a resize keeps them. Changing the vehicle or signing out
  clears the selection.
- The table is a real `<table>` with row headers and one tab stop: arrow keys move the focus (roving `tabindex`), the
  checkbox stays a real checkbox. The selection bar is a `toolbar`. Rows load 50 at a time as today; no virtual list. *Why: a few
  hundred rows are no problem for a browser, and find-in-page and screen readers keep working.*
- `Sheet.svelte` stays one component and gets the right edge as its place on the desktop, modal with the scrim as on the phone
  (questions, sharing) or, with `beside`, next to the page. A sheet next to the table is not
  modal (the table stays usable); a form with unsaved input asks before another stop is opened, as on the phone.
- The columns come from one list (`columns.ts`: key, title, width, order of leaving). A column leaves by the measured width of the table and
  the longest text of each column, so large numbers are never cut. *Why: the later choice of columns per user then changes
  data, not components.*
- No connection: the table shows what the device has, without selecting; the bar says why.

### Number inputs

- The number row (`NumberInput`): `<input type="text" inputmode="decimal">` (odometer: `inputmode="numeric"`), never
  `type="number"`. *Why: `type="number"` rejects the decimal comma in some browser and language combinations.*
- Accepts comma and point as decimal separator; grouping characters are removed; the value is a decimal string that
  goes into the BigInt fixed-point type. Too many decimals are refused while typing.
- The optional numbers of a vehicle use the plain text field with the same rules (`src/lib/number.ts`; with at most two
  decimals, a separator before exactly three digits groups thousands).
- Litres, prices, coupon and rate use `amountText` instead: a single comma or point is always the decimal separator,
  whatever follows. *Why: a price of 1.859 and 42.200 litres have three decimals.*
- `enterkeyhint` moves through the form (litres, price, odometer, save); the Enter key does nothing else, so it never saves
  a half-filled form. From 1100 px Enter saves from any field (`enter.ts`): there Tab leads through the form, and what is missing is
  said at its field. Date and time use the native picker (`datetime-local`), sent with the device's offset on that day.

### The fields each user chooses

Built in 0.7.0. Three places: in the form, below "More details", hidden.

- One list of fields, twice: `src/lib/stops/fields.ts` (with names and inputs) and `form_fields.rs` on the server (key, standard, may
  it be hidden). Litres, price, odometer and full tank always stand in the form. Date, currency with its rate and the two marks
  ("odometer unknown", "a stop before is missing") cannot be hidden. *Why: every stop needs a date, a refused rate needs its field,
  and the calculation needs the marks.*
- Per user, for all vehicles. *Why: per vehicle one member would decide for the others.* Stored on the user (`users.form_fields`) as
  only the differences from the standard, by form: `{"fuel_stop": {"trip_a": "form"}}`. *Why: who chose nothing follows a standard
  that changes later.*
- `GET /me` gives `form_fields`. `PATCH /me` changes only the fields it names (the row is locked meanwhile, so two devices lose
  nothing); `"fuel_stop": null` puts everything back. A key the server does not know is ignored, a place a field cannot have is
  `422 invalid`. The app ignores what it does not know, too. The choice is part of the account the app keeps on the device, so it
  counts without a connection; changing it needs one.
- **Nobody's value is out of sight**: a hidden field that has a value or an error stands below "More details", which is then open,
  and stays there while the form is open. The form starts from the complete stored stop and sends all its fields, whatever is shown.

### The tiles each user chooses

From 0.17.0. What each tile says: [statistics.md](statistics.md), "The tiles each user chooses".

- Stored on the user (`users.board`), the same way as the fields of the form, for all vehicles without a list of their own: `{}` is the standard, else `{"tiles": ["price", "consumption"]}`, every
  chosen tile in its order, at most 16, each once. An empty list is a choice, too. *Why the whole list and not the differences: an order has none.* The IDs are in `board.rs`.
- `GET /me` gives `board.tiles`, `null` for the standard. Which tiles that is the app knows, as for the form.
- `PATCH /me/board` with `{"tiles": [...]}` replaces the list, `{"tiles": null}` goes back to the standard; the answer is the account, as for `PATCH /me`. `422` on `tiles`:
  `too_many`, `unknown`, `duplicate`, and nothing is stored. Of two devices at once the later one counts, as a whole.
- 0.18.0 adds `distance`, `savings` and `stations`. Release 0.17.0 reads a board that has them as one without.
- **An unknown ID is refused on writing and dropped on reading.** *Why refused: a choice that is not kept must be told. Why dropped: a newer release may have stored it, and after
  the way back the rest of the choice still counts.* The stored list stays as it is until the person chooses anew. When no known tile is left, the standard counts.
- **For one vehicle** (0.18.0): `vehicle_boards` has a row for a person and a vehicle only where they chose for it, with the same content. The vehicle tells it as `board` (`null`: the
  choice for all counts), in the list and alone, and always that of the one who asks. *Why there and not in `/me`: it comes and goes with the access, as `reminders` does.*
  - `PATCH /vehicles/{vehicle_id}/board`, the same body, checks and refusals as above (`ChangeBoard`, `board.rs`); `{"tiles": null}` deletes the row. The answer is the vehicle; its `version`
    stays, because nobody edited it. Every role may, also for an archived vehicle, which can still be looked at. No role: `404`.
  - It goes when the access ends (left, taken away, vehicle deleted), in the same transaction as the choice of reminders (`access_ended`). A transfer keeps it for both.
  - A stored list of which this release knows no tile counts as none, so the choice for all counts.
  - Release 0.17.0 does not know the table: after a way back every vehicle shows the choice for all, and the lists of single vehicles are there again after the next update. That release does not
    delete a row when an access ends: nobody can read it then, but with a new access that person has the old list again.
- Not in the backup, like the other settings of an account; it goes with the account.

### Trip meters

Built in 0.7.0; `src/lib/stops/trips.ts`, only in the app, nothing stored.

- **Trip A** (reset at every stop) against the odometer: this reading minus the last known one, against trip A plus the trips of the
  stops between without a reading; one of those missing: no comparison. Up to 2 km apart it is a match. *Why 2: two readings in whole
  kilometres are up to about 1 km off.*

| What it looks like | Question |
|---|---|
| Trip A too small | Is a stop missing? With a button that sets the mark |
| Trip A = this distance and the trip A before | Was trip A not reset last time? |
| Trip B grew like trip A, only the odometer did not | Is the odometer right? |
| Trip A too large otherwise | Are both numbers right? |
| A stop in this stretch is marked as missing | None: a difference is expected |

- **Trip B** (a running distance): its increase since the last stop that has one. Smaller than before is a reset or the end of the
  meter: a new start, no question.
- Compared only with stops from the server and the own waiting ones, never with the copy on the device, where stops of other people
  may be missing: without a connection there is no comparison. Nothing is refused and saving does not ask because of it.

### Is a stop missing?

Built in 0.7.0; `src/lib/stops/gap.ts`, only in the app, nothing stored. One rule for the form and for the page of a stored stop. It
counts only when trip A says nothing (no comparison possible); a trip A that matches proves that nothing is missing.

| Sign | Limit | Why |
|---|---|---|
| Consumption far below the usual one | Below 65 % of the average, and lower than the vehicle was twice before; only for a full tank | A forgotten stop of the usual size leaves 50 %, a small one about 60 to 65 %; a long way on the motorway saves about 25 %. A plug-in hybrid has low stretches in its history. *Why twice: once may be a stop that was forgotten and never marked* |
| Further than one tank brings | More than 1.4 times what a full tank brings at the lowest consumption so far (but one); only if the size of the tank is known (what once went in at once counts if it is more) | A tank holds some litres more than its size, and a calm trip uses less than ever before |

- Average and lowest value come from the measured stretches among the loaded stops before this one (up to 50 stops), at least 5. *Why 5: with
  fewer one odd fill moves the average.*
- Not when the stop before is a partial fill or has no reading, when a refused stop on this device lies between, without an
  answer from the server, or when the stop is marked already.
- Not beyond 5000 km: there a wrong digit is more likely, and the form asks about the odometer instead. A stop marked as "a stop before is
  missing" explains up to 5000 km, too.
- The warnings "over 1500 km" and "below 2 L/100 km" stay for vehicles without enough history. Where the question stands, they are not
  shown, but saving still has to be confirmed because of them. The question alone does not hold up saving, like the one of trip A.
- On the page of a stop the button sends a normal edit with the stop's version (`markBody` in `edit.ts`).

### Form for a fuel stop

- `src/lib/stops/`: `form.ts` (typed values, check, preview with `src/lib/calc`, the body for the API, a stored stop as
  form values), `warnings.ts` (plausibility), `answers.ts` (server answers and the message after saving as texts),
  `draft.ts`, and the component `StopForm` (fields, footer, warnings to confirm, errors), shared by adding and editing.
  `AddStop` around it holds what only a new stop has: draft, ID, and the way through the outbox (below).
- **The time of a new stop or cost is now**, until the person changes it: it follows the clock when the app comes back to the foreground and at saving. A time that was
  changed or sent (also in a draft) is never touched. *Why: a form left open for an hour would otherwise save the old time without a word.*
- The preview is only a preview: after saving the app shows what the server answered.
- **Draft**: `localStorage`, one entry per user and vehicle, written at every change: the typed values, the stop's UUIDv7
  and, once sending was tried, the exact instant that was sent. *Why: the server recognises a repeat by the ID and the
  same content, so a retry, even after a reload, never creates a second stop.* Without a send attempt the time is only
  kept if it was changed, and the phone's location (from "Nearby", section 10) is left out. Removed on saving, discarding
  and signing out; another account signing in removes the drafts that are not its own.
- No answer: the stop waits in the outbox ("Offline queue" below). On a device without IndexedDB it stays in the form (network
  error, 20 s without an answer, 5xx, 429) with its ID, because it may have arrived. If it did arrive and the form was changed since, the server answers `stop_exists`; the app shows what is stored and asks which values count
  (keep, or an edit with the typed ones). After `stop_deleted` and `id_taken` it can be saved with a new ID.
- Changing the vehicle takes the typed values and the ID along, unless that vehicle has a draft of its own; then that one
  opens and the first one stays where it is.
- The consumption while typing (`consumption.ts`, 0.6.0) uses the same calculation as everywhere, with the vehicle's stops loaded when
  the form opens (when editing: those before the stop) and the ones that wait on this device. No value when a stop may be missing:
  no answer from the server, no full tank among the loaded stops, a refused stop on this device in between, or a time after the
  edited stop. `ON_THE_PHONE` there switches it off on the phone.
- The hints come from `GET /vehicles/{id}/summary`, without a connection from its cached copy; without them the form works, only the comparisons are missing. The
  consumption can be judged before saving only when the last stop was a full one with a reading.
- **Keyboard**: iOS and Android lay the keyboard over the page. The footer follows `visualViewport` and stands on it.
  iOS opens the keyboard only for a focus inside the tap itself, so the add button focuses an invisible field that hands
  over to the first field of the form (`src/lib/ui/keyboard.ts`).
- **Station** (11b): the field "Fuel station" stands in its own group below litres, price and odometer, outside the
  fold, so the stations used before are at hand without unfolding anything and the footer with the save button stays
  where it is. `StationField` is an editable combobox (`role=combobox`, `aria-expanded`, `aria-controls`,
  `aria-activedescendant`; the list is a `listbox` of `option`s of at least 44 px, no glass, a live region says how many
  there are): reaching the field loads the vehicle's most visited stations (`GET /vehicles/{id}/stations`, 5), typing
  narrows them down after 150 ms, arrow keys and Enter pick, Escape closes the list, a tap picks. Two stations with
  the same name differ in the date of their last visit, which every row shows. Picking takes over the name and the
  place (`station_lat`, `station_lon` in the form's values). Another name afterwards, or an empty field, drops the
  place; the same name with other case or spaces keeps it. Without an answer the field is a plain text field.
  - The values go into the draft with the rest, so a reload and the retry after a lost answer send the same body (the
    server compares a hash that includes the coordinates). A draft of an older version has no coordinates and restores
    as a name only.
  - "Nearby" (15b, section 10) is a `button` before the `listbox` in the same panel, not an `option`: it does something
    else than choosing a value, and only options may stand in a listbox. Tab reaches it from the field, arrow keys and
    Escape on it go back into the field; using it moves the focus into the field, where the keys for the list are.
    `aria-expanded` speaks of the listbox only. The live region says that the phone looks, and what was found.
  - Taps at the pump: the quick path (add, "next", "next", save) is unchanged; a frequent station takes two more: the
    field and the suggestion.
- The update notice waits while the form is open.

### PWA and service worker

- Web manifest (`static/manifest.webmanifest`) with own icons, `display: standalone`; one `theme-color` meta tag in
  `app.html`, set to the chosen theme at the start (see the theme in section 8). Icons: SVG favicon (a second file for dark mode, linked with a `media` query, because
  an inline `<style>` in an SVG would be blocked by the CSP), PNG 192 and 512 for `any` and `maskable` (white pump and
  coral heart on teal, inside the 40 % safe zone), apple-touch-icon 180. The PNGs are made from `docs/*.svg` by
  `frontend/scripts/make-icons.mjs` (`./dev npm run icons`, pinned resvg) and committed.
- SvelteKit's own service worker (`src/service-worker.ts`), written by hand, no Workbox. *Why: small and readable.*
  SvelteKit 3 modules: `$app/manifest` (`immutable`, `assets`), `$app/env` (`version`), `$app/service-worker`
  (`self`); the file has its own `tsconfig.service-worker.json`, checked by `npm run check`.
- It pre-caches the shell (`/index.html`), the build's hashed files and the static files in one cache named by the
  build version, answers navigations (any app route, not file paths) from the cached shell and files cache-first.
  Nothing is cached at run time. The files of the map (`static/map/`, MapLibre) are left out: the browser loads them when a map is opened.
  With every start the shell is fetched again in the background and replaces its copy when it is the same page, because the copy carries the
  headers of its time (section 10, `osm`); the page can also ask for that (`RENEW_SHELL`). **It never caches or answers `/api` requests**, and refuses to cache `no-store`
  responses. *Why: no personal data in a cache nobody clears.* What the app keeps for offline use is in IndexedDB (below). Old caches (prefix `gefuel-shell-`) are deleted on
  activation; the worker claims open pages.
- Registration is SvelteKit's own (no inline script, so the CSP needs no new hash). `/service-worker.js` is sent with
  `Cache-Control: no-cache` and `Service-Worker-Allowed: /`.
- Updates: a new version waits (no `skipWaiting` on its own); the app shows the notice "New version available -
  Reload" and, on tap, sends `SKIP_WAITING`, then reloads when the new worker has taken over: never in the middle of a
  form. It looks for a new version when the app comes back to the foreground.

### Downloads (export)

- The file is fetched with `fetch` (same origin, session cookie, `connect-src 'self'` is enough), collected in memory
  (a few megabytes at most) with the bytes received shown as progress, and then handed over; the app never navigates to the
  file. *Why: in the app installed on the iPhone's home screen a page opened for a file has no way back.*
- Installed app (`display-mode: standalone` or `navigator.standalone`) on a device that can share files
  (`navigator.canShare({ files })`): a second button "Save or share" opens the share sheet ("Save to Files"); it needs its
  own tap, because the one that started the download is used up when the file has arrived. A browser saves the file at
  once with an anchor click on a `blob:` address and keeps a "Save again" button. Closing the share sheet is no error.
- A failed or cut-off download says "The export did not work" with the usual reason and leaves the page usable. The
  service worker never touches `/api` (section 8, PWA), so an export is never cached.

### Pulling down to refresh

- `src/lib/motion/refresh.ts` is the gesture, without parts of this app: `pullToRefresh()` with passive touch events. *Why not `pullable()`: it holds the browser back, and here the
  page may give as an iPhone's always does. Why touch events: pointer events end as soon as the browser moves the page.* `src/lib/ui/PullRefresh.svelte` is the mark; it gets a check whether pulling is allowed and a function whose promise ends it.
- The root layout loads the app's own data again (`refreshAll()`), which most pages follow, asks for a new version and sends waiting stops. A part with data of its own names it with
  `onPullRefresh()` (`src/lib/pwa/refresh.ts`): a new page with its own loading has to do that, too.
- Android has the gesture in installed apps as well and would start the app anew: `overscroll-behavior-y: contain` there, but not on iOS.
- The tests make the touch events themselves; how it feels is checked by hand on a phone.

### Offline queue for fuel stops

Built in step 14 (`src/lib/offline/`). First rule: a stop someone saved is never lost and never stored twice.

- Offline scope in M1: **creating** fuel stops. Editing and deleting need a connection. *Why: creates cannot
  conflict with each other; this keeps the rules small.*
- One IndexedDB database, `gefuel`, with the stores `outbox` (stops waiting to be sent), `cache` (copies of the server's
  answers) and `lease` (below). `store.ts` is the only code that touches it.
- **Saving** a new stop puts it into the outbox first (its UUIDv7 and the complete request, written to the disk:
  `durability: strict`), then drops the draft, then sends from the outbox, online too. *Why: from the tap on, one durable
  copy exists, whatever happens to the network, the page or the phone.* The form waits up to 10 seconds for the answer:
  - confirmed: as before, with the server's numbers;
  - no answer yet: "Saved on this device ...", and the app goes on sending;
  - refused at once: the stop goes back into the form as its draft and only then out of the outbox. *Why: the user is
    still there and corrects it on the spot.*
- **Every attempt sends the same stored request** with the same ID. The server recognises the repeat (section 4), so a
  retry after a lost answer is safe. That, and not a lock, is what prevents a double.
- `sync.ts` sends one stop at a time, the oldest first. A run starts when the app starts, comes to the foreground or goes
  online, after growing pauses while it is open (5 s to 5 min; `Retry-After` counts), and by "Sync now", which waits for
  no pause. `navigator.onLine` is never asked: the answer of a request decides. (Background Sync is not available on iOS,
  so the app does it itself.)

| Server answer | What the client does |
|---|---|
| 201, or 200 for a repeat | Only if the answer is this very stop: remove from the outbox and put the server's stop into the cache, in one transaction |
| Network error, 429, 503, and every error without Gefuel's `code` (a proxy's page) | Keep, end the run, try again later with growing pauses |
| Other 5xx with a `code` | Keep, try again later. The later stops of the same vehicle wait; other vehicles go on |
| 401, or a password that must be changed | Stop syncing, ask to log in; the outbox stays and is sent only for the same user |
| 422, 403, 404, 409 (and any other 4xx with a `code`, also `vehicle_archived` for a stop from after that day) | Keep, mark "needs attention" with the reason; the next stops go on. The user corrects and retries, or discards. Nothing is dropped silently |

- **Two tabs**, or the installed app and a tab: one sends at a time (Web Locks, taken away after 40 s from a tab the phone has frozen; where they are missing a
  lease of 45 s in the database), for one stop each, and reads the stop again once it has the turn.
  An entry counts its contents (`rev`): an answer to older contents changes nothing. The tabs tell each other about changes
  (`BroadcastChannel`).
- **Accounts**: every entry names its account; no other account sees, sends or deletes it. The browser sends whatever
  session it has, so before every stop `GET /me` is asked who is signed in; another account ends the run. *Left over: someone
  signing in in another tab between these two requests, a few milliseconds; the stop would be stored once, under their
  name, and only if they may write to that vehicle.*
- **Signing out** clears the cache and the drafts. If stops wait, the app warns first; they stay on the device and are
  sent when the same person signs in there again. *Why not delete them: they may be the only copy.*
- **Signing out without a connection** (`owed.ts`): the session cookie is `HttpOnly`, so only the server can end the session. What is on the device goes at once, and
  `localStorage` keeps that a sign-out is owed (the account's ID, no secret). Until the server has answered `POST /auth/logout` (or `401`: there is no session any more) every start of
  the app, in any tab, sends it first and lets nobody in, also without a connection. It is tried again with every start and when the browser is online.
  - A sign-in in between pays the debt: the server ends the browser's old session with it. A sign-in at the provider starts only once nothing is owed, because its return cannot be
    told from the old session. Sending and signing in never overlap (a Web Lock over all tabs). If the session is somebody else's by then, it stays.
  - *Left over: a browser that throws its storage away (Safari does after a week without a visit, unless the app is on the home screen) forgets the debt; the session then ends by itself
    after 30 days without use.*
- **A stop that needs attention** has its reason as codes, not as text (the language may change). The user can correct it (the
  form of a new stop, with the errors at their fields; another vehicle can be chosen; the ID stays, so an earlier attempt
  that did arrive is found: `stop_exists` asks which values count, as in the form), or discard it, which asks first and says so if
  the stop may have arrived all the same (`unanswered`). A stop that waits cannot be changed or discarded before it is
  synced. *Why: it may be on its way.*
- **Another currency** without a typed rate: sent without one, the server finds the rate of the stop's date. If there is none
  (`fx_rate_required`) the stop needs attention, and its form asks for the rate. Without a connection the form shows a
  rough amount from the last rate this device has seen ("about").
- **The cache** belongs to the account that used the app last, whose name stands in its `account` record; without that
  record nothing is written, so a late answer cannot store anything after signing out. It holds the account, its vehicles, the
  instance's facts, and per vehicle the dashboard's numbers, the newest 50 stops with the months' totals, and up to 100 stations; also the last
  exchange rate per pair of currencies. The dashboard, the history and the forms fill it as they load; for every vehicle the user may
  log stops for it is renewed at the start of the app when older than 15 minutes. It is cleared when the user signs out,
  when the server says `401`, and when another account signs in.
- **Starting without a connection**: when `/me` gives no usable answer (network error, 10 s, 5xx), the root layout goes on with the
  cached account (`data.offline`) and asks again when the browser is online or the app comes back to the foreground. A `401`
  is an answer: then the login page is shown. A vehicle chosen without a connection counts on this device and is sent to the
  server with the next contact. *Why: else an open form would change its vehicle when the connection is back.*
- **A page never waits for the account** (0.15.2, `src/lib/session/asking.ts`): the root layout's load runs at the start and when something asks for it (`refreshAll`, `invalidateAll`), not with
  every change of the address. Another page opens with what the app has, and behind it the server is asked for account, instance and vehicles, one question at a time. Only if the answer
  differs is the page drawn anew, from that answer. An answer from before a change of the app's own is thrown away. It is then asked for again, as after a refresh that another page overtook, at most three times in a row. Pages that are not for everybody (login, password, setup, administration)
  check that themselves (`src/lib/session/entry.ts`). *Why: with weak reception every tap waited up to 10 s for each of two steps, and choosing a year or typing a search asked for everything again.*
- **What the screens read** (summary, history, months, stations, years of costs) ends after 10 s without an answer, too (a page of 200 entries after 20 s). *Why: a
  network that hangs must not hide the numbers that are on the device.* An import has 2 minutes, exports and the map's files have no limit.
- A waiting stop shows a "not synced yet" icon in the history and the detail view, and a count on the dashboard, where
  every stop that needs attention stands with its reason, also one of a vehicle that is gone. Its consumption is calculated
  locally (`provisional.ts`, from the cached and the other waiting stops) and marked as provisional; if the last full tank is not
  among them, none is claimed. The month's count and total stay those of the server. The form's hints count waiting stops too.
- **When the device does not store** (no IndexedDB, private window, disk full even after emptying the cache, or a newer version of
  the app has already changed the database): the form sends directly, as before step 14. Without an answer the draft in
  `localStorage` holds the stop, and if that fails too, the form says that nothing is stored and that the page must stay
  open. Nothing is ever called saved that is not.
- The app asks for persistent storage (`navigator.storage.persist()`) with the first stop that goes into the outbox. *Why
  not at the start: some browsers ask the user, who then knows what for.*
- **Versions of the database**: one upgrade step per version (`UPGRADES`), never changed once released. A step may empty the cache;
  the outbox it only converts. An entry gets only new optional fields. A test reads the outbox exactly as 0.4.0 wrote it.

### Charts (M3, candidates)

| Library | For | Against |
|---|---|---|
| LayerChart 2.17 (MIT) | Svelte components, SVG, styled by our tokens, dark mode for free | Brings several d3 modules |
| uPlot 1.6 (MIT) | Very small and fast | Canvas: own work for theme and accessibility |
| Chart.js 4.6 (MIT) | Well known | Larger, canvas |

Decided in M3 by bundle size and how it looks on a phone. All are bundled from npm; nothing is loaded from a CDN.

## 9. Testing and CI

### Tests

| Kind | Where | What |
|---|---|---|
| Unit | `gefuel-calc`, `frontend/src/lib/calc` | The tables of section 5 from `testdata/calc/`; a property test that insertion order never changes consumption results |
| Unit | Backend modules | Parsing and limits of every input type, CSRF check, proxy header handling, lockout timing, CSP string |
| API | `backend/crates/gefuel/tests`, against a real PostgreSQL (one fresh database per test) | Every endpoint, the access matrix of section 7, idempotent create, version conflicts, first-run setup, OIDC against a small test provider |
| Migration | CI (`./dev upgrade-check`) | Fresh database migrates; an instance of the previous release updates without losing data; the previous release starts on the new schema |
| Frontend unit | Vitest | Number parsing, i18n key parity, outbox state machine (with `fake-indexeddb`) |
| Browser | Playwright (`frontend/tests`) in the official Playwright container (pinned by digest), against the production image | Projects: `phone-small` (iPhone SE, WebKit), `phone-large` (iPhone 15 Pro Max, WebKit), `desktop` (Chromium), and `phone-landscape` (iPhone SE turned sideways, the main flow only) |

Browser tests cover: login, wizard, the fuel-stop flow with a tap count, offline create and later sync, both
languages, light and dark. Every page is checked with axe; a helper asserts every interactive element is at least
44 x 44 px; a test fails on any CSP violation and on any request to another origin.

`./dev e2e` keeps one Playwright container on the install's `web` network (browsers come with the image;
`@playwright/test` is installed from the lock file). A small forwarder inside it makes the app reachable as
`http://localhost:8080`, the `PUBLIC_URL` of the install, so the browser sees a secure context (service worker, step 17)
and the CSRF origin check passes. Every test file runs once per project that has tests in it, each time on a database
created just before (volume removed, app restarted), because the first-run flow works only once; the test overlay probes
the starting containers every second, so this stays quick. There are no test-only endpoints in the image. The generated
admin password is read from the app's log (`GEFUEL FIRST RUN`), as an
installer would. Helpers in `tests/fixtures.ts`: a guard that fails a test on any request to another origin, any CSP
violation, any console error or uncaught exception; axe on every visited page (serious and critical fail); the 44 x 44 px
check for all visible interactive elements. Known exception: SvelteKit's `#svelte-announcer` sets an inline style
attribute that the CSP blocks (app.css repeats its rules); the guard tolerates exactly that violation until the CSP allows
the style by hash. Traces and screenshots of failures go to `frontend/test-results/` (git-ignored). The wizard and login
tests run in German and, once, in English. axe runs inside the page under test, loaded once per document (the ready-made
builder opens a second page for every scan, which took longer than the scan). Tests that are not about the first run or the
sign-in page get there through the API (`freshInstance`, `signedIn` in `tests/totp-flow.ts`). Time that a message or a
timer needs is wound forward with Playwright's clock, not waited for. A message lies over the buttons at the bottom of a phone:
a test that goes on there closes it first, or the tap waits until the message is gone. Tests that only read the English texts carry the tag `@one-size` and run on
`phone-small` only.

The glass blur (`backdrop-filter`) is switched off in the browser tests by a style sheet that a script makes, which the
CSP allows; the app does not change. *Why: drawing it without a graphics chip is slow, and hardly any test looks at it.* For
the same reason the phone sizes are drawn with one pixel per point instead of two or three; the layout is the same. The
files `shell` (checks the glass) and `stations` keep the blur; the weekly run draws everything as a real phone does (`E2E_REAL_LOOK=on`). A second device in
a test is made with `newDevice()`, so the same holds for it.

A test that fails only sometimes is a bug: no automatic retries in CI. To find such tests before they fail by chance there is a slow
mode (`E2E_SLOW=<number>`): every request of the app and every answer waits up to 0.4 s, each another time, and Chromium has a quarter
of the processor. Up to two changed or new test files run that way in the short check (with more it takes too long: run them with `E2E_SLOW` while working), all of them weekly. A file that has passed that way is not slowed
down again until it changes (`gefuel-slow-ok` beside the record of the short check). *Why: the short check is run several times before a release, and two long files took five minutes more each time.* What it found so far:

- Something is read once before the page is there: wait for it (`expect(locator)`, `expect.poll`), and for something only the new page has. The same
  words may stand on both.
- The page loads in the background, e.g. what it keeps for offline use. Leave it before the session or its vehicles are taken away (`useSession`,
  `dropSession`; delete through `ask` without a page).
- The app itself lost quick taps: what a tap means is decided by where the app is going (`navigating`), not by the page it is still showing.

### Which run does what

| Run | Contents |
|---|---|
| While working | `./dev check`, the tests of the touched part, its browser file on one size (`E2E_ONLY='^history:phone-small$' ./dev e2e`) |
| `./dev ci`, before every push | All linters, **all** backend and unit tests, audit, image, smoke and hardening checks, the update from the last release and back; the browser core (`flow`, `login`, `totp`, `oidc`, `invitations`, `sharing`, `add-stop`, `pwa`) and the files of changed areas on `phone-small`; on `desktop` only what a change selects (first run and PWA there run on GitHub since 0.15.2) |
| GitHub, every push | The full check: every browser test on every size (amd64); on arm64 the image, smoke and hardening checks and `phone-small` |
| Release | Nothing new: it needs the green full check of exactly the tagged commit |
| GitHub, weekly | The full check twice: drawn as on a real phone (glass blur, all pixels), and in slow mode with other pauses each time |

- `frontend/tests/areas.txt` holds the core, the map from folders to test files, and the GitHub job of each file.
  Changes are compared with `origin/main`, uncommitted ones included. Changed texts count as changes of the files that
  use them. A path the map does not know (API client, migrations, `deploy/`, `dev`, dependencies) selects a fixed set:
  with the core it covers every sign-in, access rights, data loss and updates (`history` and `vehicles` left this set on
  2026-12-26: the short check took 28 minutes; they run when their folders or they themselves change). A change that selects more than a
  dozen files runs this set and the changed test files instead. The others run on GitHub, before any release.
- Sign-in, sharing and invitation code also selects `oidc-invite`, `oidc-sharing`, `totp-recovery` and `totp-settings`.
  A wide change runs them only when it touches such code (the line `sign-in` in `areas.txt`, since 0.19.0). *Why: with every release of new pages they
  took minutes for code nobody had changed; GitHub runs them on every push, and no release goes out without them.*
  `scripts/browser-tests.sh check` fails when something selects one of the four and the line does not cover it. Migrations, the list of the routes and
  changed texts count by their content, and in doubt they count.
- Each run prints its times and the five slowest tests, and the short one what it left out and where that runs. It
  warns above 15 minutes of test time and loudly above 20 (`DEV_CI_WARN_MIN`, `DEV_CI_MOST_MIN`), together with the machine's load; builds
  and the wait for the build lock do not count. The time alone never fails it (changed 2026-12-23). *Why: a run that passed proves
  what it should, however busy the machine was; running it again proves nothing more. A warning that comes back is a reason
  to move tests.*
- The short check runs the browser tests in two installs side by side (0.24.1; `DEV_CI_LANES`, 1 switches it off). Each has its own project,
  networks with fixed ranges, database and browser; each takes the next file nobody has taken, and with the first failure both stop.
  GitHub's jobs keep one install each. *Why: most of a file's time is waiting, not computing: 15 files took 7:34 instead of 10:16 minutes.*
- A file marked `full` in the table runs only in the full check, and when the file itself changed: `small-windows`, the
  layout of the forms, lists and sheets in small windows and with very large text. Only for layout, never for sign-in,
  access rights, data loss or updates.
- A file marked with a star in the table runs on that size when it is selected, e.g. the table's tests on `desktop`.

### Server tests: one program, cheap passwords (0.13.2)

- All tests of the API are one program (`tests/server/main.rs`, one line per file); a part runs with `./dev cargo test -p gefuel --test server push::`. *Why: 33 programs ran one after another, each
  compiled, linked and waiting for its last test. Together with the next point 6.5 minutes became 2.5.* Only what changes the whole process stays alone (`invitation_logs`).
- Tests hash passwords with next to no work (`Hasher::cheap()`), because nearly every one signs somebody in. It exists only with `debug_assertions`, so no release build has it. The tests of the strength,
  of the renewal of old hashes and of the time a sign-in takes use the real one (`with_real_passwords`).
- Tried and left out: a database that does not wait for the disk (a few percent), more tests at once than processors (nothing), optimised dependencies (41 s less per run, over 3 minutes more per fresh build).

### Rules for new tests

1. Test a rule on the cheapest level that can catch the fault: unit, then API, then browser. In the browser: main flows,
   layout, and what only a browser can show.
2. A new feature adds at most one flow to the core, at most 20 s on `phone-small`. Its other browser tests are selected
   by its folders. Every new test file gets its lines in `areas.txt` (`./dev check` insists).
3. One test, one flow, at most 30 s. All sizes only where the layout can differ; texts in a second language on one size.
   One sign-in has 300 requests and five more a second for the whole file, and GitHub runs twice as fast as a small machine: a file whose tests share
   a session is split before that is used up (`vehicles` on 2026-12-27: 387 requests, a failure that came only there).
4. Tests for security, data loss and updates are never dropped to save time; they may move to another run that a release
   needs.
5. A fault that only GitHub found gets a test in the short gate, if it can be caught there cheaply.
6. When the short gate warns, make tests cheaper or move them; do not raise the limit without a decision.

### Workflows (GitHub-hosted runners only)

| Workflow | Trigger | Jobs |
|---|---|---|
| `checks.yml` | Push to `main`, weekly, manual | The full check in parallel: `checks` (everything but the browser tests, amd64), `browser` (three jobs, every size, amd64), `arm64` (native image build, smoke and hardening checks, `phone-small`) and `full check`, which is green only if all the others are. Each browser job builds the image itself: a few minutes of a free runner instead of waiting for another job |
| `release.yml` | Tag `vX.Y.Z`; manual (dry run: build and test only) | Check that the tag is on `main` and matches `Cargo.toml`, the changelog section `## [X.Y.Z] - date` and the major tag `compose.yaml` follows; repo checks; wait for the green full check of this commit (below); then `image.yml`; then the GitHub release with the changelog section and the assets `compose.yaml` and `env.example` (the quick start downloads them from `releases/latest`, so releases are never marked as pre-releases). `X` and `latest` move only for the newest release of their line |
| `image.yml` | Called by the two above | Build natively on `ubuntu-26.04` (amd64) and `ubuntu-26.04-arm` (arm64); `./dev quickstart` on each (compose.yaml alone, no settings: smoke checks, generated secrets, restart, backup); push by digest to GHCR with provenance and SBOM attestations; join into one manifest with the given tags |
| `wiki.yml` | Called by `release.yml` after the GitHub release, only for the newest release; manual | Copies `docs/wiki/` to the wiki repository (`<repo>.wiki.git`) with the built-in token |
| `stations.yml` | Monthly, manual | Makes the file with Europe's fuel stations and place names (section 10) and puts it on the pre-release `stations` as `stations-2.tsv.gz` (with the motorways) and `stations.tsv.gz` (without, for releases before 0.19.0), from where `image.yml` takes the newest one its release can read; without it the image is built all the same |
| `rebuild.yml` | Weekly, manual | Rebuild the newest release on the newest digest of its distroless base (`ARG RUNTIME_BASE` in the Dockerfile; the label `org.opencontainers.image.base.name` records it; a scheduled run skips when it did not change); move `X.Y`, `X`, `latest` and add `X.Y.Z-<date>`; `X.Y.Z` itself never changes |

- Every action is pinned by commit SHA with the version as a comment; workflows start with `permissions: {}` and
  each job gets only what it needs (`packages: write` only in the publishing jobs). `actionlint` (official image, pinned by digest) runs in `./dev check`;
  `.github/actionlint.yaml` declares the 26.04 labels until actionlint knows them.
- **No release without a green full check of exactly the tagged commit** (`scripts/release-gate.sh`, before anything is
  built). It takes the newest run of `checks.yml` for the commit that a push or a person started, and needs the run and
  its job `full check` to be green. A tag pushed together with `main` comes before the checks are done, so it waits, at
  most 90 minutes; *why: refusing would mean starting every release by hand a second time.* A red, cancelled or missing
  run is refused at once and says what to do. After a re-run of the failed checks, "Re-run failed jobs" of the release
  asks again. If the code was at fault, delete the tag (nothing was published), fix, and tag the new commit. Only the
  last commit of a push is checked; for another one start `checks` by hand on the tag. The job may read the code and
  the workflow runs, nothing else.
- **The wiki** (`docs/wiki/`, `scripts/wiki.sh`): the pages live in the repo, so a change comes with the code it describes and is
  checked like it. GitHub's wiki is a copy, replaced as a whole; an edit made there is lost with the next copy, and the footer says
  where to edit.
  - Copied **with a release, not with every push to `main`**. *Why: people run the last release; pages from `main` would
    describe settings they do not have yet.* A correction that cannot wait is copied by hand (`workflow_dispatch`), with the
    branch or tag chosen there: `main`, or the tag of the last release when `main` already describes something new.
  - Called from `release.yml` and not started by the event "release published". *Why: what a workflow does with the built-in token
    starts no other workflow, and the release is made with that token.* It runs after the release, so a problem with the wiki
    never stops one.
  - The one job has `contents: write`, which a wiki needs; there is no other token. No pull request starts it. In a fork it would write
    only to the fork's own wiki.
  - The wiki's repository exists only after its first page was saved in the browser. Until then the job fails and says so.
  - Links between pages are written `Page.md#heading`, so they work in the repo, in a clone and on GitHub; the copy drops `.md`, as
    the wiki wants. Links to files of the repo are full addresses.
  - `scripts/wiki.sh check` (part of the repo checks, no network): every relative link, anchor and page name in `README.md` and
    `docs/wiki/`, full addresses that point into this repo or its wiki, and the help address in the app; every page is in the
    sidebar. Addresses of others are not checked.
- `checks.yml` has no concurrency group. *Why: a newer push would cancel the run of the commit a release needs, and
  nobody knows yet at the push which commit gets the tag.*
- No emulation: each architecture builds on its own runner. *Why: Rust under QEMU is very slow.*
- Caches (`actions/cache`): BuildKit layer cache of the two tool images (local cache directory, keyed by their
  Dockerfiles; replaced, not appended) and tar files of the cargo registry, cargo target and node_modules volumes
  (keyed by `Cargo.lock`, `package-lock.json` and the Dockerfiles, with the newest older entry as fallback). The
  production image build in `e2e` is not cached (its sources change every commit). Job timeouts: 60 minutes for `checks`, 90 for the browser and arm64 jobs (the weekly run is slower).
- Runner labels (checked 2026-12-20 against the GitHub docs): `ubuntu-26.04` and `ubuntu-26.04-arm` both exist, and
  `ubuntu-latest` already points to 26.04, so it is GA. Both arches use it, so amd64 and arm64 run the same OS.

### Dependency updates (decided 2026-12-20)

- Dependabot **alerts** only (and secret scanning with push protection). No Dependabot version or security update
  pull requests, and no `dependabot.yml`. *Why: those create branches on GitHub, and only `main` is ever there.*
- `./dev outdated` lists newer versions of crates (`cargo update --dry-run`), npm packages (`npm outdated`), base
  images (Docker Hub, same variant) and pinned actions (newest GitHub release); image and action versions younger
  than 7 days are shown but not proposed, for crates and npm packages the release date is checked by hand. Read-only. Updates are applied on a local branch, checked with `./dev ci`
  and merged like any change. Alerts are answered the same way, at once.
- The weekly `rebuild.yml` keeps base images fresh in between.

## 10. Maps, stations and fuel prices

- **Rule: the browser never talks to a third party**, with one exception that an admin has to choose: the live picture of
  OpenStreetMap (0.8.0, below). Every other map, station or price request goes to our backend, so
  `connect-src 'self'` stays. Device location is used only when the user taps for it and is sent only to our backend.
- MVP (M1): the station is free text plus optional pin coordinates on the stop. No external requests. Stations used
  before are offered from the vehicle's own stops (section 5, 11b); the `stations` table below is for M3's OSM extract.
- **"Nearby" in the form (0.4.0, step 15b): the phone compares the distances itself.** The app has the vehicle's stations
  with their places anyway (`GET /vehicles/{id}/stations`, whose `limit` goes up to 100 for this) and sorts them on the
  device. *Why: the location then leaves the phone only as the place of a stop the user saves; nothing to log or to
  protect on the server, and it also works without a connection, with the cached stations (section 8).* The distance is
  computed for display only, never stored. Stations without a place are not listed there. Finding stations the vehicle was
  never at needs the OSM extract (M3).
  - Code: `src/lib/stops/nearby.ts` (distance, order, limits: pure and unit-tested), `nearby.svelte.ts` (the search and its
    answer, one object per open form), `StationField` (what of it goes into the name's place), `draft.ts`. The two
    requests, for the location (`history/position.ts`, not cached, 15 s) and for the stations, start together; the one
    to the server says nothing about the location. A vehicle with more than 100 stations: the 100 most visited count.
  - **Where the location is kept**: in the memory of the open form, nowhere else. It is dropped when a station is
    picked, when it is removed, when the form closes, and on a change of the vehicle unless it goes with a typed name.
    **The outbox (as part of a saved stop) and the draft on the device get it only once sending was tried**, with the moment it was taken (`locatedAt`): from then
    on the server may have it and a retry after a reload has to be the identical request. A form that was closed before
    comes back with the name only. A picked station's place is not the phone's and is in the draft as before.
  - **The hour** counts from the moment of the location to the stop's time in the form, not from the clock. *Why: the place
    is right for that moment, however long the form stays open, and a retry later must not change the request.* Changing
    the time drops the place; changing it back brings it back. The time that follows the clock counts like a changed one: a stop saved more than an hour after the
    location keeps only the name.
  - **Late answers**: every search has a number, only the newest counts. Picking a station, saving, or changing the vehicle
    ends a running search. Typing does not: the name and its suggestions stay, and the name gets the place. When the
    field was left meanwhile, nothing opens; the answer is there when it is reached again.
  - While an earlier send may have arrived (retry), the button is hidden, so the request stays the same.
  - Without a secure context or `navigator.geolocation` there is no button.
- **Stations and places (0.8.0)**: OpenStreetMap's fuel stations and the cities, towns and villages of Europe, on our server.
  - *The file.* `scripts/station-file.py` reads Geofabrik's country extracts one after the other and writes one packed text file (its
    head describes the format): stations without those marked `access=private` or `no`, with the name (else brand, else operator),
    address and, where the town is unknown, the nearest place within 15 km. Measured for CH, AT, LU and LI: 6,945 stations and 10,498
    places in 0.42 MB; scaled up about 14 MB for Europe. Russia is left out, its extract has no European part.
  - *Into the image.* `stations.yml` makes it, `image.yml` copies the newest one. A missing or slow source never holds a release
    up: the files of the last month stay. Only a release that cannot find the file it needs is stopped (below).
    The data stays under the ODbL, apart from our code: `stations/NOTICE` goes with it, and everyone can download file and script.
  - *Into the database.* A job loads it when its date is newer than that in `station_data` (at the start, then daily): copied into
    temporary tables, then only what differs is written, in one transaction. A broken file changes nothing. What has left
    OpenStreetMap leaves the tables; stops keep their own copy of name and place. Another file (`STATIONS_FILE`) can hold other regions.
  - *On the motorway (0.19.0).* `scripts/motorway.py` says for each station `on`, `off` or nothing (the map does not tell). On: within
    400 m of a motorway, a slip road or a road with `motorroad=yes`, or in a mapped service area that is that near, and the public road beside it belongs to a network of less than
    10 km, without motorways, closed roads and what lies behind gates, that touches the motorway; or in a mapped service or rest area
    whose service roads alone touch it, not where a slip road ends at an ordinary one, though a lane at the back leads out. *Not every mapped area: in Germany 277 stations
    in one lie at an exit, on an ordinary road, most of them truck stops.* Unknown: as near, but without a public road within 150 m, or with
    a small network that does not touch the motorway or leaves the extract. Off: all others. The rule sees no carriageway, so nothing says on which side a station lies.
    osmium cuts out the roads around the few stations near a motorway, 1, 3 and 10 km far as needed; a country's whole road network
    never gets into Python. At a border the extract that holds the whole network decides. Measured: Switzerland 69 on,
    14 unknown of 3,761; Germany 460 on, 38 unknown of 17,998, in 7:19 minutes (2:07 without the marks); France, the largest extract, 557 on, 12 unknown
    of 12,093 in 8:09. At most 3.9 GB of memory and 0.9 GB of disk beside the extract (4 processors, without the download).
  - *Two files.* Releases before 0.19.0 refuse a station with another number of columns, so the file with the marks has a name of its
    own and a 2 in its first line; the old one is still made. `rebuild.yml` builds older releases with the newest `image.yml`: that one
    looks whether the release reads the marks (`scripts/motorway.py` is in it). The server reads both formats, and takes a file of the same date when only it has marks.
  - *The order of a release that needs new data*, as 0.19.0 does: push `main`; run `stations` by hand and wait until `stations-2.tsv.gz` is on the
    release `stations`; then push the tag. Without the file the image job of a release fails and says so, also when the download
    fails or the file is broken, after four tries. *Why not go on with the old file: the release would lack what it announces, and nobody would
    see it.* A build that publishes nothing only warns. `stations.yml` refuses data with implausible numbers, tries an
    invented extract first (`testdata/stations`), and uploads the new file before the old one.
  - *The marks beside the stations.* `station_motorway` has a row for each station that is on (true) or unknown (NULL), and
    `station_data.motorway_version` says which data they belong to. *Why no column in `stations`: release 0.18.0 copies its file into a
    table made like that one, and would refuse to load after a way back. It leaves the marks as they are; the version then differs, and they
    count for nothing until a file brings new ones.* `GET /map` tells with `stations.motorway` whether they count.
    With Europe's size the largest area takes about 20 ms instead of 6, one of a degree 1 ms: no further index.
  - *Searching* (`GET /vehicles/{vehicle_id}/map-stations`, every role for the vehicle): `south`, `west`, `north`, `east`, at most 6
    degrees each way, gives up to 300 stations, those nearest to the middle first, and `more`. `/map-stations/search?q=&lat=&lon=` gives
    up to 6 places (whole words first, then by size) and up to 30 stations (the nearest first) with words that begin like all typed ones,
    without accents and case. Both take `motorway=on` or `off`, which counts before the limit; a station nobody can place comes only without it.
    Each station tells its `motorway`, those of `GET /vehicles/{id}/stations` with an OSM ID too. A full-text index over plain words, no
    extension. With Europe's size (scaled up, 172,505 stations and 439,141 places): loaded in 17 s, 123 MB with indexes, 95 % of the searches within 22 ms, of the areas within 12 ms.
  - *Own names.* Each station has `own`: with `same: true` the vehicle's station with this OSM ID, whose name is shown; with `same: false`
    a station of the vehicle without an ID within about 100 m, about which the app asks. Nothing old is rewritten by itself.
    *Why the vehicle is in the address: its stops hold the names, and its access rule is the right one.*
- **The page for finding stations (0.11.0)** (`src/lib/finder/`) has no endpoint of its own. It shares the search, the rows, the question for the location and what is
  known of the picture with the dialog in the form (`src/lib/map/`).
  - *Asking.* `/map-stations` for 15 km to each side of the point, then 60 and 250 (at most the 6 degrees) while fewer than five stations come back. The middle
    is the point with two decimals; what the map shows is asked for with its edges moved outwards to hundredths of a degree, because the map stands on the
    location. What lies in the area the list has already is not asked for again.
  - *On or off the motorway (0.19.0)* (`motorway.ts`): sent only when `GET /map` says that the data has marks, because an older server refuses the
    parameter. The own stations are filtered on the device by their own `motorway`. The choice stays on the device like the view.
  - *Own stations* are marked by the server as before and sorted on the device, up to 100. `GET /vehicles/{id}/stations` and `own` tell the last pump price
    (`last_price_per_l`, `last_currency`) and, when it was not the vehicle's, the fuel (`last_fuel_type`, `last_fuel_type_other`), all of the newest stop that was not free.
  - *Links out* (`routes.ts`): Apple's older `daddr` form, which every iOS knows, Google's directions without a key, `geo:` on Android only.
  - The station goes into the form in memory (`adding.svelte.ts`), so it stands in no address and not in the browser's history.
- **The picture (0.8.0)**: `none` (default), `own` or `osm`, chosen by an admin (`PUT /admin/instance`, `map_picture`) or fixed by
  `MAP_PICTURE` (`map_picture_fixed`; another value is refused with `fixed`). `GET /map` tells signed-in users what to draw: the tiles'
  address, kind and deepest zoom, and the date of the station data.
  - *`osm`*: the browser itself fetches OpenStreetMap's tiles. Not through our server: its policy allows ordinary use by a page that
    names itself and credits it, and no proxies that hide who asks. CSP and `Referrer-Policy` allow it only then (section 2). A page
    that is open has the old headers until it is loaded again, and the service worker keeps the page together with its headers. So
    the administration has the worker renew its copy before it reloads, and the worker renews it with every start of the app
    (section 8, PWA). Whoever opens the map with the old headers is told to reload. The browser keeps these tiles as long as
    OpenStreetMap says, also after signing out: the policy asks for that, and a page cannot clear what belongs to another site.
  - *`own`*: one PMTiles file per country in the folder `MAP_DIR` (`maps/` in the install), vector tiles down to zoom 13. `GET
    /map/{z}/{x}/{y}` answers a single tile, `204` where no file has one, `no-store` like the rest of the API. *Why not kept by the
    browser: the tiles tell where somebody has looked, and must not outlive signing out. `Clear-Site-Data` would do it only with a
    connection, only over HTTPS and not in every browser; the tiles come from the own server and are small.* *Why single
    tiles and no byte ranges of the file: ordinary answers work with every cache, the browser needs no reader, and the access rules are
    those of the API.* Every country holds the world from above and one tile (about 7 km at zoom 12) beyond its border; every tile is
    a whole one, so the first file that has it answers and nothing is merged. The files are read, never mapped into memory, at most
    16 at a time. The log has the route, never the numbers of a tile. Measured with Switzerland in the 256 MB container: 1,000 tiles, 20 at
    a time, in 0.9 s, the app at about 31 MB and not growing.
- **Fetching a country (0.8.0)**: `GET /admin/map` lists the countries with size, date and state, `POST` and `DELETE
  /admin/map/countries/{code}/download` start and cancel, `DELETE /admin/map/countries/{code}` removes. Admins only.
  - The app cuts the country out of a PMTiles file of the world (`MAP_SOURCE`) with range requests: header, the directories it needs,
    then the tiles, four requests at a time. *Why in Rust and not with the `pmtiles` program: the app needs a reader anyway, and the
    program would add 50 MB of another language to an image of 60 MB, with its own security updates, and tell its progress only as text.*
  - Which tiles a country has is a list in the code (`map-countries.tsv`, made by `scripts/map-countries.py` from Natural Earth's
    outlines): the app needs no geometry, and nothing typed gets into a file name or an address.
  - It writes beside the file and renames at the end; before that it checks the space (500 MB stay free) and afterwards that the file
    can be used. One country after the other. Cancelling, a failure or a restart leave the map from before, and no rest: the
    app deletes unfinished files when it starts. A file that cannot be used counts as none and is shown as damaged.
  - Without the folder the app works as before and says so (`folder`: `missing`, `read_only`, `ready`).
  - The default source are the daily builds of Protomaps. They are kept for about a week, so the address holds the day (`{date}`) and the
    app looks back up to seven days. Protomaps discourages linking to these files and recommends a copy; each download is
    such a copy of a small part, but the address may change, hence the setting.
- **The map in the browser (0.8.0)**: `src/lib/map/`. `StationMap` is the dialog with search, list and questions, complete without a
  map; `MapView` the only file that knows MapLibre; `spots.ts` puts the vehicle's stations and the map's together (pure, unit-tested).
  - *MapLibre GL JS 6* (BSD-3, pinned), vector maps need WebGL2: without it, or when the system takes it away, the list is there.
    One map at a time, removed on closing. It works under the CSP as it is. *Why not Leaflet: its plugin for vector maps is only maintained, and a
    dark map needs vectors.* The look comes from `@protomaps/basemaps`, light and dark, with names in the app's language.
  - *Loaded only when the map is opened*: library, worker and look are files of their own (`?url`), fonts and symbols lie in
    `static/map/` (Noto Sans for Latin, Greek and Cyrillic, licences beside them). The service worker leaves all of it out of its first download. Together about 430 KB
    compressed, then fonts and tiles. Names in other scripts are left out; the name in the app's language stands there.
  - *Requests while the map moves* wait a quarter of a second and are ended when they are out of date (`newest.ts`). A part of the map larger than 6
    degrees asks for nothing and says "zoom in".
  - *The chosen station* goes into the form's fields as name, place and `station_osm_id`, and so into draft and outbox. Another name typed afterwards, or
    another place, drops the ID.
  - *What stays on the device*: that the location was refused, and that the live map was agreed to; both go on signing out. The location itself is
    in the memory of the open dialog. The own server gets the areas and, for the order of the results, the place searched around; neither is logged.
- **An own pin** is not a row in `stations`: it is the name and the place on the stop, as today. So everyone who shares the
  vehicle gets it as a suggestion and in "Nearby", other vehicles do not, and nothing goes to OpenStreetMap.
- Later, prices: optional server-side providers per country, off by default, keys in `.env`.

## 11. M0 build order

Each step is one local branch, squash-merged after `./dev ci` passes.

| # | Step | Done when |
|---|---|---|
| 1 | Dev containers and `dev` script (`up`, `cargo`, `npm`, `psql`), `.env.example`, `.gitignore` additions | `./dev cargo --version` and `./dev npm --version` work on a machine with only Docker |
| 2 | Backend skeleton: workspace, `config`, logging, `error`, `GET /api/v1/health`, `healthcheck` subcommand | A test calls the endpoint; a bad config lists all problems and exits |
| 3 | Database: pool, migrator, first migration (`instance_settings`, `users`, `sessions`, `audit_log`), API test harness with a fresh database per test | `./dev test` runs an API test against PostgreSQL |
| 4 | `gefuel-calc` crate with the pricing functions and `testdata/calc/` | Pricing table P1 to P11 passes in Rust and TypeScript; the float lint is active |
| 5 | Frontend skeleton: SvelteKit static, design tokens, first UI components, i18n with both languages and the key-parity test | `./dev npm run build` gives a static site; the parity test fails when a key is removed |
| 6 | Static serving, security headers, CSP with the script hash, cache rules | The backend serves the PWA; a unit test pins the CSP |
| 7 | `./dev check`, `./dev test`, `./dev ci`, repo checks, `cargo-deny`, the `pre-push` hook | `./dev ci` passes and fails for a seeded formatting error, lint error and fake secret |
| 8 | Password login, sessions, CSRF check, lockout and rate limits, logout, session list | API tests for all of section 6 "Sessions", "CSRF" and "Rate limiting" |
| 9 | Central access layer: routers, `CurrentUser`, `AdminUser`, the deny-by-default route test, OpenAPI document and generated types | A route added without a guard makes the test fail |
| 10 | First run: `admin` creation, generated password, forced change, wizard pages, `gefuel admin` subcommands | API tests cover the whole first-run flow; the pages exist (the browser test moved to step 12) |
| 11 | Production image and `deploy/compose.yaml` with hardening, `backup` profile | `./dev e2e` runs against the image; the container runs read-only as non-root |
| 12 | Browser test base: three projects, axe, 44 px helper, CSP and third-party request guards | Login and wizard pass on all projects, from a fresh database (generated password read from the log) to a finished setup |
| 13 | CI: `checks.yml`, pinned actions, `./dev outdated`, Dependabot alerts on | Green on `main`, on amd64 and arm64 |
| 14 | TOTP with recovery codes | API and browser tests incl. replay and wrong codes |
| 15 | OIDC: login, linking in the settings and the wizard, break-glass setting, test providers (in-process for the API tests, a small Node server in the Playwright container for `./dev e2e`) | API tests for the flow, for refused email matching and for login while the provider is down; browser test of linking and signing in |
| 16 | Invitations to the instance (password or provider sign-up, `OIDC_SIGNUP`), admin user list (disable, admin rights, password and TOTP reset), `invite_new_users` | API tests (expired, used, revoked, enumeration-safe answers, rate limits, last admin, step-up, audit); token never in logs; browser test of invite, accept, TOTP reset with step-up and disabling |
| 17 | PWA: manifest, icons, service worker with update prompt | Installable; opens offline to the shell; no `/api` in any cache |
| 18 | `release.yml`, `rebuild.yml`, changelog, first tag `v0.1.0` | Multi-arch image on GHCR; the empty app runs behind its public address with OIDC |

M1 then starts with the consumption and currency functions (tables C and F), the vehicle and stop tables, and the
quick-fill form.

## 12. Decisions of 2026-12-20 (were open questions)

1. Dependabot: alerts only, no update pull requests; `./dev outdated` instead (section 9).
2. A stop without odometer counts its litres in its segment and is only not a measuring point (section 5).
3. A vehicle's currency can be changed only while the vehicle has no stops; every stop keeps its own currency.
4. The amount paid can be typed instead of calculated (section 5).
5. A login through the identity provider does not ask for Gefuel's TOTP.
6. Sessions: 30 days without use, 180 days at most.

## 13. M1 build order (2026-12-21)

Same rules as M0: each step is one local branch, squash-merged after `./dev ci` passes; every step ends in something
testable. Three releases, so real stops can be logged early (M1 is done when real stops have been logged for two
weeks, see [scope.md](scope.md)) and family sharing follows right after. Reviewed independently before the start.

**Release 0.2.0: log real stops (online)**

| # | Step | Done when |
|---|---|---|
| 1 | Consumption and currency functions in `gefuel-calc` and `frontend/src/lib/calc`, test vectors in `testdata/calc/` | Tables C1 to C17 and F1 to F9 pass in Rust and TypeScript; the property test (insertion order never changes results) runs |
| 2 | Vehicles backend: migration (`vehicles`, `vehicle_plates`, `vehicle_members`; foreign keys for `users.default_vehicle_id` and `invitations.vehicle_id` while the tables are empty), `VehicleAccess<Read/Write/Own>` reading owner and members, vehicle API (create, list, edit, delete, plates; currency locked once a vehicle has stops; currency inherited from the user's default, else the instance's), default vehicle (any vehicle the user can see, owned or shared; a user with exactly one vehicle has it as default automatically) and `PATCH /me` for the user's defaults; what happens to the default vehicle when its vehicle is deleted, left or the membership removed | API tests incl. the generated access matrix of section 7 with members seeded directly (no role: 404, role too low: 403) |
| 3 | Design: mockups of the main screens (dashboard, quick-fill form, history, vehicle switcher, tab bar) in two or three directions; runs in parallel to steps 1 and 2, the owner chooses | A chosen direction with tokens (colour, type scale, spacing, radius) and component list, written into [ux.md](ux.md) |
| 4a | App shell in the chosen look: tab bar (dashboard, history, add, statistics as a placeholder until M3, more), top bar with the vehicle switcher, side navigation from 1100 px, the components (section 8), the M0 pages restyled | Browser tests: navigation on all projects, axe, 44 px check |
| 4b | Vehicle pages `/vehicles`, `/vehicles/[id]`, the empty state on the dashboard and `/add` for a user without any vehicle (invited users never see the wizard): "add your own vehicle" or wait for a shared one, which then appears by itself; no vehicle is forced, the wizard's "first vehicle" page, settings for default vehicle and currency | Browser tests: a new user adds a vehicle from the empty state; the wizard's vehicle page |
| 5 | Fuel stops API: migration (`fuel_stops`, every `CHECK` final; `fx_source` includes `ecb` from the start), create with a client UUIDv7 (idempotent; the same ID with another body, vehicle or user, or for a deleted stop, gets a defined answer), list, get, edit (`version` conflicts), delete (soft) and restore, odometer order check, pricing with coupon and typed paid amount, typed exchange rate, fuel type, station (text; optional coordinates), tags, note, consumption per stop | API tests for every rule of section 5 through the API, the idempotency cases, version conflict, child IDs of another vehicle give 404 |
| 5b | "Vehicle" instead of "car" everywhere (database, API, routes, code), vehicle type with its icons, native pickers with a typed name for another fuel | Tests update a 0.1.3 database and run statements of 0.1.3 on the new schema; API, `CHECK` and form tests for `vehicle_type` and `fuel_type_other`; the form at 320 px and with 200 % text |
| 6 | Quick-fill form `/add`: number fields, date and time prefilled, last odometer as hint, full/partial, coupon, typed paid amount, currency and rate, plausibility warnings, confirmation with the consumption since the last full tank; an unsent form is kept as a local draft with a retry on network errors | Browser test of the whole flow with a tap count (fixed upper bound), both languages; the draft survives a failed save |
| 7 | History and detail: `/history` by month (newest first, consumption per anchor), `/history/[id]` read-only first, with the edit form as a view of its own in it: the extra fields (fuel type, station with "use my location" for the coordinates, tags, note), "missed previous stop" and "odometer unknown"; delete with undo | Browser tests: edit, delete and undo, flagged and unknown-odometer stops change the consumption as in C5 and C6 (every row of the table: API test) |
| 8 | Summary endpoint per vehicle (period averages as in C12 to C14, cost per 100 km, last stop, days since it) and the dashboard's fixed tiles with the add button | API test against the calc vectors; browser test with seeded stops |
| 9 | `./dev migrate-check` (a dump restored into a throwaway database, migrations run), release 0.2.0, update of the homelab instance | migrate-check passes on a copy of the real data; the previous release starts on the new schema; real stops can be logged on the phone |

**Release 0.3.0: family sharing**

| # | Step | Done when |
|---|---|---|
| 10 | Sharing API: add a member from the list of accounts (search) or by a link that someone with an account accepts (role `member` or `read_only`), the instance settings `share_from_list` and `share_by_link`, change roles, remove, leave, transfer ownership, audit; open links become void when the vehicle is deleted, its owner changes or links are switched off | API tests for every sharing rule of section 7, both settings in every combination, and the void rules |
| 11 | Sharing UI: the section "Shared with" on `/vehicles/[id]` with the member list, adding from the list (search), link and QR code (each only while it is on), the two switches in the administration, the vehicle variant of `/invite` (sign in, then join), write actions hidden for read-only members, the dialog for `409` version conflicts | Browser test: share a vehicle, the other user logs a stop; a read-only member sees no edit buttons |
| 11b | Frequently used stations: `GET /vehicles/{id}/stations` (derived from the stops, grouped by name and place), the station field as an accessible combobox outside the fold of `/add` and the edit form, the coordinates part of the form's values (draft, retry) | API tests for grouping, spellings, places, deleted stops, other vehicles, roles, `q` with special characters and limits; browser tests: pick, narrow, change the name after picking, draft and retry with a picked station, edit; axe, 320 px and 200 % text |
| 11c | Theme switch: System, Light, Dark in "More", saved in the account (`PATCH /me` with `color_mode`) and on the device, the dark tokens once in `:root[data-theme='dark']`, the theme set before the first paint by a hashed inline script, `theme-color` and `color-scheme` follow | API test of the values; unit tests of the tokens' contrast in both themes and of the script; browser tests on phone and desktop: all choices against both system settings, kept after reload and sign-in, no wrong first paint, save failure, keyboard, axe in forced light on a dark system and forced dark on a light one |
| 11d | Fuel price links: `/prices` with services per country (`src/lib/prices/services.ts`, checked by hand before each release), the country on top without location and without any request, a cell in "More" and a row at the end of the dashboard, external links with `noopener noreferrer`; an administration switch (instance setting, on by default) comes last | Browser tests on phone and desktop: both entries, choosing and remembering a country, France as text with a copy button, no request to other hosts, no referrer; unit tests of the list and of the country rule |
| 11e | 15 vehicle types with an icon each, chosen from pictures (`vehicle_kind` next to `vehicle_type`, `vehicles` migration), icons on a tinted square and plate badges in the list, the switcher and on the vehicle's page | Tests run statements of 0.2.0 on the new schema and `./dev upgrade-check` lets the image of 0.2.0 edit a vehicle with a new type; API tests for all types, unknown ones and a client of 0.2.0; browser tests of the picker by touch and keyboard, the plates, 320 px and 200 % text |
| 12 | Release 0.3.0 | Shared vehicles work on the instance |

**Release 0.4.0: background jobs, exchange rates, offline, export (end of M1)**

| # | Step | Done when |
|---|---|---|
| 13 | Job runner (Tokio task with a PostgreSQL advisory lock), the purge of deleted vehicles and stops after 30 days, ECB exchange rates (`exchange_rates`, daily file, 90-day file at first start, full history on demand, `FX_PROVIDER`, newest rate up to 7 days back, `fx_rate_required`) | Tests for the purge and for F5 to F7 against stored rates; the fetcher is tested against saved ECB files, never the network |
| 14 | Offline: IndexedDB cache and outbox, sync state machine (section 8 table, incl. 403 and 404 for a vehicle one was removed from), "not synced yet" icon and count, provisional consumption, warning on logout with a full outbox, `navigator.storage.persist()` | Vitest for the state machine (`fake-indexeddb`); browser test: create offline, go online, the stop syncs once |
| 15 | Export: CSV per vehicle and full JSON backup (format version, explicit units), from the settings and (CSV) the vehicle's page | Golden-file tests of both formats; the JSON backup validates against its schema (section 5, "Export"; section 8, "Downloads") |
| 15b | "Nearby" in the station field of `/add` (section 10): the location on a tap, the vehicle's own stations by distance on the device, the phone's place for a new name unless it is inexact or the stop is not from now | Unit tests for distance, order, the 5 km, 200 m and one hour limits; browser tests with a set location: pick, new name, refused, inexact; no request carries the location before the stop is saved |
| 16 | Release 0.4.0 | M1 is done once real stops have been logged for two weeks |

**Release 0.6.0: desktop**

| # | Step | Done when |
|---|---|---|
| D1 | Design of the missing pages: form for a new stop, "More" with the settings, administration | Approved by the owner |
| D2 | Sidebar and rail, sheets at the right edge, dashboard, vehicle pages, "More", settings and administration in their desktop layout | Browser tests at 1440 and 1100 px; at 1099 px the phone layout is unchanged |
| D3 | API: filters, `matching`, batch, CSV of a selection | API tests per outcome (done, skipped, refused), rights matrix, rollback of a refused stop, repeat after a lost answer |
| D4 | History as a table with the sheet for a stop, the form for a new stop, filter by year and search | Keyboard path and focus tested in the browser; axe; long names and large amounts |
| D5 | Selecting several stops: bar, "select all that match", report, undo, the note about consumption | One browser test per outcome of the report; a read-only member can only export |
| D6 | "What's new" in "About Gefuel" and once per person after an update; the instance's name, language and currency in the administration (the password sign-in switch moved there with D2) | Unit tests for when it shows; one browser test: shown once, not over the form, not again on a second device |
| D6b | Install card on the dashboard and the page "Install as an app" | Unit tests for when the card shows; one browser test: card, steps, "Not now" also on a second device, nothing in the installed app |
| D7 | Release 0.6.0 | Real screenshots of all pages, phone and desktop, light and dark |

D2 and D3 do not touch the same files and can be built at the same time; D4 needs D2, D5 needs D3 and D4. Selecting on the
phone came with 0.7.0.

**Release 0.7.0: the form as each user needs it** (decided 2026-12-23; details follow before building)

- Every user chooses per field: in the form, under "More details", or hidden. Litres, price, odometer and full tank stay.
- Trip meters A and B, off by default, compared with the odometer. (Both built.)
- Two prices: the price paid (after the discount) and, if wanted, the effective price before rounding (built). Clearly more paid is a
  question, no longer refused; the stop's page shows discount and rounding as amounts (built).
- Selecting several stops on the phone (built): a mode of the history with the desktop's selection, requests, questions and report. The mode is a
  step in the browser's history (`page.state.selecting`), so "Back" ends it; the questions lie on top of it as steps of their own.
- One hint "is a stop missing before this one?" (built).
- Kilometres, consumption and cost per year (built).

**Release 0.8.0: stations on a map** (moved forward from M3; decided 2026-12-23)

| # | Step | Done when |
|---|---|---|
| K1 | Research and decision: size, source and renewal of the station extract, place names and map file; what an admin has to do (done) | Written down in section 10, with measured sizes |
| K2 | Station file, `stations` and `places`, loading them, search by name or place and by map area; the picture's setting, the maps of countries with their downloads (built, API only) | API tests; no request to a third party while the app is used, except the live picture an admin chose |
| K3 | The pages: administration and setup of the picture, map in the station field: pick a station, set and name an own pin (built) | Browser tests: pick, own pin, keyboard, no map file, no connection |
| K4 | Release 0.8.0 | |


**Release 0.9.0: import from spreadsheets** (moved forward from M4; decided 2026-12-23; details follow before building)

- CSV and XLSX, ODS if it comes cheaply; several sheets into several vehicles at once; columns matched by name and by their values, to correct
  before anything is stored; the whole import can be undone. Read in the browser, checked on the server like typed stops.
- The imports from other apps (M4) become ready-made mappings of the same importer.
- The server's part is built (section 4, "Imports"), and the switch "the tank was full at purchase" (section 5, "Consumption"). The pages are in [ux.md](ux.md) ("Import").

Notes:

- Units stay km and litres (section 4); `vehicles.distance_unit` and `volume_unit` are left out until other units come.
- The JSON backup's round trip (export, wipe, import) needs the import, so its test comes with M4; step 15 fixes the
  format.
