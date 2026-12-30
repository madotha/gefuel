# Development

For people who change Gefuel's code. How it is designed, and why, is in the
[concept](https://github.com/madotha/gefuel/blob/main/concept/README.md), above all in
[architecture.md](https://github.com/madotha/gefuel/blob/main/concept/architecture.md).

## Commands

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
./dev restore-check # a backup made and restored with the commands of the page Backups (part of the full check)
./dev quickstart # the quick start of the README, checked: compose.yaml alone, no settings, generated secrets
./dev openapi # regenerate backend/openapi.json and the frontend's API types after API changes
./dev hooks   # install the pre-push hook (only main and tags; main only after a passing ./dev ci)
```

The first `./dev` run creates `.env` from `.env.example`.

Heavy commands (builds, tests, checks) wait for each other, also across worktrees, so two of them never run at
the same time. The development containers are limited to 4 CPUs and 4 GB (Rust), 2 CPUs and 2 GB (Node.js and the
browser tests), and Rust compiles with 4 parallel jobs, so builds leave room for other services on the same
machine; raise the limits in `.env` on a machine of its own. Heavy commands also refuse to start when Docker's disk has less than 8 GB free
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
changelog section, `compose.yaml` and `env.example`. Then `wiki.yml` copies the pages in `docs/wiki/` to the GitHub wiki,
if it is the newest release; started by hand it copies those of the chosen branch or tag. Edit the pages in the repo, never in the
wiki: the next copy replaces everything there. `release.yml` started by hand only builds and tests. `rebuild.yml`
rebuilds the newest release every week on the newest digest of its base image, when that changed, and moves
`X.Y`, `X` and `latest` (plus `X.Y.Z-<date>`); `X.Y.Z` itself never changes.

Every action is pinned by commit SHA; the workflow is checked by `./dev check` (`scripts/repo-check.sh` and
actionlint). Dependabot alerts are enabled, but not Dependabot update pull requests (they would create branches):
run `./dev outdated` now and then. It lists newer versions of crates, npm packages, base images and pinned actions,
and only proposes versions that are at least 7 days old. It changes nothing; apply updates on a local branch and run
`./dev ci`.
