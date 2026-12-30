# Updates

What changed is in the [changelog](https://github.com/madotha/gefuel/blob/main/CHANGELOG.md) and in the
[release notes](https://github.com/madotha/gefuel/releases). The version you run is in the app under "More", "About Gefuel".

## Update

```
docker compose --profile backup run --rm --no-deps -e BACKUP_ONCE=1 backup     # a dump right before
docker compose pull
docker compose up -d
```

If you use the nightly backup, add `--profile backup` to the last two commands as well. The app updates the database by itself at the
start. Phones show "New version available" with a button to reload.

## Update compose.yaml too

`docker compose pull` brings a new app, not a new `compose.yaml`. That file is part of the release as well: new settings work only
when it passes them on, and it names the PostgreSQL version. Now and then, and whenever the release notes name a new setting,
replace it before updating:

```
cp compose.yaml compose.yaml.old
curl -fsSLO https://github.com/madotha/gefuel/releases/latest/download/compose.yaml
```

**When the new file names another major version of PostgreSQL** (`grep "image: postgres" compose.yaml.old compose.yaml`: 19 instead of 18), do not start it yet: the database would
not start. First move the data as in [A new major version of PostgreSQL](PostgreSQL-Upgrade.md): it begins by putting the old file back. Do not repeat the two commands above meanwhile,
or `compose.yaml.old` is the new file as well. The release notes say so, too.

Your `.env` and the four folders stay as they are. Changes of your own belong into `compose.override.yaml`, see
[Installation](Installation.md#your-own-changes-to-composeyaml).

## Which version you get

- By default the image tag is `0`: the newest 0.x release. A release with a new major version, which may break something, never
  arrives with a plain pull.
- To update only on purpose, set `GEFUEL_VERSION` in `.env` to a full version such as `0.4.0`, and change it when you want to.
- The newest release is rebuilt when its base image gets security updates; the check runs weekly. A pull of `0`, `0.4` or
  `latest` brings the rebuilt image. The image of a full version never changes.

## Going back

Every release is checked against the one before it: the previous release also starts on the database that the new one has
updated. To go back one release, set the version and start again:

```
# in .env: GEFUEL_VERSION=0.3.0
docker compose up -d
```

Going back further is not checked; restore a dump from that time instead, see [Backups](Backups.md#restore-a-dump).

Exception: 0.1.0 to 0.1.3 refuse to start on a database that a newer version has updated. Going back to them needs the dump from
before the update.
