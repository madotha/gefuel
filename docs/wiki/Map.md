# Fuel stations and the map

Gefuel knows the fuel stations and place names of Europe from [OpenStreetMap](https://www.openstreetmap.org/copyright)
(© OpenStreetMap contributors, Open Database License). They come with the image and are loaded into the database at the first
start of a new version, which takes about a minute in the background. Searching them asks nobody outside your server.

The picture behind the stations is optional. An admin chooses it in the setup, or in the administration under "Map":

| Choice | What it shows | Who learns what |
|---|---|---|
| None (default) | The stations as a list | Nobody |
| Own map | Maps of the countries you fetch onto your server | Protomaps' server sees your server's address and the country, once per download. Nothing about users |
| OpenStreetMap, live | The usual OpenStreetMap picture of the whole world | Every user's browser asks `tile.openstreetmap.org`, which learns the user's IP address, the area they look at and your instance's address |

For the live picture OpenStreetMap's [tile usage policy](https://operations.osmfoundation.org/policies/tiles/) applies. It may
refuse an instance that causes a lot of traffic.

`MAP_PICTURE` in `.env` (`none`, `own`, `osm`) fixes the choice; the app then only shows it.

The app reloads once after switching to or from the live picture. Everybody else gets it with the next start of the app, or is told to reload.
What users see is described in the [user guide](User-Guide.md#a-station-on-the-map), also the page for
[finding a station](User-Guide.md#find-a-fuel-station), which an admin switches on under "Features".

## Own map

Maps are fetched per country in the administration, from Liechtenstein (8 MB) to France and Germany (about 1.4 GB). Roads and
places are drawn up to a zoom at which streets can be recognised; closer views enlarge them.

- They lie in the folder `maps/` next to `compose.yaml` (or `MAP_PATH`), one file per country, e.g. `CH.pmtiles`. They need no
  backup: fetch them again.
- 500 MB of the disk always stay free. A download that does not fit is refused before it writes anything.
- Fetch a country again to renew it, once or twice a year is enough. The old map is used until the new one is complete.
- A download that is broken off, also by a restart, leaves nothing behind. Start it again.
- Without internet: put a file into the folder by hand and open the administration. Any vector map in the format PMTiles with the
  scheme of Protomaps' basemap (version 4) works, named after a country in capitals. For a country outside Europe, for example:
  `pmtiles extract https://build.protomaps.com/YYYYMMDD.pmtiles US.pmtiles --bbox=... --maxzoom=13`
  ([the tool](https://docs.protomaps.com/pmtiles/cli)).

### An install from before 0.8.0

Take the new `compose.yaml`, or add to the service `app` the volume `./maps:/maps` and the environment `MAP_DIR: /maps`, and give the
folder to the app: `mkdir maps && sudo chown 65532:65532 maps`. Without it everything else works, and the administration says that
no folder is available.

Take the new line with `pg_dump` in the service `backup` over too: it leaves the stations out of the dumps, which the app
loads again from its image. Without it every dump is some megabytes larger.

### The source

`MAP_SOURCE` is the address the maps are cut out from, by default the daily builds of [Protomaps](https://protomaps.com). They keep
each build for about a week, may change the addresses, and discourage linking to them; Gefuel copies a part once and never reads from
there afterwards. If the address stops working, name another one here: `{date}` in it stands for the day of a build.

## Behind a reverse proxy

Gefuel does not log which tiles are asked for, because they tell roughly where someone looks. The access log of your proxy may:
leave out paths that begin with `/api/v1/map/`.

The page for finding stations asks for an area around the user, rounded to about 1 km, and for the words that were searched. The app does not log them either; your
proxy may: leave out the query of `/api/v1/vehicles/*/map-stations`, too.
