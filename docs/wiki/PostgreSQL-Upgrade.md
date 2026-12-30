# A new major version of PostgreSQL

Gefuel keeps its data in PostgreSQL. Small updates of it, such as 18.6 to 18.7, need nothing from you: they come with a new `compose.yaml`
and read the same data. Once a year PostgreSQL has a new **major** version, such as 19 after 18. That one cannot read the folder of the old one, so the data has
to be moved once, by a dump and a restore. Nothing of this happens by itself, because it needs a dump that you have looked at and a few minutes without the app.

You need this page only when the `compose.yaml` of a new Gefuel release names another major version than yours. The release notes say so then. It does not matter whether you
have fetched the new file already, as on the page [Updates](Updates.md#update-composeyaml-too), or not: step 1 brings both cases to the same point.

As long as you keep your old `compose.yaml`, everything goes on with the old version.

## If somebody just changed the version

The database then does not start, and neither does the app: the page cannot be reached, `docker compose up -d` ends with
`dependency failed to start: container ... is unhealthy`, and `docker compose ps -a` shows `db` as `Restarting`. `docker compose logs db` says, over and over:

```
Counter to that, there appears to be PostgreSQL data in:
  /var/lib/postgresql/18/docker

This is usually the result of upgrading the Docker image without
upgrading the underlying database using "pg_upgrade" ...
```

Nothing is lost: the data was not touched. Put the old `compose.yaml` back as in step 1 below, run `docker compose up -d`, and Gefuel is as before. Do not delete anything in
`postgres/` to make it start. Then go on with step 2 when you have the time.

## The steps

Take 15 minutes in which nobody uses Gefuel. The examples go from 18 to 19; the commands for the dump are those of [Backups](Backups.md).

1. Begin with the **old** `compose.yaml`, and keep a copy of it under a name that nothing else uses. See which file names the version you have now, 18:

   ```
   grep "image: postgres" compose.yaml compose.yaml.old
   ```

   If it is `compose.yaml` (you have not fetched the new one yet; there may be no `compose.yaml.old`, or one from an earlier update):

   ```
   cp compose.yaml compose-postgres-18.yaml
   ```

   If `compose.yaml` names 19 already, and `compose.yaml.old` names 18:

   ```
   cp compose.yaml.old compose-postgres-18.yaml
   cp compose-postgres-18.yaml compose.yaml
   ```

   Now both name 18, whichever way you came. Go on only then:

   ```
   grep "image: postgres" compose.yaml compose-postgres-18.yaml
   ```

   *If no file names 18 any more,* take the `compose.yaml` from the [release](https://github.com/madotha/gefuel/releases) you had before, and save it under both names.

2. Stop the app, so that nothing is entered after the dump, and write the dump, still with the old version:

   ```
   docker compose up -d --wait db
   docker compose --profile backup stop app backup
   docker compose --profile backup run --rm --no-deps -e BACKUP_ONCE=1 backup
   ```

3. Check that it can be read, and copy it to another machine together with `secrets/`:

   ```
   sudo ls backup/daily
   sudo cat backup/daily/gefuel-YYYY-MM-DD.dump | docker compose exec -T db pg_restore --list | head
   ```

4. Stop everything and put the old data aside. It is your way back:

   ```
   docker compose --profile backup down
   sudo mv postgres postgres-18
   ```

5. Get the new `compose.yaml`. It must name 19 now:

   ```
   curl -fsSLO https://github.com/madotha/gefuel/releases/latest/download/compose.yaml
   grep "image: postgres" compose.yaml
   ```

6. Start only the database. It makes a new, empty one, with the password from `secrets/`:

   ```
   docker compose up -d --wait db
   ```

7. Fill it from the dump:

   ```
   docker compose exec -T db dropdb -U gefuel --force gefuel
   docker compose exec -T db createdb -U gefuel gefuel
   sudo cat backup/daily/gefuel-YYYY-MM-DD.dump \
     | docker compose exec -T db pg_restore --exit-on-error --no-owner -U gefuel -d gefuel
   ```

8. Start the app, look at the log and sign in:

   ```
   docker compose up -d
   docker compose exec -T db postgres --version
   docker compose logs --tail 20 app
   ```

   With the nightly backup, start it as well: `docker compose --profile backup up -d`.

The fuel stations of the map are not in the dump; the app loads them again from its image within a minute. When all has gone well for a few days, delete `postgres-18/`,
`compose-postgres-18.yaml` and, if there is one, `compose.yaml.old`.

*If step 8 shows the setup with the user `admin`,* the app was started before the dump was in the database. Do steps 6 to 8 again, with `docker compose stop app` before
them; nothing is lost.

## The way back

At any time while `postgres-18/` is there:

```
docker compose --profile backup down
sudo mv postgres postgres-19
sudo mv postgres-18 postgres
cp compose-postgres-18.yaml compose.yaml
docker compose up -d
```

What was entered after the change stays in `postgres-19/` and is not in the old database. Whoever signed in anew since then signs in once more.

## If your data is elsewhere

With `POSTGRES_PATH` in `.env`, rename that folder instead of `postgres/`. If it names a Docker volume (`postgres-data`), leave the volume as it is and set
`POSTGRES_PATH` to a new, empty folder in step 4; the way back is the old value.
