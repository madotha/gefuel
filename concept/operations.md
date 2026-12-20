# Operations

## Deployment

- Runs in Docker behind a reverse proxy with HTTPS; OIDC is optional.

## Backups

- Nightly database dump, kept 30 days plus 12 monthly ones.
- Export button in the app (CSV/JSON).

## Updates

- Instances follow a major-version image tag, so a breaking release never arrives with a plain pull.

## Releases

- SemVer; changelog in Keep a Changelog format, written per change.
- Tag `vX.Y.Z` builds and publishes the image to GHCR via GitHub Actions on GitHub-hosted runners.
- First public release v1.0.0 after M4.

## Repo workflow

- Only `main` is public; no branches on GitHub.
- Development on local branches, squash-merged into `main`.
- The squash commit body carries the detailed description a pull request would have (what was done and why).
- All checks run locally in containers before a merge, and again in CI on `main`.

## Testing

- Unit tests for calculations (consumption, partial and missed stops, coupon, currency, units).
- API tests.
- Phone-size browser tests of the fuel-stop flow, including 44 px targets.
- Automated accessibility checks.
- Migrations keep the previous release startable and are tried on a copy of real data first.
- A test that fails only sometimes is a bug and is fixed before the next release.
- Each release is tried on a phone with real data before it is published.

## Licence

- AGPL-3.0-or-later; the name "Gefuel" and its logo are excluded (all rights reserved), see `NOTICE`.
