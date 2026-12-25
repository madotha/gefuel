#!/usr/bin/env python3
"""Makes the file with the fuel stations and place names that the image contains.

    scripts/station-file.py <output.tsv.gz>                        all of Europe
    scripts/station-file.py <output.tsv.gz> switzerland austria    only these

Fetches Geofabrik's country extracts of OpenStreetMap one after the other (each is deleted
before the next one, so the disk never holds more than the largest, about 5 GB), keeps fuel stations and place names,
and writes one compressed text file. Any failure ends it without a file: never half of Europe.
Needs osmium (Debian: osmium-tool), curl and Python 3; run by .github/workflows/stations.yml.
STATIONS_PBF_DIR: a folder with <country>.osm.pbf files that are used instead and kept.

The file, UTF-8, columns separated by tabs, empty for unknown, coordinates in millionths of a degree:

    gefuel-stations  1  <date of the oldest extract>  <number of stations>  <number of places>  <licence>
    S  <OSM ID>  <name>  <brand>  <street and number>  <postcode>  <town>  <place nearby>  <country>  <lat>  <lon>
    P  <OSM ID>  <kind>  <name>  <other names, separated by |>  <country>  <lat>  <lon>  <population>

"Place nearby" stands only where OSM has no town. Kinds: 1 city, 2 town, 3 village.
backend/crates/gefuel/src/station_file.rs reads it.

The result is a database made from OpenStreetMap, (c) OpenStreetMap contributors, and stays
under the Open Database License 1.0: https://opendatacommons.org/licenses/odbl/1-0/
"""

import gzip
import json
import math
import os
import subprocess
import sys
import tempfile
from pathlib import Path

SOURCE = "https://download.geofabrik.de"
LICENCE = "(c) OpenStreetMap contributors, ODbL 1.0, https://www.openstreetmap.org/copyright"
# Russia is left out: its extract is not split into a European part.
EUROPE = {
    "albania": "AL", "andorra": "AD", "austria": "AT", "azores": "PT", "belarus": "BY",
    "belgium": "BE", "bosnia-herzegovina": "BA", "bulgaria": "BG", "canary-islands": "ES",
    "croatia": "HR", "cyprus": "CY", "czech-republic": "CZ", "denmark": "DK", "estonia": "EE",
    "faroe-islands": "FO", "finland": "FI", "france": "FR", "georgia": "GE", "germany": "DE",
    "greece": "GR", "guernsey-jersey": "GG", "hungary": "HU", "iceland": "IS",
    # Before Ireland's extract, which holds Northern Ireland again: the first one counts.
    "united-kingdom": "GB", "ireland-and-northern-ireland": "IE", "isle-of-man": "IM", "italy": "IT",
    "kosovo": "XK", "latvia": "LV", "liechtenstein": "LI", "lithuania": "LT", "luxembourg": "LU",
    "macedonia": "MK", "malta": "MT", "moldova": "MD", "monaco": "MC", "montenegro": "ME",
    "netherlands": "NL", "norway": "NO", "poland": "PL", "portugal": "PT", "romania": "RO",
    "serbia": "RS", "slovakia": "SK", "slovenia": "SI", "spain": "ES", "sweden": "SE",
    "switzerland": "CH", "turkey": "TR", "ukraine": "UA",
}
KINDS = {"city": 1, "town": 2, "village": 3}
OTHER_NAMES = ("name:de", "name:en", "name:fr", "name:it", "int_name", "alt_name")
# A station without a town gets the nearest place within this distance.
NEARBY_KM = 15


def run(*command):
    return subprocess.run(command, check=True, stdout=subprocess.PIPE, text=True).stdout


def clean(text, longest=100):
    """One line without tabs, not longer than a station's name in the app."""
    return " ".join((text or "").split())[:longest].strip()


def osm_id(text):
    """Osmium's ID as OSM writes it; areas (a...) are ways or relations."""
    number = int(text[1:])
    if text[0] == "a":
        return f"relation/{number // 2}" if number % 2 else f"way/{number // 2}"
    return {"n": "node", "w": "way", "r": "relation"}[text[0]] + f"/{number}"


def middle(coordinates):
    """The middle of the box around a point, line or area, as (lat, lon)."""
    flat = []

    def walk(part):
        if isinstance(part[0], (int, float)):
            flat.append(part)
        else:
            for inner in part:
                walk(inner)

    walk(coordinates)
    lons, lats = [p[0] for p in flat], [p[1] for p in flat]
    return (min(lats) + max(lats)) / 2, (min(lons) + max(lons)) / 2


class Places:
    """Finds the nearest place through a grid of tenths of a degree."""

    def __init__(self):
        self.grid = {}

    def add(self, name, lat, lon):
        self.grid.setdefault((math.floor(lat * 10), math.floor(lon * 10)), []).append((lat, lon, name))

    def nearest(self, lat, lon):
        narrow = math.cos(math.radians(lat))
        row, column = math.floor(lat * 10), math.floor(lon * 10)
        wide = math.ceil(NEARBY_KM / (11.1 * max(narrow, 0.1)))
        best = (NEARBY_KM / 111.2, "")
        for r in range(row - 2, row + 3):
            for c in range(column - wide, column + wide + 1):
                for plat, plon, name in self.grid.get((r, c), ()):
                    away = math.hypot(plat - lat, (plon - lon) * narrow)
                    if away < best[0]:
                        best = (away, name)
        return best[1]


def objects(pbf, folder, *filters):
    """(OSM ID, tags, lat, lon) of what the filters keep."""
    kept, lines = f"{folder}/kept.osm.pbf", f"{folder}/kept.geojsonseq"
    run("osmium", "tags-filter", "--overwrite", "-o", kept, pbf, *filters)
    run("osmium", "export", "--overwrite", "-f", "geojsonseq", "-x", "print_record_separator=false",
        "-u", "type_id", "-o", lines, kept)
    with open(lines, encoding="utf-8") as file:
        for line in file:
            feature = json.loads(line)
            yield osm_id(feature["id"]), feature["properties"], *middle(feature["geometry"]["coordinates"])


def country(extract, code, folder, stations, places):
    """Adds one country's stations and places, and returns the date of its data."""
    saved = os.environ.get("STATIONS_PBF_DIR")
    pbf = f"{saved or folder}/{extract}.osm.pbf"
    if not saved:
        parent = "africa" if extract == "canary-islands" else "europe"
        # The source refuses a connection now and then: tried again for about four minutes, with longer and longer pauses.
        run("curl", "--fail", "--silent", "--show-error", "--location", "--connect-timeout", "30",
            "--retry", "8", "--retry-all-errors",
            "--user-agent", "gefuel-stations", "--output", pbf, f"{SOURCE}/{parent}/{extract}-latest.osm.pbf")
    date = run("osmium", "fileinfo", "-g", "header.option.osmosis_replication_timestamp", pbf).strip()[:10]
    if len(date) != 10:
        sys.exit(f"{extract}: the extract does not tell its date")

    near = Places()
    for key, tags, lat, lon in objects(pbf, folder, "n/place=city,town,village"):
        name = clean(tags.get("name"))
        if not key.startswith("node/") or not name or tags.get("place") not in KINDS:
            continue
        near.add(name, lat, lon)
        others = []
        for tag in OTHER_NAMES:
            for other in (tags.get(tag) or "").split(";"):
                other = clean(other.replace("|", " "))
                if other and other != name and other not in others:
                    others.append(other)
        population = "".join(c for c in tags.get("population", "") if c.isdigit())[:9]
        places.setdefault(key, (str(KINDS[tags["place"]]), name, "|".join(others[:6]), code,
                                str(round(lat * 1e6)), str(round(lon * 1e6)), population))
    count = 0
    for key, tags, lat, lon in objects(pbf, folder, "nwr/amenity=fuel"):
        # Nodes of an area come along without the tag.
        # A closed way comes twice, as a line and as an area.
        if key in stations or tags.get("amenity") != "fuel" or tags.get("access") in ("private", "no"):
            continue
        count += 1
        brand = clean(tags.get("brand"))
        name = clean(tags.get("name")) or brand or clean(tags.get("operator"))
        street = clean(f'{tags.get("addr:street", "")} {tags.get("addr:housenumber", "")}')
        town = clean(tags.get("addr:city"))
        stations[key] = (name, "" if brand == name else brand,
                                  street if tags.get("addr:street") else "", clean(tags.get("addr:postcode"), 20), town,
                                  "" if town else near.nearest(lat, lon), code,
                                  str(round(lat * 1e6)), str(round(lon * 1e6)))
    print(f"{extract}: {count} stations, data of {date}", file=sys.stderr, flush=True)
    if not saved:
        os.unlink(pbf)
    return date


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    target = Path(sys.argv[1])
    wanted = sys.argv[2:] or list(EUROPE)
    stations, places, dates = {}, {}, []
    with tempfile.TemporaryDirectory(dir=target.parent) as folder:
        for extract in wanted:
            dates.append(country(extract, EUROPE[extract], folder, stations, places))
        written = Path(folder) / "stations"
        # Without a time in it, the same data gives the same bytes.
        with open(written, "wb") as raw, gzip.GzipFile("", "wb", 9, raw, mtime=0) as file:
            def line(*columns):
                file.write(("\t".join(columns) + "\n").encode())

            line("gefuel-stations", "1", min(dates), str(len(stations)), str(len(places)), LICENCE)
            for key, columns in stations.items():
                line("S", key, *columns)
            for key, columns in places.items():
                line("P", key, *columns)
        os.replace(written, target)
    print(f"{len(stations)} stations, {len(places)} places, {target.stat().st_size} bytes", file=sys.stderr)


if __name__ == "__main__":
    main()
