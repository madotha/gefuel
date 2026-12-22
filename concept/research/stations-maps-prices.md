# Gefuel: stations, maps, fuel prices (research, 2026-12)

Items marked **UNVERIFIED** could not be confirmed from an official page.

## 1. Station data (OSM `amenity=fuel`)

**Overpass public instances**
- The main instance (overpass-api.de, FOSSGIS) is "for the OSM community only". Using it in websites/apps that only consume OSM data is "strongly discouraged"; commercial use is mostly against policy. https://wiki.openstreetmap.org/wiki/Overpass_API
- Guideline: under ~10,000 requests and ~1 GB per day. Slots, HTTP 429 when throttled, default 180 s / 512 MiB per query. https://dev.overpass-api.de/overpass-doc/en/preface/commons.html
- Other public instances have their own terms. Some have no limits (VK Maps, NextGIS with API key, Private.coffee). Overpass.ch has a free tier of 10k requests per month and 30 per minute. Dresel allows 4 parallel queries per IP. https://wiki.openstreetmap.org/wiki/Overpass_API
- A self-hosted install should not depend on the main instance. Make the endpoint configurable and send a descriptive User-Agent (an inference from the "community only" wording, not an explicit rule).

**Nominatim (osm.org public service)** https://operations.osmfoundation.org/policies/nominatim/
- Maximum 1 request per second per app, summed over all users. A User-Agent or Referer that identifies the app is required. Attribution is required.
- No autocomplete and no systematic or grid reverse queries. Apps must be switchable off at OSMF's request. The policy recommends caching and a proxy.
- Fine for occasional user-triggered lookups. Not needed for the MVP, because station names come from OSM tags.

**Downloaded extract (best fit)**
- Geofabrik `switzerland-latest.osm.pbf` is 528 MB (as of 2026-12-19), ODbL, updated daily. Usernames and changeset IDs are removed. https://download.geofabrik.de/europe/switzerland.html
- Practical approach: filter once with `osmium tags-filter ... nwr/amenity=fuel` into a small file (a few thousand objects, roughly 1 MB, my estimate) and load it into SQLite/Postgres. Refresh weekly or monthly. The app then does a nearest-station query locally, with no third-party request at lookup time.
- For EU countries, take one Geofabrik extract per country (opt-in per instance; "Europe" is too large to download for this).
- Alternative: query Overpass from the **server** only, with caching per tile or grid cell. Avoid per-user queries to the public instance.

**ODbL consequences** (https://osmfoundation.org/wiki/Licence/Attribution_Guidelines)
- Attribution to "OpenStreetMap", naming the ODbL and linking openstreetmap.org/copyright, is required wherever OSM-derived data or maps are shown publicly.
- Share-alike applies to a *Derivative Database* made from substantial extracts. The station table is such a database, and the licence page says "substantial" is not defined there. The conservative approach is to treat the table as ODbL: keep the OSM attribution and licence in the app's about page and README. Do not relicense it. This matters only if the database is published or redistributed. A private instance using it internally has no share-alike duty (inference from ODbL; get legal advice if redistributing).
- The user's own fuel logs are not a derivative database. They merely reference a station ID or name. Store the OSM ID (`node/123`) plus a copy of the name.
- Keep the code (e.g. AGPL/MIT) separate from the ODbL data. Ship the extract as a build step or download, and do not commit it to the repo.

## 2. Maps

**OSM standard tiles** (`tile.openstreetmap.org`) https://operations.osmfoundation.org/policies/tiles/
- Allowed for normal interactive viewing. Required: attribution on the map, a distinct User-Agent (browsers send the Referer, which is required for web), caching headers honoured. No bulk download, pre-seeding or offline areas. Best-effort, with no SLA, and OSMF may block access.
- A small pin map in a self-hosted PWA is technically within "interactive viewing". But every user's browser then talks to OSM, which leaks IP and viewed area, and the app's policy forbids that. A caching proxy is allowed if it identifies itself and honours caching rules. It still must not pre-seed. Not recommended as the default for many installs.

**Other free providers**
- Only mentioned in the OSM policy as "OSM-derived hosted providers, commercial providers". I did not verify any free tier's terms (UNVERIFIED), and all of them leak requests to a third party. Skip them.
- swisstopo basemap vector tiles are open data (OGD since 2021-03-01, source must be credited), but an opendata.swiss listing adds a commercial-use permission note, which conflicts with the OGD page. Switzerland-only, so it does not cover abroad. https://www.swisstopo.admin.ch/ogd-conditions , https://ckan.opendata.swiss/dataset/af6a0397-6080-4a68-a725-2342222ee2c2 , https://opendata.swiss/en/dataset/vektorielle-kartenbasis-vector-tileset/resource/534c6987-51dd-4e20-9fda-3790d1f64d6b

**Self-hosted vector tiles (recommended)**
- Protomaps basemap in a single PMTiles file, ODbL Produced Work, OSM attribution required. The planet is ~120 GB (z0-15). Use `pmtiles extract --bbox=... --maxzoom=N` for regions, and each extra zoom level roughly doubles the size. Daily builds at https://maps.protomaps.com/builds . https://docs.protomaps.com/basemaps/downloads
- Switzerland-size and Europe-size numbers were not found in the docs (UNVERIFIED). Rough guess: a CH extract capped at z~12-14 is probably tens to a few hundred MB. Measure when building.
- The app serves the file from its own backend with HTTP Range requests (plain static file serving with Range support). MapLibre GL JS loads it via the `pmtiles` protocol plugin. No third-party request.
- Licences: MapLibre GL JS is BSD-3-Clause https://github.com/maplibre/maplibre-gl-js/blob/main/LICENSE.txt ; Leaflet is BSD-2-Clause https://github.com/Leaflet/Leaflet/blob/main/LICENSE . Both are fine for an open-source app. MapLibre needs WebGL and is heavier. Leaflet is lighter but is raster-oriented. Leaflet can use PMTiles only with a plugin (UNVERIFIED), so pair MapLibre with PMTiles.
- Fonts and sprites for the style must also be self-hosted (the Protomaps styles package supports this).
- Option: raster tiles pre-rendered from PMTiles, if WebGL is a concern. Probably unnecessary.

**Recommendation:** one optional "map pack" (CH PMTiles, z0-12 or so) that the admin downloads or builds via a setup script, served by the app itself. Without a pack, show lat/lon, a "name + coordinates" text and a link-out, plus a pin picker with no basemap.

## 3. Fuel prices

| Country | Source | Terms | Notes |
|---|---|---|---|
| DE | Tankerkönig (MTS-K) https://creativecommons.tankerkoenig.de/ | Free API key per user/instance, CC BY 4.0 with attribution. Radius max 25 km. Requests on demand only, no bulk or schedule for apps. Don't publish keys. Industry (oil companies/stations) banned. | Best option. Instance admin puts the key in `.env`. Query from the server, cache for a few minutes. |
| AT | E-Control Spritpreisrechner, HTTP API at `api.e-control.at/sprit/1.0` | No official doc or terms found (UNVERIFIED). The API is known only from community projects. Legal basis is the Preistransparenzverordnung. https://www.usp.gv.at/themen/brancheninformationen/handel/spritpreisrechner.html | Low priority. Needs a terms check with E-Control before building. |
| FR | prix-carburants open data (DGCCRF) https://www.data.gouv.fr/datasets/6407d088d4e23dc662022e2c | Licence Ouverte 2.0, no key. Updated every 10 min. CSV 18.7 MB / JSON 28 MB / GeoJSON / ZIP 3.2 MB. | Easy: the server downloads the file and filters locally. |
| IT | MIMIT Osservaprezzi https://www.mimit.gov.it/it/open-data/elenco-dataset/carburanti-prezzi-praticati-e-anagrafica-degli-impianti | IODL 2.0, CSV, daily. Separator changed on 2026-02-10. Station master data and prices are separate files. | Doable. Parse carefully. |
| CH | **None official.** | The Energy Dashboard only has an index (CPI-based, base Dec 2020), not station prices https://dashboardenergia.admin.ch/preise/treibstoff , https://opendata.swiss/en/dataset/energiedashboard-ch-energiepreise/resource/6ad04e2a-e582-4dc0-b72e-8f71d60b5feb . No public live feed. Practical sources are apps (TCS, comparis) https://travelinformation.eu/switzerland/fuel-prices/ . Paid aggregators exist (TankBillig databroker, TomTom), with low CH coverage and sales-gated access. | Treat as "no free source". Prices in CH come from the user's own logs only. |

**TCS fuel price radar (Switzerland, checked 2026-12-22)**
- Prices come from registered users; no API, data licence or partner programme found.
- The radar's own terms (February 2024) do not mention automated reading or reuse. The general terms of www.tcs.ch allow use "ausschliesslich zu privaten Zwecken"; any other copying needs prior written consent. https://benzin.tcs.ch/downloads/Nutzungsbedingungen_TCS%20Benzinpreis-Radar_2024_02.pdf , https://www.tcs.ch/de/benutzungsbedingungen.php
- Reporting a price needs a personal TCS account and being within about 200 m of the station; accounts can be blocked for misuse. So no automatic reports from another app.
- Way forward, if ever: ask the TCS (www.tcs.ch/kontakt). Until then only a link to the radar.

Never scrape apps whose terms forbid it. Only the 4 official feeds above are in scope.

## 4. Recommendation

- **MVP (M1):** station is a free-text name plus optional lat/lon (browser geolocation "use my position" button, or typing). Optional pin on a map, with no basemap if no pack is installed. No external requests. Store `station_name`, `lat`, `lon`, nullable `osm_id`.
- **Later (M2): nearest station.** Admin enables the "stations" module and imports an OSM extract (`osmium tags-filter` of Geofabrik CH, plus optional other countries) into a local table. Server endpoint `/stations/nearby?lat&lon` (nearest by haversine or R-tree). Add OSM attribution in the UI footer and about page, plus a licence note in the README. Add MapLibre + PMTiles map pack served by the app. Statistics "cheapest/most expensive station" use only logged prices.
- **Later (M3): current prices.** Provider plugins (DE Tankerkönig, FR open data, IT MIMIT, AT only after the terms check), all server-side with caching, off by default. Switzerland: log-derived only.
- **Configurable (in `.env` or the admin UI):**
  - `STATIONS_PROVIDER` = none | local-osm | overpass (with `OVERPASS_URL`)
  - OSM extract paths or countries
  - `MAP_PMTILES_PATH` or URL, and a `MAP_ENABLED` flag
  - `TANKERKOENIG_API_KEY`, provider enable flags per country, cache TTL
  - a User-Agent / contact string (e.g. `GEFUEL_CONTACT`) for outgoing requests
- Everything server-side, with no browser-to-third-party calls (this keeps the CSP simple: `connect-src 'self'`).
