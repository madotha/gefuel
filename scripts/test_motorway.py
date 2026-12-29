#!/usr/bin/env python3
"""Tests of scripts/motorway.py: scripts/test_motorway.py. stations.yml runs them before the download. The last one needs
osmium and is left out where there is none, but never on GitHub."""

import os
import shutil
import tempfile
import unittest
from pathlib import Path

import motorway
from motorway import OFF, ON, UNKNOWN

HERE = (47.0, 8.0)
METRE = 1 / motorway.METRES


def north(metres, east=0):
    return HERE[0] + metres * METRE, HERE[1] + east * METRE / 0.682


def way(tags, *points):
    return "w", 1, tags, [(node, *north(*place)) for node, place in points]


def mark(*objects, known=lambda lat, lon: True, kinds=motorway.NORMAL):
    networks = motorway.Networks({"node/1": HERE}, known, kinds)
    for one in objects:
        networks.add(*one)
    return networks.mark("node/1")


SERVICE = {"highway": "service"}
MOTORWAY = way({"highway": "motorway"}, (100, (-900, 200)), (1, (300, 200)), (101, (900, 200)))
FORECOURT = way(SERVICE, (1, (300, 200)), (2, (0, 10)), (3, (-300, 200)))
VILLAGE = way({"highway": "residential"}, (4, (0, 600)), (5, (0, 12_000)))


class Networks(unittest.TestCase):
    def test_reached_from_the_motorway_only(self):
        self.assertEqual(mark(MOTORWAY, FORECOURT), ON)
        slip = way({"highway": "motorway_link"}, (100, (0, 300)), (1, (300, 200)))
        self.assertEqual(mark(slip, FORECOURT), ON)
        expressway = way({"highway": "trunk", "motorroad": "yes"}, (100, (0, 300)), (1, (300, 200)))
        self.assertEqual(mark(expressway, FORECOURT), ON)

    def test_reached_from_other_roads_too(self):
        lane = way(SERVICE, (2, (0, 10)), (4, (0, 600)))
        self.assertEqual(mark(MOTORWAY, FORECOURT, lane, VILLAGE), OFF)
        # Not by a road that is closed, or behind a gate.
        self.assertEqual(mark(MOTORWAY, FORECOURT, way({**SERVICE, "access": "private"}, *[(2, (0, 10)), (4, (0, 600))]),
                              VILLAGE), ON)
        gate = ("n", 6, {"barrier": "gate"}, HERE)
        gated = way(SERVICE, (2, (0, 10)), (6, (0, 100)), (7, (0, 200)), (4, (0, 600)))
        self.assertEqual(mark(gate, MOTORWAY, FORECOURT, gated, VILLAGE), ON)
        opened = ("n", 6, {"barrier": "gate", "access": "yes"}, HERE)
        self.assertEqual(mark(opened, MOTORWAY, FORECOURT, gated, VILLAGE), OFF)

    def test_in_a_service_area(self):
        lane = way(SERVICE, (2, (0, 10)), (4, (0, 600)))

        def both(*objects):
            return [mark(*objects, kinds=kinds) for kinds in (motorway.NORMAL, {"service"})]
        # A lane at the back leads to the village.
        self.assertEqual(motorway.decide(*both(MOTORWAY, FORECOURT, lane, VILLAGE), True), ON)
        # A truck stop: the slip road ends at an ordinary one.
        exit_road = way({"highway": "secondary"}, (1, (300, 200)), (3, (-300, 200)), (4, (0, 600)))
        yard = way(SERVICE, (2, (0, 10)), (3, (-300, 200)))
        self.assertEqual(motorway.decide(*both(MOTORWAY, exit_road, yard, VILLAGE), True), OFF)
        self.assertEqual(motorway.decide(*both(MOTORWAY), True), ON)
        self.assertEqual(motorway.decide(UNKNOWN, ON, False), UNKNOWN)
        self.assertIsNone(motorway.decide(OFF, None, True))
        self.assertIsNone(motorway.decide(None, ON, True))

    def test_unknown(self):
        self.assertEqual(mark(MOTORWAY), UNKNOWN)
        self.assertEqual(mark(MOTORWAY, way(SERVICE, (2, (0, 10)), (3, (300, 10)))), UNKNOWN)

    def test_a_network_that_leads_further_is_not_small(self):
        near = motorway.cell(*HERE)
        self.assertIsNone(mark(MOTORWAY, FORECOURT, known=lambda *at: motorway.cell(*at) == near))
        # Unless it is long enough already.
        self.assertEqual(mark(way(SERVICE, (2, (0, 10)), (3, (0, 11_000))), known=lambda *at: False), OFF)
        cut = ("w", 1, SERVICE, [(2, *north(0, 10)), (3, None, None)])
        self.assertIsNone(mark(MOTORWAY, FORECOURT, cut))


class Shapes(unittest.TestCase):
    def test_the_nearest_station(self):
        grid = motorway.Grid({"near": HERE, "far": north(0, 500)}, 400)
        self.assertEqual([key for key, _ in grid.near(north(-5000, -399), north(5000, -399))], ["near"])
        self.assertEqual([key for key, _ in grid.near(north(-5000, -401), north(5000, -401))], [])

    def test_an_area_with_a_hole(self):
        def box(size):
            return [[8 - size, 47 - size], [8 + size, 47 - size], [8 + size, 47 + size], [8 - size, 47 + size],
                    [8 - size, 47 - size]]
        self.assertTrue(motorway.inside(HERE, [box(0.01)]))
        self.assertFalse(motorway.inside(HERE, [box(0.01), box(0.005)]))
        self.assertFalse(motorway.inside((47.02, 8.0), [box(0.01)]))

    def test_the_outline(self):
        outline = motorway.Outline("none\n1\n   8.0E+00  47.0\n 9.0 47.0\n 9.0 48.0\n 8.0 48.0\nEND\nEND\n".splitlines())
        self.assertTrue(outline.contains(47.5, 8.5))
        self.assertFalse(outline.contains(47.5, 7.5))
        self.assertFalse(outline.contains(46.99, 8.5))
        with self.assertRaises(ValueError):
            motorway.Outline(["none", "END"])

    def test_cells_side_by_side_are_one_box(self):
        boxes = motorway.region({(1, 1), (1, 2), (1, 4), (2, 1)})["geometry"]["coordinates"]
        self.assertEqual([(box[0][0][0], box[0][1][0]) for box in boxes], [(0.01, 0.03), (0.04, 0.05), (0.01, 0.02)])

    def test_the_text_format(self):
        lines = ["n5 Tbarrier=gate x8.1 y47.1\n", "w7 Thighway=service,name=A%20%B Nn1x8y47,n2xy,n3\n", "r9 T M\n"]
        self.assertEqual(list(motorway.opl(lines)), [
            ("n", 5, {"barrier": "gate"}, (47.1, 8.1)),
            ("w", 7, {"highway": "service", "name": "A%20%B"}, [(1, 47.0, 8.0), (2, None, None), (3, None, None)])])


    def test_the_stations_in_an_area(self):
        grid = motorway.Grid({"in": HERE, "beside": (47.0, 8.02), "far": (48.0, 8.0)}, 0)
        ring = [[7.99, 46.99], [8.01, 46.99], [8.01, 47.01], [7.99, 47.01], [7.99, 46.99]]
        self.assertEqual(grid.within([ring]), {"in"})
        points = list(motorway.border([ring]))
        gaps = [motorway.offset(*b, a) for a, b in zip(points, points[1:])]
        self.assertLessEqual(max(motorway.math.hypot(*gap) for gap in gaps), 50.01)

    def test_two_extracts(self):
        for old, new, wanted in [
            ((0, OFF), (2, ON), ON), ((2, ON), (0, OFF), ON), ((1, UNKNOWN), (2, OFF), OFF), ((0, OFF), (1, UNKNOWN), UNKNOWN),
            ((2, UNKNOWN), (2, ON), ON), ((2, ON), (2, UNKNOWN), ON), ((2, UNKNOWN), (2, OFF), OFF), ((2, ON), (2, OFF), ON),
        ]:
            self.assertEqual(motorway.better(old, new)[1], wanted, (old, new))


@unittest.skipUnless(shutil.which("osmium") or os.environ.get("CI"), "no osmium here")
class WithOsmium(unittest.TestCase):
    def test_an_invented_extract(self):
        data = Path(__file__).parent.parent / "testdata/stations"
        stations, folder = {}, tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        with open(data / "motorway.osm", encoding="utf-8") as lines:
            for line in lines:
                if 'k="amenity" v="fuel"' in line:
                    part = line.split('"')
                    stations[part[part.index('/><tag k=') + 3]] = (float(part[5]), float(part[7]))
        with open(data / "motorway.poly", encoding="utf-8") as lines:
            outline = motorway.Outline(lines)
        found = motorway.marks(data / "motorway.osm", outline, folder.name, stations)
        self.assertEqual(found, {
            "On the motorway": (2, ON), "In the village": (2, OFF), "Deep in the area": (2, ON), "Truck stop": (2, OFF),
            "Road cut off": (1, UNKNOWN), "Far away": (0, OFF)})

    def test_an_extract_without_motorways_and_areas(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        extract = Path(folder.name) / "island.osm"
        extract.write_text('<osm version="0.6"><node id="1" version="1" lat="49.45" lon="-2.55"/></osm>', encoding="utf-8")
        found = motorway.marks(extract, None, folder.name, {"Harbour": (49.45, -2.55)})
        self.assertEqual(found, {"Harbour": (0, OFF)})


if __name__ == "__main__":
    unittest.main()
