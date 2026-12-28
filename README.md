<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/logo-dark.svg">
  <img src="docs/logo-light.svg" alt="Gefuel logo" width="96" height="96">
</picture>

# Gefuel

**Your fuel log, quick at the pump: what your vehicle really costs, on your own server.**

[![Checks](https://img.shields.io/github/actions/workflow/status/madotha/gefuel/checks.yml?branch=main&label=checks)](https://github.com/madotha/gefuel/actions/workflows/checks.yml) [![Docker image](https://img.shields.io/badge/docker-amd64%20%7C%20arm64-2496ED?logo=docker&logoColor=white)](deploy/compose.yaml) [![Rust](https://img.shields.io/badge/rust-axum-CE422B?logo=rust&logoColor=white)](backend) [![SvelteKit](https://img.shields.io/badge/sveltekit-PWA-FF3E00?logo=svelte&logoColor=white)](frontend) [![License](https://img.shields.io/github/license/madotha/gefuel)](LICENSE)

[Quick start](#quick-start) · [Documentation](docs/wiki/Home.md) · [Concept](concept/README.md) · [Changelog](CHANGELOG.md) · [Development](#development)

</div>

Gefuel is a self-hosted, phone-first app for logging fuel stops and keeping an eye on what a vehicle really costs: fuel
prices, consumption and other vehicle expenses. Logging a stop at the pump takes seconds; the statistics are there when
you sit down for them. In German and English.

> 🚧 **Early stage:** Gefuel is in daily use, but before version 1.0 things may still change. Read the
> [changelog](CHANGELOG.md) before an update.

<div align="center">

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/overview-dark.jpg"><img src="docs/screenshots/overview-light.jpg" alt="Overview on the phone: the last fuel stop, average consumption, cost per 100 km and the pump price" width="24%"></picture>
<picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/fuel-stop-dark.jpg"><img src="docs/screenshots/fuel-stop-light.jpg" alt="Logging a fuel stop: litres, price paid and odometer on one screen" width="24%"></picture>
<picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/history-dark.jpg"><img src="docs/screenshots/history-light.jpg" alt="History by month with price, litres and consumption of each fuel stop" width="24%"></picture>
<picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/statistics-dark.jpg"><img src="docs/screenshots/statistics-light.jpg" alt="Statistics per year: kilometres, consumption, cost, litres and number of fuel stops" width="24%"></picture>

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/desktop-dark.jpg"><img src="docs/screenshots/desktop-light.jpg" alt="History on the desktop as a table with search, years and selection" width="98%"></picture>

<sub>Invented data. The app is available in English and German.</sub>

</div>

## Features

Planned for version 1.0; what is already built is marked ✅.

- ✅ **Your own server:** two containers (app and PostgreSQL), read-only and without capabilities, for amd64 and arm64.
- ✅ **Sign-in done properly:** passwords (Argon2id), optional codes from an authenticator app with recovery codes,
  rate limits, a setup wizard on the first start.
- ✅ **A stop in seconds:** litres, price and odometer on one phone screen, with coupons and other currencies.
- ✅ **Numbers you can trust:** exact decimals everywhere; consumption only between two full tanks.
- ✅ **All costs of a vehicle:** service, insurance, tyres, tolls and more beside the fuel, per month and year and per kilometre.
- **Statistics:** kilometres, consumption and cost per year and month are there ✅; prices over time follow.
- ✅ **Shared vehicles:** log stops together, invited by link or picked from the list of users.
- ✅ **Find fuel nearby:** fuel stations from OpenStreetMap in a list and on a map, which can come from your own server.
- ✅ **Dates and contracts:** inspection, service, insurance: Gefuel reminds you in the app, by push message, mail, Telegram or Discord.
- ✅ **Sold or scrapped:** archive a vehicle; everything about it stays readable.
- ✅ **Single sign-on:** OpenID Connect (Pocket ID, Authelia, Authentik, Keycloak …).
- ✅ **On your phone:** installs as an app on the home screen, light and dark.
- ✅ **On your desk:** the history as a table with search, several stops changed at once, everything by keyboard.
- ✅ **Bring your history:** import a spreadsheet (CSV, Excel, LibreOffice), check it before anything is stored, and undo it if you change your mind.
- ✅ **No reception at the pump:** stops are saved on the phone and synced later, never twice.
- **Dashboards:** a read-only API for tiles such as Homepage (days since the last stop, price, litres).
- ✅ **Export:** a vehicle's stops and costs as CSV for a spreadsheet, and all your data as a JSON backup.
- **Import:** from Fuelio, Spritmonitor, LubeLogger and Fuelly, and from Gefuel's own backup.

What Gefuel is meant to become, and why, is written down in [concept/](concept/README.md).

## Quick start

All you need is Docker with Compose, on amd64 or arm64, and one file:

```
mkdir gefuel && cd gefuel
curl -fsSLO https://github.com/madotha/gefuel/releases/latest/download/compose.yaml
docker compose up -d
docker compose logs app | grep "GEFUEL FIRST RUN"     # the password of the first admin
```

Open <http://localhost:8080> and sign in as `admin` with that password. The database password and `SECRET_KEY` are generated at
the first start; everything the install keeps is in folders next to `compose.yaml`.

**On a server?** Without settings, signing in works only at exactly `http://localhost:8080`, not at the server's name or IP address. To try it at a
private IP address, put these two lines with the server's own address into a file `.env` next to `compose.yaml` and run `docker compose up -d` again:

```
PUBLIC_URL=http://192.168.1.20:8080
GEFUEL_BIND=192.168.1.20
```

That is for trying it at home: nothing is encrypted, and there is no offline use, location or push. [What else to know](docs/wiki/Installation.md#try-it-at-an-ip-address-without-https).

- **Full setup:** for phones and everyday use Gefuel runs behind your reverse proxy with HTTPS and a few settings in `.env`:
  [Installation](docs/wiki/Installation.md), [Settings](docs/wiki/Settings.md), or
  [with an AI agent](docs/wiki/Set-Up-with-an-AI-Agent.md).
- **Backups:** a nightly dump is one option away; keep it together with the folder `secrets/`: [Backups](docs/wiki/Backups.md).
- **Updates:** `docker compose pull && docker compose up -d`, and there is a way back: [Updates](docs/wiki/Updates.md).

## Documentation

The pages in [docs/wiki](docs/wiki/Home.md) are also the [wiki](https://github.com/madotha/gefuel/wiki) on GitHub, which describes the
newest release. The [user guide](docs/wiki/User-Guide.md) explains the app itself. For whoever runs it there are also
[single sign-on](docs/wiki/Single-Sign-On.md), [users and administration](docs/wiki/Users-and-Administration.md),
[exchange rates](docs/wiki/Exchange-Rates.md), [deleted entries](docs/wiki/Deleted-Entries.md) and
[troubleshooting](docs/wiki/Troubleshooting.md).

## Security

Every API call needs a sign-in, apart from a short, fixed list (sign-in, single sign-on, opening an invitation, the instance's name,
the API document, health check); a test makes sure no new route slips through. Gefuel sends strict security headers
(a Content Security Policy without inline scripts), checks the origin of every change, and limits sign-in attempts per
network and per account. Codes from an authenticator app are encrypted with `SECRET_KEY`; passwords and recovery codes
are stored only as hashes. Run it behind a reverse proxy with HTTPS and keep `.env` and `secrets/` private. The details are in
[concept/security-and-privacy.md](concept/security-and-privacy.md) and [concept/architecture.md](concept/architecture.md).

## Development

The only prerequisite is Docker with Compose; Rust and Node.js run in containers.

```
./dev help    # lists all commands
./dev check   # fast: formatting, linters, type checks, repo checks
./dev test    # backend and frontend tests
./dev ci      # the gate before every merge into main
```

Everything else, including the checks on GitHub and how a release is made, is in [Development](docs/wiki/Development.md).

## License

The code is licensed under the [GNU Affero General Public License v3.0 or later](LICENSE). If you run a modified
version for others over a network, you must offer them its source code ([how](docs/wiki/Settings.md#a-modified-version)). The name "Gefuel" and its logo are not
covered by the license; see [NOTICE](NOTICE).
