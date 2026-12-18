#!/usr/bin/env python3
"""Check reachable toolbar hit areas against Android's current system-bar geometry."""
from pathlib import Path
import re
import sys
import xml.etree.ElementTree as ET


def bounds(nodes, name):
    for node in nodes:
        if name in (node.get("content-desc"), node.get("text")):
            rect = tuple(map(int, re.findall(r"-?\d+", node.get("bounds", ""))))
            if len(rect) == 4 and rect[2] > rect[0] and rect[3] > rect[1]:
                return rect
    raise ValueError(f"Missing accessible {name}")


def system_bars(dump):
    bars = set()
    seen = False
    for line in dump.splitlines():
        if not re.search(r"\b(?:type|mType)=(?:navigationBars|statusBars)\b", line):
            continue
        frame = re.search(r"\b(?:frame|mFrame)=\[(-?\d+),(-?\d+)\]\[(-?\d+),(-?\d+)\]", line)
        visibility = re.search(r"\b(?:visible|mVisible)=(true|false)\b", line)
        if frame and visibility:
            seen = True
            if visibility[1] == "true":
                bars.add(tuple(map(int, frame.groups())))
    if not seen:
        raise ValueError("No readable navigation/status bar insets in WindowManager output")
    return bars


def main():
    nodes = list(ET.parse(sys.argv[1]).iter("node"))
    bars = system_bars(Path(sys.argv[2]).read_text())
    for name in ("Undo", "Redo"):
        x, y, right, bottom = bounds(nodes, name)
        assert right-x >= 71 and bottom-y >= 71, (name, "target smaller than 48 dp at 240 dpi")
        for l, t, r, b in bars:
            if max(l, x) < min(r, right) and max(t, y) < min(b, bottom):
                raise ValueError(f"{name} {(x,y,right,bottom)} overlaps visible system bar {(l,t,r,b)}")
    x, y, r, b = bounds(nodes, "Finger drawing")
    left, top, right, bottom = bounds(nodes, "Drawing surface")
    print((x+r)//2, (y+b)//2, left+(right-left)//4, top+(bottom-top)//4,
          left+(right-left)*3//4, top+(bottom-top)//2)


if __name__ == "__main__":
    main()
