#!/usr/bin/env python3
"""Makes backend/crates/gefuel/src/map-countries.tsv: which map tiles belong to a country.

    curl -o countries.geojson \
      https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/ne_10m_admin_0_countries.geojson
    scripts/map-countries.py countries.geojson > backend/crates/gefuel/src/map-countries.tsv

The outlines are Natural Earth's (public domain). Only needed again for more countries or
other borders; the file is committed, and the app itself knows no geometry.

One line per country: code, size of its map in MB, and the ranges of its tiles at zoom 12, with
one tile (about 7 km) beyond the border. The size is kept from the file that is there; a test in
map_download.rs measures it (how_large_the_maps_are). A tile is its place on the curve of
PMTiles (Hilbert), on which the four tiles below tile n are 4n to 4n+3, so the ranges hold for
every zoom. Written as differences in base 36: the gap since the last range, a dot, the length
less one ("a" is "a.0").
"""

import json
import math
import sys
from pathlib import Path

ZOOM = 12
SIDE = 1 << ZOOM
# Europe with the Canaries, Madeira and the Azores, but without France's or the Netherlands'
# parts overseas and without Svalbard.
WEST, SOUTH, EAST, NORTH = -32.0, 27.0, 47.0, 72.0
CODES = """AD AL AT AX BA BE BG BY CH CY CZ DE DK EE ES FI FO FR GB GE GG GI GR HR HU IE IM IS IT JE
LI LT LU LV MC MD ME MK MT NL NO PL PT RO RS SE SI SK SM TR UA VA XK""".split()
OUT = Path(__file__).parent.parent / "backend/crates/gefuel/src/map-countries.tsv"


def tile(lon, lat):
    y = math.log(math.tan(math.pi / 4 + math.radians(lat) / 2))
    return (lon + 180) / 360 * SIDE, (1 - y / math.pi) / 2 * SIDE


def hilbert(x, y):
    """The same as `hilbert` in backend/crates/gefuel/src/pmtiles.rs."""
    d, s = 0, SIDE >> 1
    while s:
        rx, ry = int(x & s > 0), int(y & s > 0)
        d += s * s * ((3 * rx) ^ ry)
        if ry == 0:
            if rx == 1:
                x, y = s - 1 - (x & (s - 1)), s - 1 - (y & (s - 1))
            x, y = y, x
        s >>= 1
    return d


def cover(polygon):
    """The tiles a polygon touches: its border, and what lies inside."""
    found = set()
    rows = {}
    for ring in polygon:
        points = [tile(lon, lat) for lon, lat in ring]
        for (x0, y0), (x1, y1) in zip(points, points[1:]):
            # Steps shorter than a tile; the strip around the border hides the corners this cuts.
            steps = int(max(abs(x1 - x0), abs(y1 - y0)) * 8) + 1
            for i in range(steps + 1):
                found.add((int(x0 + (x1 - x0) * i / steps), int(y0 + (y1 - y0) * i / steps)))
            low, high = sorted((y0, y1))
            for row in range(math.ceil(low - 0.5), math.ceil(high - 0.5)):
                rows.setdefault(row, []).append(x0 + (x1 - x0) * (row + 0.5 - y0) / (y1 - y0))
    for row, crossings in rows.items():
        crossings.sort()
        for start, end in zip(crossings[::2], crossings[1::2]):
            found.update((x, row) for x in range(int(start), int(end) + 1))
    return found


def base36(n):
    digits = ""
    while True:
        n, rest = divmod(n, 36)
        digits = "0123456789abcdefghijklmnopqrstuvwxyz"[rest] + digits
        if n == 0:
            return digits


def ranges(tiles):
    ids = sorted(hilbert(x, y) for x, y in tiles)
    text, last, i = [], 0, 0
    while i < len(ids):
        end = i
        while end + 1 < len(ids) and ids[end + 1] == ids[end] + 1:
            end += 1
        length = ids[end] - ids[i]
        text.append(base36(ids[i] - last) + ("." + base36(length) if length else ""))
        last, i = ids[end], end + 1
    return " ".join(text)


def main():
    sizes = {}
    if OUT.exists():
        for line in OUT.read_text().splitlines():
            if not line.startswith("#"):
                code, size, _ = line.split("\t")
                sizes[code] = size
    outlines = {}
    for feature in json.load(open(sys.argv[1]))["features"]:
        shape = feature["geometry"]
        polygons = [shape["coordinates"]] if shape["type"] == "Polygon" else shape["coordinates"]
        inside = [
            p for p in polygons
            if all(WEST < lon < EAST and SOUTH < lat < NORTH for lon, lat in p[0])
        ]
        # Some codes have several shapes (France: Clipperton).
        outlines.setdefault(feature["properties"]["ISO_A2_EH"], []).extend(inside)
    print("# Made by scripts/map-countries.py from Natural Earth (public domain). Do not edit.")
    for code in CODES:
        tiles = set()
        for polygon in outlines.get(code, []):
            tiles |= cover(polygon)
        tiles = {(x + a, y + b) for x, y in tiles for a in (-1, 0, 1) for b in (-1, 0, 1)}
        if not tiles:
            sys.exit(f"no outline for {code}")
        print(code, sizes.get(code, "0"), ranges(tiles), sep="\t")


if __name__ == "__main__":
    main()
