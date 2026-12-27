# Settings

Settings are environment variables in a file `.env` next to `compose.yaml`. All of them are optional. After a change run
`docker compose up -d` (with `--profile backup` if you use the backup service).

`.env` may hold secrets: keep it private and never commit it. A commented example is attached to every release as
[env.example](https://github.com/madotha/gefuel/releases/latest/download/env.example).

If a setting is wrong the app does not start; `docker compose logs app` lists every problem at once.

## Address and network

| Setting | Default | What it does |
|---|---|---|
| `PUBLIC_URL` | `http://localhost:8080` | The one address users open: `https://`, host, optional port, no path. `http://` is accepted only for `localhost` and, unencrypted, for [private IP addresses](Installation.md#try-it-at-an-ip-address-without-https) |
| `GEFUEL_BIND` | `127.0.0.1` | Address on the host the app is published on. For a proxy on another machine: an address of this host on a private network |
| `GEFUEL_PORT` | `8080` | Port on the host |
| `TRUSTED_PROXIES` | the subnet of the `web` network | The proxy's addresses or networks, separated by commas (CIDR ranges allowed). Only they may set `X-Forwarded-For` |
| `GEFUEL_SUBNET` | see `env.example` | Subnet of the `web` network, where a proxy reaches the app. Change it when it clashes with another network |
| `GEFUEL_INTERNAL_SUBNET` | see `env.example` | Subnet of the `internal` network (app, database, backup; no way out). Change it when it clashes |

How to use them with your proxy: [Reverse proxy](Installation.md#reverse-proxy).

## First admin

| Setting | Default | What it does |
|---|---|---|
| `INITIAL_ADMIN_PASSWORD` | a generated one, printed to the log | Password of the account `admin` created at the first start: 12 to 128 characters, not a common one. It must be changed at the first sign-in. Remove it afterwards |

## Single sign-on

| Setting | Default | What it does |
|---|---|---|
| `OIDC_ISSUER` | off | The provider's address, exactly as it names itself, `https://` |
| `OIDC_CLIENT_ID` | off | The client ID the provider gave Gefuel |
| `OIDC_CLIENT_SECRET` | off | The client secret the provider gave Gefuel |
| `OIDC_NAME` | "Single sign-on" | The provider's name on the buttons, at most 40 characters |
| `OIDC_SIGNUP` | `invited` | `invited`: a new account needs an invitation. `open`: everyone the provider knows gets an account at the first sign-in |

The first three go together: all or none. Details: [Single sign-on](Single-Sign-On.md).

## Backups

| Setting | Default | What it does |
|---|---|---|
| `BACKUP_PATH` | `./backup` | Folder for the dumps, writable by root, e.g. a mounted share |
| `BACKUP_HOUR` | `3` | Hour of the nightly dump, 0 to 23, in UTC |
| `BACKUP_KEEP_DAILY` | `30` | How many daily dumps are kept |
| `BACKUP_KEEP_MONTHLY` | `12` | How many monthly dumps are kept |

They count only while the backup service runs, see [Backups](Backups.md).

## Secrets

Normally both are generated once into `secrets/`. A value in `.env` wins over the file.

| Setting | Default | What it does |
|---|---|---|
| `SECRET_KEY` | `secrets/secret_key` | 32 random bytes in base64 (`openssl rand -base64 32`) that protect authenticator secrets and recovery codes in the database. With another key none of these codes works |
| `DB_PASSWORD` | `secrets/db_password` | Password of the database user. Used when the database is created; changing it later needs `ALTER USER` in the database too |

## Database folder

| Setting | Default | What it does |
|---|---|---|
| `POSTGRES_PATH` | `./postgres` | Where PostgreSQL keeps its data. `postgres-data` uses a named volume instead, which is more reliable on Docker Desktop |

Set it before the first start: changing it later starts with an empty database.

## Exchange rates

| Setting | Default | What it does |
|---|---|---|
| `FX_PROVIDER` | `ecb` | `ecb`: rates of the European Central Bank. `none`: no request, every rate is typed |

Details: [Exchange rates](Exchange-Rates.md).

## Map

| Setting | Default | What it does |
|---|---|---|
| `MAP_PICTURE` | an admin chooses | `none`: stations as a list. `own`: maps of countries on this server. `osm`: live from OpenStreetMap |
| `MAP_PATH` | `./maps` | The folder for the maps of countries |
| `MAP_SOURCE` | Protomaps' daily builds | Where they are cut out from |

Details: [Fuel stations and the map](Map.md).

## Reminders by mail and Telegram

Dates and deadlines are always in the app's inbox. With these settings people can also get them by mail or Telegram.
An admin then switches each way on under "Administration". Discord needs no setting, only the switch.

| Setting | Default | What it does |
|---|---|---|
| `SMTP_HOST` | off | The mail server that takes the mails: name or IP address, without port |
| `MAIL_FROM` | off | The sender: `gefuel@example.com` or `Gefuel <gefuel@example.com>`. Needed with `SMTP_HOST` |
| `SMTP_SECURITY` | `starttls` | `starttls` or `tls`. `none` is unencrypted and allowed only with `localhost` or a private IP address as `SMTP_HOST` |
| `SMTP_PORT` | `587` | With `tls` the default is `465`, with `none` it is `25` |
| `SMTP_USERNAME`, `SMTP_PASSWORD` | none | Both or neither |
| `TELEGRAM_BOT_TOKEN` | off | The token of a bot of your own, from [@BotFather](https://t.me/BotFather). Use the bot for nothing else |

- The server needs a way out to the mail server, to `api.telegram.org` and to `discord.com`.
- The mail server's certificate must come from a public authority. One of your own is not accepted.
- At most 10 mails a minute leave the instance; the rest waits.
- `SMTP_SECURITY=none` together with a password sends it unencrypted; the app says so in the log at every start.
- After `SECRET_KEY` was changed, these ways rest, and the log says so. With the old key they work again; else everybody removes them and sets them up again.
- Resetting a person's password also ends their reminders by mail, Telegram and Discord.

## Image and logs

| Setting | Default | What it does |
|---|---|---|
| `GEFUEL_VERSION` | `0` | Image tag. `0` follows the newest 0.x release, a full version such as `0.4.0` stays there until you change it. See [Updates](Updates.md) |
| `GEFUEL_IMAGE` | the published image | A whole image name, e.g. one you built yourself. `GEFUEL_VERSION` then has no effect |
| `LOG_LEVEL` | `info` | `error`, `warn`, `info`, `debug` or `trace` |
| `LOG_FORMAT` | `json` | `json` (one object per line) or `text` |

The log holds no request bodies, passwords or tokens. The one exception is the generated password of the first admin.

## A modified version

| Setting | Default | What it does |
|---|---|---|
| `SOURCE_URL` | Gefuel's repository | Where the source code of your version is, `https://` only |

Gefuel is under the AGPL-3.0. If you run a modified version for others over a network, its section 13 asks you to offer
them the source code of that version. Set `SOURCE_URL` to it: the address is then linked under "About Gefuel", on the
sign-in page and on the invitation page. If you changed nothing, leave it unset. A modified version also needs its own name and
logo, see [NOTICE](https://github.com/madotha/gefuel/blob/main/NOTICE).

## Settings in the app

Admins find these under "More", "Administration": the instance's name, default language and default currency (asked for when the
first admin sets it up), who may invite new people, the two ways to share a vehicle, and the page with
links to fuel prices. With single sign-on also who may sign in with a password.
