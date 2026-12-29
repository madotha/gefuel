"""Tells which fuel stations lie on a motorway: part of scripts/station-file.py, which describes the file.

A station is ON the motorway when it is within 400 m of a motorway, a slip road of one or a road with motorroad=yes, or in
a mapped service or rest area that is that near, and
  - the public road next to it belongs to a small network of roads (less than 10 km in all, without motorways, closed roads
    and what lies behind gates) that touches the motorway: one gets there from the motorway only. Or
  - it lies in a mapped service or rest area, and its service roads alone touch the motorway, though a lane for deliveries
    may lead out at the back. Not where the slip road ends at an ordinary road: truck stops at an exit are often mapped
    as service areas, too. With roads missing in the map the area is enough.
It is UNKNOWN when it is that near but no public road is within 150 m, or the small network next to it does not touch the
motorway (roads missing in the map), or it leaves the extract. All others are OFF.

A whole country's roads never get into Python: osmium cuts out those around the few stations near a motorway, first 1 km
around each, and only for networks that lead further 3 and 10 km. From there on a network is at least 10 km long.
"""

import json
import math
import subprocess

ON, OFF, UNKNOWN = "on", "off", ""

MOTOR = {"motorway", "motorway_link"}
NORMAL = {"trunk", "trunk_link", "primary", "primary_link", "secondary", "secondary_link", "tertiary", "tertiary_link",
          "unclassified", "residential", "living_street", "service", "road"}
CLOSED = {"private", "no", "delivery", "agricultural", "forestry", "emergency", "military"}
GATES = {"gate", "lift_gate", "swing_gate", "bollard", "block", "jersey_barrier", "chain", "sliding_gate", "barrier_board"}
NEAR_M = 400
ROAD_M = 150
SMALL_M = 10_000
ROUNDS_KM = (1, 3, 10)
# A cell of the grid is a hundredth of a degree each way.
CELL = 100
METRES = 111_200


def cell(lat, lon):
    return math.floor(lat * CELL), math.floor(lon * CELL)


def offset(lat, lon, at):
    """Metres north and east of `at`."""
    return (lat - at[0]) * METRES, (lon - at[1]) * METRES * math.cos(math.radians(at[0]))


def metres(a, b, at):
    """How far `at` is from the line between two points."""
    ay, ax = offset(*a, at)
    by, bx = offset(*b, at)
    dy, dx = by - ay, bx - ax
    square = dy * dy + dx * dx
    along = max(0.0, min(1.0, -(ay * dy + ax * dx) / square)) if square else 0.0
    return math.hypot(ay + along * dy, ax + along * dx)


class Grid:
    """The stations by cell, to find those next to a road without looking at all of them."""

    def __init__(self, stations, reach):
        self.reach = reach
        self.cells = {}
        for key, at in stations.items():
            self.cells.setdefault(cell(*at), []).append((key, at))

    def near(self, a, b):
        """(key, metres) of the stations within reach of the line."""
        up = self.reach / METRES
        side = up / max(0.1, math.cos(math.radians(max(abs(a[0]), abs(b[0])))))
        south, west = cell(min(a[0], b[0]) - up, min(a[1], b[1]) - side)
        north, east = cell(max(a[0], b[0]) + up, max(a[1], b[1]) + side)
        for row in range(south, north + 1):
            for column in range(west, east + 1):
                for key, at in self.cells.get((row, column), ()):
                    away = metres(a, b, at)
                    if away <= self.reach:
                        yield key, away


    def within(self, rings):
        """The keys of the stations in an area."""
        lons, lats = [x for x, _ in rings[0]], [y for _, y in rings[0]]
        (south, west), (north, east) = cell(min(lats), min(lons)), cell(max(lats), max(lons))
        cells = ((row, column) for row in range(south, north + 1) for column in range(west, east + 1))
        return {key for one in cells for key, at in self.cells.get(one, ())
                if min(lats) <= at[0] <= max(lats) and min(lons) <= at[1] <= max(lons) and inside(at, rings)}


class Outline:
    """The border of an extract (Geofabrik's .poly): behind it roads are missing."""

    def __init__(self, lines):
        # The edges by the rows of cells they pass through.
        self.rows, ring = {}, None
        for line in lines:
            parts = line.split()
            if len(parts) == 2 and ring is not None:
                ring.append((float(parts[1]), float(parts[0])))
            elif parts and parts[0] == "END":
                for a, b in zip(ring or [], (ring or [])[1:] + (ring or [])[:1]):
                    for row in range(math.floor(min(a[0], b[0]) * CELL), math.floor(max(a[0], b[0]) * CELL) + 1):
                        self.rows.setdefault(row, []).append((a, b))
                ring = None
            elif parts:
                ring = []
        if not self.rows:
            raise ValueError("an extract's outline without a line")

    def contains(self, lat, lon):
        within = False
        for (y1, x1), (y2, x2) in self.rows.get(math.floor(lat * CELL), ()):
            if (y1 > lat) != (y2 > lat) and lon < (x2 - x1) * (lat - y1) / (y2 - y1) + x1:
                within = not within
        return within


def closed(tags):
    for key in ("motorcar", "motor_vehicle", "vehicle", "access"):
        if key in tags:
            return tags[key] in CLOSED
    return False


def is_gate(tags):
    return (tags.get("barrier") in GATES and tags.get("access") not in ("yes", "permissive", "customers")
            and tags.get("motor_vehicle") != "yes")


def opl(lines):
    """("n" or "w", ID, tags, points) from osmium's text format; a point of a way is (node, lat, lon), None where the
    extract lacks the node."""
    for line in lines:
        kind, number, tags, points, lat, lon = line[0], 0, {}, [], None, None
        if kind not in "nw":
            continue
        for field in line.split():
            first, rest = field[0], field[1:]
            if first == kind and not number:
                number = int(rest)
            elif first == "T" and rest:
                tags = dict(tag.split("=", 1) for tag in rest.split(","))
            elif first == "x" and rest:
                lon = float(rest)
            elif first == "y" and rest:
                lat = float(rest)
            elif first == "N" and rest:
                for point in rest.split(","):
                    node, _, place = point[1:].partition("x")
                    x, _, y = place.partition("y")
                    points.append((int(node), float(y), float(x)) if x and y else (int(node), None, None))
        yield kind, number, tags, points if kind == "w" else (lat, lon)


class Networks:
    """The small networks of the roads around the stations: roads that share a point are one."""

    def __init__(self, stations, known, kinds=NORMAL):
        self.grid = Grid(stations, ROAD_M)
        self.kinds = kinds
        # Whether all roads at a point (lat, lon) are there.
        self.known = known
        self.gates, self.motor, self.first = set(), set(), {}
        # The points of roads of other kinds: where a slip road ends at one, one has left the motorway.
        self.others = set()
        self.parent, self.length, self.open = [], [], []
        self.touching = None
        self.next = {}

    def root(self, road):
        while self.parent[road] != road:
            self.parent[road] = road = self.parent[self.parent[road]]
        return road

    def add(self, kind, number, tags, points):
        if kind == "n":
            if is_gate(tags):
                self.gates.add(number)
            return
        highway = tags.get("highway")
        if highway in MOTOR or (tags.get("motorroad") == "yes" and highway in NORMAL):
            self.motor.update(node for node, _, _ in points)
        elif highway in NORMAL - self.kinds:
            self.others.update(node for node, _, _ in points)
        elif highway in self.kinds and not closed(tags) and tags.get("area") != "yes":
            part = []
            for point in points:
                # A road ends at a gate, and goes on behind it as another one.
                if point[0] in self.gates:
                    self.road(part)
                    part = []
                else:
                    part.append(point)
            self.road(part)

    def road(self, points):
        if len(points) < 2:
            return
        road = len(self.parent)
        self.parent.append(road)
        self.length.append(0.0)
        self.open.append(False)
        last = None
        for node, lat, lon in points:
            other = self.first.setdefault(node, road)
            if other != road:
                a, b = self.root(other), self.root(road)
                if a != b:
                    self.parent[b] = a
                    self.length[a] += self.length[b]
                    self.open[a] |= self.open[b]
            at = self.root(road)
            if lat is None or not self.known(lat, lon):
                self.open[at] = True
            if lat is not None and last is not None:
                self.length[at] += math.hypot(*offset(lat, lon, last))
                for key, away in self.grid.near(last, (lat, lon)):
                    if key not in self.next or away < self.next[key][0]:
                        self.next[key] = (away, road)
            last = None if lat is None else (lat, lon)

    def mark(self, key):
        """The station's mark; None when its network leads out of what was looked at."""
        if key not in self.next:
            return UNKNOWN
        road = self.root(self.next[key][1])
        if self.length[road] >= SMALL_M:
            return OFF
        if self.open[road]:
            return None
        if self.touching is None:
            self.touching = {self.root(self.first[node]) for node in self.motor - self.others if node in self.first}
        return ON if road in self.touching else UNKNOWN


def decide(whole, direct, area):
    """The mark from that of all roads and that of the service roads alone; None: look further. `area`: in a mapped one."""
    if not area or whole in (ON, None):
        return whole
    if whole == UNKNOWN:
        return ON
    return None if direct is None else ON if direct == ON else OFF


def inside(at, rings):
    """In the area; what lies in a hole of it is not."""
    lat, lon = at
    hit = False
    for ring in rings:
        for (x1, y1), (x2, y2) in zip(ring, ring[1:]):
            if (y1 > lat) != (y2 > lat) and lon < (x2 - x1) * (lat - y1) / (y2 - y1) + x1:
                hit = not hit
    return hit


def border(rings):
    """Points on the edges of an area, at most 50 m apart: near enough to tell what is within 400 m of it."""
    for ring in rings:
        for (x1, y1), (x2, y2) in zip(ring, ring[1:]):
            steps = math.ceil(math.hypot(*offset(y2, x2, (y1, x1))) / 50) or 1
            for step in range(steps):
                yield y1 + (y2 - y1) * step / steps, x1 + (x2 - x1) * step / steps


def better(old, new):
    """Which of two extracts' results for a station counts: that which knows more, and as much given, a decision."""
    return new if new[0] > old[0] or (new[0] == old[0] and old[1] == UNKNOWN) else old


def region(cells):
    """The cells as one GeoJSON area for osmium, those side by side in a row as one box. No two lie on each other: a
    point in two would count as outside."""
    boxes = []
    for row, column in sorted(cells):
        if boxes and boxes[-1][0] == row and boxes[-1][2] == column:
            boxes[-1][2] = column + 1
        else:
            boxes.append([row, column, column + 1])
    def corner(row, column):
        return [column / CELL, row / CELL]
    return {"type": "Feature", "properties": {}, "geometry": {"type": "MultiPolygon", "coordinates": [
        [[corner(row, west), corner(row, east), corner(row + 1, east), corner(row + 1, west), corner(row, west)]]
        for row, west, east in boxes]}}


def around(at, km):
    up = km * 1000 / METRES
    side = up / max(0.1, math.cos(math.radians(at[0])))
    south, west = cell(at[0] - up, at[1] - side)
    north, east = cell(at[0] + up, at[1] + side)
    return {(row, column) for row in range(south, north + 1) for column in range(west, east + 1)}


def run(*command):
    subprocess.run(command, check=True, stdout=subprocess.DEVNULL)


def features(path):
    """The objects of a file from osmium's export, which writes one empty line where there are none."""
    with open(path, encoding="utf-8") as file:
        for line in file:
            if line.strip():
                yield json.loads(line)


def ways(source, folder):
    """The objects of a file, the ways with their points' places."""
    placed = f"{folder}/placed.osm.pbf"
    # Without the option a road that leaves the extract would end everything.
    run("osmium", "add-locations-to-ways", "--ignore-missing-nodes", "--overwrite", "-o", placed, source)
    with subprocess.Popen(["osmium", "cat", "-f", "opl,add_metadata=false,locations_on_ways=true", "-o", "-", placed],
                          stdout=subprocess.PIPE, text=True, encoding="utf-8") as process:
        yield from opl(process.stdout)
    if process.returncode:
        raise subprocess.CalledProcessError(process.returncode, "osmium cat")


def marks(pbf, outline, folder, stations):
    """{ID: (how much this extract knows, mark)} for the stations, {ID: (lat, lon)}. A station at a border is in two
    extracts, and the higher number counts: 0 there is no motorway near it in this one, 1 there is one, but the roads
    lead out of the extract, 2 decided."""
    result = dict.fromkeys(stations, (0, OFF))
    roads, motorways, areas = (f"{folder}/{name}" for name in ("roads.osm.pbf", "motorways.osm.pbf", "areas.geojsonseq"))
    run("osmium", "tags-filter", "--overwrite", "-o", roads, pbf, "n/barrier=" + ",".join(sorted(GATES)),
        "w/highway=" + ",".join(sorted(MOTOR | NORMAL)), "wr/highway=services,rest_area")

    run("osmium", "tags-filter", "--overwrite", "-o", motorways, roads, "wr/highway=services,rest_area")
    run("osmium", "export", "--overwrite", "-f", "geojsonseq", "-x", "print_record_separator=false",
        "--geometry-types=polygon", "-o", areas, motorways)
    # The areas with a station in them: {number of the area: its stations}, and the points on their borders.
    everywhere, filled, borders = Grid(stations, 0), {}, {}
    for feature in features(areas):
        # Roads through it that form a ring come along.
        if feature["properties"].get("highway") not in ("services", "rest_area"):
            continue
        shape = feature["geometry"]
        for rings in shape["coordinates"] if shape["type"] == "MultiPolygon" else [shape["coordinates"]]:
            found = everywhere.within(rings)
            if found:
                filled[len(filled)] = found
                borders.update(((len(filled) - 1, n), at) for n, at in enumerate(border(rings)))

    run("osmium", "tags-filter", "--overwrite", "-o", motorways, roads, "w/highway=" + ",".join(sorted(MOTOR)), "w/motorroad=yes")
    grid, area_grid, near = Grid(stations, NEAR_M), Grid(borders, NEAR_M), set()
    for kind, _, tags, points in ways(motorways, folder):
        if kind == "w" and tags.get("highway") in MOTOR | NORMAL:
            for (_, *a), (_, *b) in zip(points, points[1:]):
                if a[0] is not None and b[0] is not None:
                    near.update(key for key, _ in grid.near(a, b))
                    for area in {area for (area, _), _ in area_grid.near(a, b)}:
                        near |= filled[area]
    left, in_area = {key: stations[key] for key in near}, set().union(*filled.values())

    for km in ROUNDS_KM:
        if not left:
            break
        cells = set().union(*(around(at, km) for at in left.values()))
        with open(f"{folder}/region.geojson", "w", encoding="utf-8") as file:
            json.dump(region(cells), file)
        run("osmium", "extract", "--overwrite", "--strategy=complete_ways", "-p", f"{folder}/region.geojson",
            "-o", motorways, roads)
        def known(lat, lon):
            return cell(lat, lon) in cells and outline.contains(lat, lon)

        networks = Networks(left, known)
        service = Networks({key: at for key, at in left.items() if key in in_area}, known, {"service"})
        for one in ways(motorways, folder):
            networks.add(*one)
            service.add(*one)
        for key in list(left):
            mark = decide(networks.mark(key), service.mark(key), key in in_area)
            if mark is not None:
                result[key] = (2, mark)
                del left[key]
    result.update(dict.fromkeys(left, (1, UNKNOWN)))
    return result
