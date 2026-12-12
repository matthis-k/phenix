#!/usr/bin/env python3
"""Generate the offline VPN city gazetteer from Natural Earth v5.1.2 populated places.

Source: https://github.com/nvkelso/natural-earth-vector/blob/v5.1.2/geojson/ne_10m_populated_places.geojson
Natural Earth data is public domain. The VPN client, not this file, determines availability.
"""
import argparse
from collections import defaultdict
import json
from pathlib import Path
import re
import unicodedata


def key(value):
    text = unicodedata.normalize("NFD", value.lower())
    return re.sub(r"[\u0300-\u036f\s_.'’\-]+", "", text)


def city_points(features):
    candidates = defaultdict(lambda: defaultdict(set))
    for feature in features:
        props = feature["properties"]
        code = props["ISO_A2"]
        if not re.fullmatch(r"[A-Z]{2}", code or ""):
            continue
        coords = tuple(round(axis, 4) for axis in feature["geometry"]["coordinates"][:2])
        for field in ("NAME", "NAMEASCII", "NAME_EN", "NAMEALT", "NAMEPAR", "NAME_DE"):
            for name in re.split(r"[/;|]", props.get(field) or ""):
                if alias := key(name):
                    candidates[code][alias].add(coords)
    # Do not place a pin when the provider's country/name cannot distinguish two cities.
    return {
        code: {name: next(iter(points)) for name, points in aliases.items() if len(points) == 1}
        for code, aliases in candidates.items()
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("geojson", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    places = city_points(json.loads(args.geojson.read_text())["features"])
    lines = [".pragma library", "", "// Generated from Natural Earth v5.1.2 (public domain).",
             "// See components/tests/generate-vpn-city-points.py.", "var places = {"]
    for code, aliases in sorted(places.items()):
        entries = json.dumps(aliases, ensure_ascii=False, sort_keys=True, separators=(",", ":"))
        lines.append(f'    "{code}":{entries},')
    args.output.write_text("\n".join(lines + ["}", ""]), encoding="utf-8")


if __name__ == "__main__":
    main()
