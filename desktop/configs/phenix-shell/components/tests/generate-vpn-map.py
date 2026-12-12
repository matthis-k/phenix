#!/usr/bin/env python3
"""Convert Natural Earth v5.1.2 ne_50m_admin_0_countries.geojson into offline map data."""
import argparse
import json
from pathlib import Path


def distance2(p, start, end):
    dx, dy = end[0] - start[0], end[1] - start[1]
    scale = dx * dx + dy * dy
    t = min(1, max(0, ((p[0] - start[0]) * dx + (p[1] - start[1]) * dy) / scale)) if scale else 0
    return (p[0] - start[0] - t * dx) ** 2 + (p[1] - start[1] - t * dy) ** 2


def simplify(points, tolerance2=0.16 ** 2):
    if len(points) < 3:
        return points
    index = max(range(1, len(points) - 1), key=lambda i: distance2(points[i], points[0], points[-1]))
    if distance2(points[index], points[0], points[-1]) <= tolerance2:
        return [points[0], points[-1]]
    return simplify(points[:index + 1], tolerance2)[:-1] + simplify(points[index:], tolerance2)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("geojson", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    output = []
    for feature in json.loads(args.geojson.read_text())["features"]:
        props, geometry = feature["properties"], feature["geometry"]
        if not geometry or props["ADMIN"] == "Antarctica":
            continue
        polygons = [geometry["coordinates"]] if geometry["type"] == "Polygon" else geometry["coordinates"]
        rings = []
        for polygon in polygons:
            points = simplify(polygon[0][:-1])
            if len(points) >= 3:
                rings.append([round(axis, 2) for pt in points for axis in pt])
        names = sorted({props[key] for key in ("ADMIN", "NAME", "NAME_EN", "NAME_LONG", "FORMAL_EN") if props.get(key)})
        output.append([props["ISO_A2_EH"], names,
                       round(props["LABEL_X"], 2), round(props["LABEL_Y"], 2), rings])
    with args.output.open("w") as stream:
        stream.write(".pragma library\n\n// Natural Earth 1:50m data, public domain. See generate-vpn-map.py.\n"
                     "// https://github.com/nvkelso/natural-earth-vector/tree/v5.1.2\nvar countries = [\n")
        stream.write(",\n".join("    " + json.dumps(item, separators=(",", ":"), ensure_ascii=False) for item in output))
        stream.write("\n];\n")


if __name__ == "__main__":
    main()
