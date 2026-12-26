#!/usr/bin/env python3
"""Makes a sea area for the simulator out of OpenStreetMap data.

usage: extract_area.py --fetch <folder>
       extract_area.py <that folder> <output.txt> <output.heights>

Needs numpy. The result is under the Open Database License, like its source.
"""

import json
import math
import pathlib
import subprocess
import sys

import numpy

SERVER = "https://overpass-api.de/api/interpreter"
SOUTH, WEST, NORTH, EAST = 50.55, 0.85, 51.45, 2.45
BOX = f"({SOUTH},{WEST},{NORTH},{EAST})"
QUERIES = {
    "coast": f'way["natural"="coastline"]{BOX};out geom;',
    "walls": f'way["man_made"~"^(breakwater|pier)$"]{BOX};out geom;',
    "marks": f'node["seamark:type"~"^(buoy_|light)"]{BOX};out;',
    "lanes": f'way["seamark:type"~"^separation_"]{BOX};out geom;',
    "heights": f'node["ele"]{BOX};out;',
    "cliffs": f'way["natural"="cliff"]{BOX};out geom;',
}
# Origin of the plane used to simplify the lines, in the middle of the strait.
LAT, LON = 51.0, 1.55
TOLERANCE = 15.0
# Shorter walls and islands do not matter from a ship.
SHORTEST_WALL = 250.0
SMALLEST_ISLAND = 300.0
# Distance between two heights of the land, in metres.
STEP = 400.0
# Rough heights where the map has few: mostly the English side.
HEIGHTS = """
50.915,0.970,4 50.930,0.900,3 50.985,0.950,3 51.010,0.900,3 51.030,0.990,3
51.050,1.010,8 51.070,1.030,95 51.069,1.080,25 51.090,1.080,120 51.077,1.170,35
51.083,1.195,45 51.098,1.215,150 51.106,1.250,125 51.105,1.283,85 51.115,1.300,60
51.122,1.313,8 51.129,1.322,105 51.133,1.345,100 51.140,1.370,95 51.150,1.385,85
51.165,1.395,65 51.185,1.402,25 51.200,1.400,6 51.225,1.400,3 51.270,1.370,2
51.300,1.340,3 51.325,1.400,20 51.333,1.420,30 51.360,1.442,32 51.375,1.445,35
51.385,1.400,18 51.388,1.370,15 51.378,1.290,14 51.375,1.200,12 51.370,1.130,22
51.360,1.040,10 51.340,0.900,20 51.280,1.080,20 51.290,1.200,25 51.275,1.270,15
51.200,1.300,70 51.160,1.250,125 51.180,1.150,125 51.150,1.050,150 51.230,1.000,100
51.120,0.950,70 51.250,0.900,140 51.100,0.880,40 51.340,1.250,2 51.350,1.330,35
50.9247,1.7087,134 50.9150,1.6900,90 50.8695,1.5840,45 50.8870,1.6600,6
50.9450,1.7450,40 50.9500,1.8500,4 50.9600,1.9000,4 51.0300,2.3700,4 50.8300,1.5870,40 50.6985,1.5625,60 50.6600,1.5750,40
"""


def fetch(folder):
    folder.mkdir(parents=True, exist_ok=True)
    for name, query in QUERIES.items():
        command = ["curl", "--silent", "--show-error", "--fail", "--max-time", "100"]
        command += ["--user-agent", "simulator-data/1.0"]
        command += ["--data-urlencode", f"data=[out:json][timeout:90];{query}"]
        command += ["--output", str(folder / f"{name}.json")]
        subprocess.run([*command, SERVER], check=True)


def load(folder, name):
    return json.loads((folder / f"{name}.json").read_text())["elements"]


def plane(point):
    lat, lon = point
    k = 60 * 1852
    return (lon - LON) * k * math.cos(math.radians(LAT)), (lat - LAT) * k


def line(way):
    return [(p["lat"], p["lon"]) for p in way["geometry"]]


def length(points):
    flat = [plane(p) for p in points]
    return sum(math.dist(a, b) for a, b in zip(flat, flat[1:]))


def simplify(points):
    """Douglas and Peucker: drops the points that change nothing."""
    if len(points) < 3:
        return points
    if points[0] == points[-1]:
        # A closed line has no ends: cut it at its farthest point.
        start = plane(points[0])
        far = max(range(len(points)), key=lambda i: math.dist(start, plane(points[i])))
        return simplify(points[: far + 1])[:-1] + simplify(points[far:])
    flat = [plane(p) for p in points]
    keep = {0, len(points) - 1}
    todo = [(0, len(points) - 1)]
    while todo:
        first, last = todo.pop()
        (ax, ay), (bx, by) = flat[first], flat[last]
        dx, dy = bx - ax, by - ay
        size = math.hypot(dx, dy) or 1e-9
        worst, at = 0.0, None
        for i in range(first + 1, last):
            off = abs(dx * (flat[i][1] - ay) - dy * (flat[i][0] - ax)) / size
            if off > worst:
                worst, at = off, i
        if worst > TOLERANCE:
            keep.add(at)
            todo += [(first, at), (at, last)]
    return [points[i] for i in sorted(keep)]


def join(ways):
    """Puts end to end the pieces that follow each other."""
    starts = {way[0]: way for way in ways if way[0] != way[-1]}
    ends = {way[-1] for way in starts.values()}
    chains = [way for way in ways if way[0] == way[-1]]
    heads = [start for start in starts if start not in ends]
    while starts:
        point = heads.pop() if heads else next(iter(starts))
        chain = starts.pop(point, None)
        if chain is None:
            continue
        chain = list(chain)
        while chain[-1] in starts:
            chain += starts.pop(chain[-1])[1:]
        chains.append(chain)
    return chains


def inside(point):
    lat, lon = point
    return SOUTH <= lat <= NORTH and WEST <= lon <= EAST


def border(a, b):
    """Where a line from inside the area to outside crosses its limits."""
    for _ in range(50):
        middle = ((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)
        a, b = (middle, b) if inside(middle) else (a, middle)
    # Exactly on the limit, so that it can be told apart from the shore.
    lat = min((SOUTH, NORTH), key=lambda v: abs(v - a[0]))
    lon = min((WEST, EAST), key=lambda v: abs(v - a[1]))
    return (lat, a[1]) if abs(lat - a[0]) < abs(lon - a[1]) else (a[0], lon)


def cut(chain):
    """Pieces of a line inside the area."""
    pieces, piece = [], []
    for before, point in zip([None, *chain], chain):
        if before and inside(before) != inside(point):
            ends = (before, point) if inside(before) else (point, before)
            piece.append(border(*ends))
        if inside(point):
            piece.append(point)
        elif piece:
            pieces.append(piece)
            piece = []
    return pieces + ([piece] if piece else [])


CORNERS = [(SOUTH, WEST), (SOUTH, EAST), (NORTH, EAST), (NORTH, WEST)]


def around(point):
    """Place along the limits, anticlockwise from the south-west corner."""
    lat, lon = point
    across, up = (lon - WEST) / (EAST - WEST), (lat - SOUTH) / (NORTH - SOUTH)
    if lat == SOUTH:
        return across
    if lon == EAST:
        return 1 + up
    if lat == NORTH:
        return 3 - across
    return 4 - up


def close(pieces):
    """Outlines of the land, which lies to the left of the coastline."""
    outlines = []
    pieces = list(pieces)
    while pieces:
        outline = pieces.pop()
        while True:
            end = around(outline[-1])
            ahead = lambda piece: (around(piece[0]) - end) % 4
            following = min([outline, *pieces], key=ahead)
            corners = sorted(CORNERS, key=lambda c: (around(c) - end) % 4)
            outline += [c for c in corners if (around(c) - end) % 4 < ahead(following)]
            if following is outline:
                break
            pieces.remove(following)
            outline += following
        outlines.append(outline)
    return outlines


def heights(folder, outlines):
    """Height of the land in metres on a grid, from the south-west corner."""
    points = [
        tuple(map(float, text.split(","))) for text in HEIGHTS.split()
    ]
    for node in load(folder, "heights"):
        try:
            height = float(node["tags"]["ele"].replace(",", ".").split()[0])
        except (ValueError, IndexError):
            continue
        # In the flat country behind Calais, high spots are steeples.
        is_plain = node["lat"] > 50.88 and node["lon"] > 1.79
        if -2 < height < (12 if is_plain else 260):
            points.append((node["lat"], node["lon"], max(height, 2.0)))
    spots = numpy.array([(*plane((lat, lon)), h) for lat, lon, h in points])

    # Points every 100 m along the shore, and whether a cliff stands there.
    shore = []
    for outline in outlines:
        for a, b in zip(outline, outline[1:]):
            if a[0] in (SOUTH, NORTH) and a[0] == b[0] or a[1] in (WEST, EAST) and a[1] == b[1]:
                continue
            a, b = numpy.array(plane(a)), numpy.array(plane(b))
            count = int(numpy.hypot(*(b - a)) / 100) + 1
            shore += [a + (b - a) * i / count for i in range(count)]
    shore = numpy.array(shore)
    edges = numpy.array([plane(p) for way in load(folder, "cliffs") for p in line(way)])
    is_cliff = numpy.array([numpy.hypot(*(edges - p).T).min() < 250 for p in shore])

    (west, south), (east, north) = plane((SOUTH, WEST)), plane((NORTH, EAST))
    columns, rows = int((east - west) / STEP) + 2, int((north - south) / STEP) + 2
    grid = numpy.zeros((rows, columns), numpy.uint8)
    for row in range(rows):
        at = numpy.stack(
            [west + numpy.arange(columns) * STEP, numpy.full(columns, south + row * STEP)], 1
        )
        square = ((at[:, None] - spots[None, :, :2]) ** 2).sum(2) + 150.0**2
        near = numpy.argpartition(square, 12, 1)[:, :12]
        weight = 1 / numpy.take_along_axis(square, near, 1)
        height = (weight * spots[near, 2]).sum(1) / weight.sum(1)
        square = ((at[:, None] - shore[None]) ** 2).sum(2) + 100.0**2
        near = numpy.argpartition(square, 8, 1)[:, :8]
        weight = 1 / numpy.take_along_axis(square, near, 1)
        cliff = (weight * is_cliff[near]).sum(1) / weight.sum(1)
        away = numpy.sqrt(square.min(1))
        slope = 3 + numpy.minimum(away / 2500, 1) * (numpy.maximum(height, 3) - 3)
        grid[row] = numpy.clip(cliff * height + (1 - cliff) * numpy.minimum(slope, height), 2, 255)
    return grid


def written(points):
    return " ".join(f"{lat:.5f},{lon:.5f}" for lat, lon in points)


def mark(node):
    """Kind, light, letter of the racon and name of a buoy or lighthouse."""
    tags = {k.removeprefix("seamark:"): v for k, v in node["tags"].items()}
    kind = tags.get("type", "")
    detail = {
        "buoy_lateral": tags.get("buoy_lateral:category"),
        "buoy_cardinal": tags.get("buoy_cardinal:category"),
        "buoy_special_purpose": "special",
        "buoy_safe_water": "safe",
        "buoy_isolated_danger": "danger",
        "light_float": "vessel",
        "light_vessel": "vessel",
        "light_major": "lighthouse",
        "light_minor": "pole",
    }.get(kind)
    prefix = "light:" if "light:character" in tags else "light:1:"
    light = {
        key: tags.get(prefix + key)
        for key in ("character", "group", "period", "colour", "range", "height")
    }
    # Preferred channels are marked like the side they keep to.
    detail = {
        "preferred_channel_port": "port",
        "preferred_channel_starboard": "starboard",
    }.get(detail, detail)
    if detail is None or (detail in ("lighthouse", "pole") and not light["character"]):
        return None
    if detail == "pole" and float(light["range"] or 0) < 5:
        return None
    fields = [f"{node['lat']:.5f},{node['lon']:.5f}", detail]
    fields += [(light[key] or "-").split(";")[0].replace(" ", "") for key in light]
    fields.append(tags.get("radar_transponder:group") or "-")
    name = tags.get("name") or node["tags"].get("name") or "-"
    return " ".join(fields + [name.replace("\n", " ")])


def main():
    if sys.argv[1] == "--fetch":
        fetch(pathlib.Path(sys.argv[2]))
        return
    folder, output, relief = map(pathlib.Path, sys.argv[1:4])
    chains = [simplify(chain) for chain in join([line(way) for way in load(folder, "coast")])]
    islands = [c for c in chains if c[0] == c[-1] and length(c) > SMALLEST_ISLAND]
    pieces = [piece for c in chains if c[0] != c[-1] for piece in cut(c)]
    outlines = close(pieces) + [c[:-1] for c in islands if all(map(inside, c))]
    grid = heights(folder, outlines)
    relief.write_bytes(grid.tobytes())

    out = [
        "# Dover Strait: land, walls of the harbours, marks and traffic lanes.",
        "# (c) OpenStreetMap contributors, Open Database License 1.0.",
        "# Made by scripts/extract_area.py; positions are latitude,longitude.",
        f"limits {written([(SOUTH, WEST), (NORTH, EAST)])}",
        f"origin {LAT:.5f},{LON:.5f}",
        f"relief {STEP:.0f} {grid.shape[1]} {grid.shape[0]}",
    ]
    out += [f"land {written(outline)}" for outline in outlines]
    for way in load(folder, "walls"):
        points = line(way)
        if all(map(inside, points)) and length(points) > SHORTEST_WALL:
            out.append(f"wall {written(simplify(points))}")
    for way in load(folder, "lanes"):
        kind = way["tags"]["seamark:type"].removeprefix("separation_")
        if kind in ("zone", "line", "boundary", "lane"):
            out.append(f"{kind} {written(line(way))}")
    out += sorted(f"mark {text}" for text in map(mark, load(folder, "marks")) if text)
    output.write_text("\n".join(out) + "\n")


main()
