# Backups

A backup has two parts: the database dumps, **and the folder `secrets/`**. Keep both on another machine.

## Nightly dumps

The dumps contain everything the app stores, photos of vehicles included (up to 512 KiB each).

```
docker compose --profile backup up -d
```

starts an optional service that writes a dump every night at 03:00 UTC and keeps the newest 30 daily and 12 monthly ones:

- `backup/daily/gefuel-YYYY-MM-DD.dump`
- `backup/monthly/gefuel-YYYY-MM.dump`, the first dump of each month

Hour, numbers and folder can be changed, see [Settings](Settings.md#backups). The folder (`BACKUP_PATH`) must be writable by root. The files
belong to root and only root can read them.

`docker compose logs backup` shows `backup: wrote ...` for every dump, or `backup: FAILED`. Look at it now and then.

## A dump right now

While Gefuel runs:

```
docker compose --profile backup run --rm --no-deps -e BACKUP_ONCE=1 backup
```

It replaces the daily dump of the same day (UTC), if there is one.

## Why secrets/ belongs to the backup

`secrets/secret_key` (or your own `SECRET_KEY`) protects the authenticator secrets and recovery codes in the database. A dump restored
with another key has no working codes, and everyone with two-factor sign-in needs a reset: by an admin in the app, or with
`docker compose exec app /app/gefuel admin reset-totp <user>`. Push messages have to be switched on again on every device, and reminders by mail, Telegram and Discord
set up again. Passwords and all other data are not affected.

Whoever has both the dumps and `secrets/` has everything: keep the copy private.

## Restore a dump

This replaces all current data. Use the version of Gefuel the dump comes from, or a newer one, which updates the restored
database at its start.

On a new machine, first follow [Installation](Installation.md), but put the saved `secrets/` (and `.env`) next to `compose.yaml`
**before** the first `docker compose up -d`.

1. Pick a dump and check that it can be read:

   ```
   sudo ls backup/daily backup/monthly
   sudo cat backup/daily/gefuel-YYYY-MM-DD.dump | docker compose exec -T db pg_restore --list | head
   ```

2. Stop the app, and keep the current state in case you need it after all:

   ```
   docker compose stop app
   docker compose exec -T db pg_dump -U gefuel --format=custom --no-owner gefuel > before-restore.dump
   ```

3. Replace the database by an empty one and fill it from the dump:

   ```
   docker compose exec -T db dropdb -U gefuel --force gefuel
   docker compose exec -T db createdb -U gefuel gefuel
   sudo cat backup/daily/gefuel-YYYY-MM-DD.dump \
     | docker compose exec -T db pg_restore --exit-on-error --no-owner -U gefuel -d gefuel
   ```

4. Start the app and sign in:

   ```
   docker compose start app
   docker compose logs --tail 20 app
   ```

Everything is as it was at the time of the dump, sign-ins as well: a device that was signed out since then is signed in again, and a password changed since then is the old
one. If the backup had to come back because of a lost phone or a stranger, sign out the others under "Your devices" in the settings and change the password again.

The fuel stations of the map are not in the dump; the app loads them from its image within a minute.

Delete `before-restore.dump` afterwards; it holds everything the database held.

*Why an empty database: an older dump does not know the tables of a newer version. Left standing, they stop the app from updating
the restored database.*

These commands are tried out before every release, as they stand here, with made-up data. A new major version of PostgreSQL needs a few more steps:
[A new major version of PostgreSQL](PostgreSQL-Upgrade.md).

## The export in the app is not a backup of the instance

"Export" in the app gives one user a copy of what they can see. It holds no accounts, no settings and nothing of other people,
and its JSON file cannot be imported yet. See the [user guide](User-Guide.md#export).
