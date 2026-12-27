# Installation

Gefuel runs as two containers (the app and PostgreSQL) with Docker Compose, on amd64 and arm64.

## Try it

All you need is Docker with Compose and one file:

```
mkdir gefuel && cd gefuel
curl -fsSLO https://github.com/madotha/gefuel/releases/latest/download/compose.yaml
docker compose up -d
docker compose logs app | grep "GEFUEL FIRST RUN"     # the password of the first admin
```

Open <http://localhost:8080> and sign in as `admin` with that password. On a server without a browser, forward the port
first: `ssh -L 8080:localhost:8080 <server>`.

No settings file is needed: the database password and `SECRET_KEY` are generated at the first start. What happens after the
first sign-in is described in [Users and administration](Users-and-Administration.md#first-start).

Without further settings Gefuel works only at `http://localhost:8080`. For phones and other computers it needs an address of
its own with HTTPS, see [Full setup](#full-setup).

### Try it at an IP address, without HTTPS

In a private network Gefuel also works at the server's IP address. Create a file `.env` next to `compose.yaml` with the address of your
server (here `192.168.1.20`), then run `docker compose up -d`:

```
PUBLIC_URL=http://192.168.1.20:8080
GEFUEL_BIND=192.168.1.20
```

Open exactly that address. It works for private addresses only (`10.x.x.x`, `172.16.x.x` to `172.31.x.x`, `192.168.x.x`, `fd..`), not for names. Know what you give up:

- Passwords and everything else cross the network unencrypted. Do not open the port to the internet, and do not use a password you have elsewhere.
- Browsers allow no offline use, no installed app, no location and no push messages without HTTPS.
- Other apps on the same IP address, on any port, get Gefuel's sign-in cookie from the browser and can also replace it. Use it only beside apps you trust.
- Single sign-on is not possible, and Gefuel believes no proxy: `TRUSTED_PROXIES` has no effect.

When you move to HTTPS later, change `PUBLIC_URL`; the data stays and everybody signs in once more.

## What is stored where

Everything the install keeps is in four folders next to `compose.yaml`:

| Folder | What | Back it up? |
|---|---|---|
| `postgres/` | The database | Through the dumps in `backup/` |
| `secrets/` | `db_password` and `secret_key`, generated unless set in `.env` | **Yes, together with the dumps** |
| `maps/` | Maps of countries, if an admin fetches [some](Map.md) | No, they can be fetched again |
| `backup/` | Nightly dumps, if you start the [backup service](Backups.md) | Copy them to another machine |

The folders belong to the containers' users; read them with `sudo`.

`secret_key` protects the second factor (the secrets of authenticator apps and the recovery codes) in the database. Without it
no such code works any more, see [Backups](Backups.md#why-secrets-belongs-to-the-backup).

## Full setup

For everyday use Gefuel runs behind a reverse proxy of your own, which provides HTTPS. Put a `.env` next to `compose.yaml`; the
example explains every setting, grouped from "just try it" to a full setup:

```
curl -fsSL -o .env https://github.com/madotha/gefuel/releases/latest/download/env.example
# edit .env: at least PUBLIC_URL, the https:// address users open
docker compose up -d
```

`PUBLIC_URL` must be exactly the address people type: here `https://`, the host, the port if it is not 443, no path. Gefuel cannot
run below a path such as `https://example.com/gefuel`.

All settings are listed in [Settings](Settings.md). Good next steps are the [nightly backup](Backups.md) and
[single sign-on](Single-Sign-On.md), if you have a provider.

## Reverse proxy

Gefuel speaks plain HTTP and does not handle certificates. The proxy must pass the client's address in `X-Forwarded-For`;
Gefuel uses it for its limits on sign-in attempts and believes it only from the addresses in `TRUSTED_PROXIES`.

| Where the proxy runs | What to set |
|---|---|
| On the same host | Nothing: the app listens on `127.0.0.1:8080`. Another port: `GEFUEL_PORT` |
| In a container on the same host | Nothing in `.env`: connect the proxy's container to the network `gefuel_web`; the app is `app:8080` there |
| On another machine | `GEFUEL_BIND` to an address of this host on a private network, and `TRUSTED_PROXIES` to the proxy's address |

The default of `TRUSTED_PROXIES` is the subnet of the network `gefuel_web`, which fits the first two.

Caddy sets the header by itself:

```
gefuel.example.com {
	reverse_proxy 127.0.0.1:8080
}
```

nginx needs it spelled out:

```
location / {
	proxy_pass http://127.0.0.1:8080;
	proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
}
```

To check the way through the proxy: `curl https://gefuel.example.com/api/v1/health` answers `{"status":"ok"}`.

## On the phone

Open the address in the phone's browser and add it to the home screen (Safari: Share, "Add to Home Screen"; Chrome: menu,
"Install app" or "Add to Home screen"). Gefuel then opens like an app, also without a connection. This needs HTTPS.

## Your own changes to compose.yaml

Leave `compose.yaml` as it is, so you can replace it with the one of a newer release. Put changes, such as another network for
your proxy, into a file `compose.override.yaml` next to it, which Docker Compose reads by itself.

## Build the image yourself

From a clone of the repository:

```
docker build -f deploy/docker/Dockerfile -t gefuel:local .
```

Set `GEFUEL_IMAGE=gefuel:local` in `.env` and start it as above. If you change the code and others use it, see
[A modified version](Settings.md#a-modified-version).

## How the containers are secured

They run read-only, without capabilities, with memory and process limits, and the app not as root. The app's image has no shell. The
database is not published, and its network has no way out. The app stores nothing on disk but a generated `secret_key`.

## Remove it

`docker compose --profile backup down` stops and removes the containers; the three folders stay. Delete them only when you no
longer need the data.
