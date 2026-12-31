# Operations

## Deployment

- Runs in Docker behind a reverse proxy with HTTPS; OIDC is optional.
- Quick start: `compose.yaml` alone in an empty folder and `docker compose up -d`; secrets are generated into
  `secrets/`, the data lives in `postgres/`, dumps in `backup/`, maps of countries in `maps/`, all next to `compose.yaml`.

## Backups

- Nightly database dump, kept 30 days plus 12 monthly ones. Photos of vehicles are in it and cannot be compressed: 10 of them add up to 5 MB to each dump, so about 200 MB to 42 kept ones.
- The dump leaves out the stations and places of OpenStreetMap (the app loads them again from its image), and `maps/` needs no backup.
- `secrets/` is backed up together with the dumps (without `SECRET_KEY` the second factors in a dump are lost, push messages have to be switched on again on every device, and the other channels set up again).
- A dump is restored into an emptied database, never over a filled one. *Why: tables of a newer version would stay and stop the migrations of the restored state.* The steps are in the wiki (`docs/wiki/Backups.md`); `./dev restore-check` runs them as they stand there, before every release.
- Export in the app (settings): a JSON backup of one user's data and a CSV per vehicle (see [data-model.md](data-model.md)). It is a personal copy, not a replacement for the dumps: it holds no other users' data, no accounts and no settings.

## Updates

- Instances follow a major-version image tag, so a breaking release never arrives with a plain pull.
- An update is safe to try and to take back: the previous release must start on the updated database.
  `./dev upgrade-check` (part of `./dev ci`) proves both ways with made-up data.
  This holds from 0.2.0 on. Exception: 0.1.0 to 0.1.3 refuse a database with newer migrations, so going back from
  0.2.0 to 0.1.3 needs the dump from before the update: take one right before updating.

### Try an update on a copy of the real data

Before a release (or before updating an instance to a version built from source), on a machine with a checkout of
the new version:

1. Take a fresh dump on the instance: `docker compose --profile backup run --rm --no-deps -e BACKUP_ONCE=1 backup`
   writes `backup/daily/gefuel-<date>.dump` (mode 600, owned by root).
2. If your user cannot reach that file, copy it to a private folder outside the checkout.
3. `./dev migrate-check <path to the dump>`. It restores the dump into a throwaway database, starts the new version
   on it and checks: healthy, all migrations applied, no rows lost or added in the existing tables, all constraints
   and indexes valid, smoke checks. The last line is `migrate-check: passed` or `migrate-check: FAILED` (exit code 1).
4. Delete the copy of the dump.

The instance is not touched. The dump is mounted read-only into a container without network; the restored data is
deleted at the end, and nothing prints row contents (error messages leave values out).

### Try push messages on real devices

No test can: the browser tests use a stand-in. After a change of `src/push/`, `src/lib/push/` or the service worker, on an iPhone (app on the home screen) and on Android:

1. Switch it on, send a test message, lock the device: it shows. A tap opens the app.
2. With a plan due today: one message within about an hour, between 9:00 and 21:00; a tap opens the inbox.
3. Sign out: a new due date sends nothing to the device.

### Try mail, Telegram and Discord with the real services

No test reaches them: the backend's tests use stand-ins. After a change of `src/channels/`: set each one up, send a test message, get a real reminder, block the bot or delete the webhook (the channel goes and the inbox says
so), and end the mails with the button of a mail program and with the link in the text.

## Releases

- SemVer; changelog in Keep a Changelog format, written per change.
- A release needs the green full check of exactly the tagged commit. Pushed together with `main`, the tag waits for it;
  if the check is red, nothing is published.
- Tag `vX.Y.Z` builds and publishes the image to GHCR via GitHub Actions on GitHub-hosted runners; the release
  carries `compose.yaml` and `env.example`. A weekly rebuild brings base-image security updates to the newest release.
- The wiki pages (`docs/wiki/`) are updated in the same change as what they describe; the release copies them to GitHub's
  wiki. GitHub creates the wiki only when its first page is saved in the browser: once per repository, by hand.
- The links to fuel price services (`frontend/src/lib/prices/services.ts`) are checked by hand before each release: each
  address still opens, still shows prices for that country, and the provider's terms still allow linking. The date of the
  check is written into the file (`checked`); a service that is gone is removed, one that asks not to be linked gets
  `link: false`.
- First releases v0.x during M0 to M4 (v0.1.0: the M0 foundation).
- v1.0.0 after M4.

## Repo workflow

- Only `main` is public; no branches on GitHub.
- Development on local branches, squash-merged into `main`.
- The squash commit body carries the detailed description a pull request would have (what was done and why).
- `./dev ci` runs locally in containers before a merge: all checks, but of the browser tests only the core and what the
  change touches (about 15 minutes). The full check runs on GitHub after every push to `main`, which may be red there
  until a fix is pushed; look at the result before starting the next thing.

## Testing

- Unit tests for calculations (consumption, partial and missed stops, coupon, currency, units).
- API tests.
- Phone-size browser tests of the fuel-stop flow, including 44 px targets.
- Automated accessibility checks.
- Migrations keep the previous release startable and are tried on a copy of real data first.
- A test that fails only sometimes is a bug and is fixed before the next release.
- Which run does what, and the rules for new tests: [architecture.md](architecture.md), section 9.
- Each release is tried on a phone with real data before it is published.

## Licence

- AGPL-3.0-or-later; the name "Gefuel" and its logo are excluded (all rights reserved), see `NOTICE`.
