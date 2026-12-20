# Gefuel

A self-hosted, phone-first app for logging fuel stops and keeping an eye on what a car really costs: fuel prices,
consumption and other car expenses.

> 🚧 **Work in progress:** Gefuel is in its early development stage. There is nothing to install yet.

## Concept

What Gefuel is meant to become, and why, is written down in [concept/](concept/README.md).

## Development

The only prerequisite is Docker with Compose; Rust and Node.js run in containers.

```
./dev help    # lists all commands
./dev fmt     # format all code (cargo fmt, prettier)
./dev check   # fast: formatting, clippy, sqlx metadata, svelte-check, eslint, i18n parity, repo checks
./dev test    # backend tests (real PostgreSQL), frontend tests, frontend build
./dev ci      # the whole gate: check + test + dependency audit + browser tests
./dev openapi # regenerate backend/openapi.json and the frontend's API types after API changes
./dev hooks   # install the pre-push hook (only main and tags; main only after a passing ./dev ci)
```

The first `./dev` run creates `.env` from `.env.example`.

Run `./dev ci` before every merge into `main`; it records the checked tree, and the pre-push hook refuses to push
a `main` that was not checked. Browser tests are not there yet, so `./dev e2e` only prints that and succeeds.
The repo checks (`scripts/repo-check.sh`) also read an optional, git-ignored `.repo-check.local` with your own
forbidden strings (host names, personal names), one regular expression per line.

## License

The code is licensed under the [GNU Affero General Public License v3.0 or later](LICENSE). If you run a modified
version for others over a network, you must offer them its source code. The name "Gefuel" and its logo are not
covered by the license; see [NOTICE](NOTICE).
