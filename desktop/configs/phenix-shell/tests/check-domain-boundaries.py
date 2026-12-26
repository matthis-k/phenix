#!/usr/bin/env python3
"""Check that Shell views and launcher adapters do not bypass the domain projections,
and that no plugin imports files of another one."""
from pathlib import Path
import argparse
import os
import re

ROOT = Path(__file__).resolve().parents[1]
BACKENDS = frozenset("""
    NetworkService NetworkInterfaces BluetoothService AudioService
    Brightness KeyboardBacklight PowerService PowerProfiles NotificationCenter SessionController Stats MediaPlayback
""".split())
# Only composition roots may look up feature or navigation state in these view trees.
GLOBAL_LOOKUPS = {"ShellDomains", "DashboardDomains", "DashboardPresentation", "ShellSession"}
LAUNCHER_HOST_PORTS = {"DesktopApplications", "DesktopActivation"}
COMPOSITION_ROOTS = {
    "plugins/bar/Bar.qml", "plugins/dashboard/DashboardSurface.qml",
    "plugins/dashboard/LiveWindow.qml", "plugins/launcher/LiveLauncher.qml",
}
SHARED_COMPONENTS = {
    "components/AudioDeviceCard.qml", "components/DashboardPage.qml",
    "components/DashboardSection.qml", "components/NotificationFeed.qml",
    "components/SessionActionsGrid.qml",
}


def is_typed_surface(relative):
    return relative not in COMPOSITION_ROOTS and (
        relative.startswith("services/domains/")
        or relative.startswith(("plugins/bar/", "plugins/dashboard/", "plugins/launcher/"))
        or relative in SHARED_COMPONENTS
    )


# QML excerpts can contain literal names (e.g. qsTr("Brightness")). Skip comments
# and regular quoted strings without removing interpolated JS template bodies.
COMMENTS_AND_QUOTES = re.compile(r'''//[^\n]*|/\*[\s\S]*?\*/|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*' ''', re.X)


def findings(root):
    for surface in ("components", "plugins", "services/domains"):
        for path in sorted((root / surface).rglob("*.qml")):
            if "tests" in path.relative_to(root).parts:
                continue
            relative = path.relative_to(root).as_posix()
            if surface == "plugins":
                own = path.relative_to(root).parts[1]
                for imported in re.findall(r'^import "([^"]+)"', path.read_text(), re.M):
                    parts = Path(os.path.relpath((path.parent / imported).resolve(), root.resolve())).parts
                    if parts[0] == "plugins" and parts[1:2] != (own,):
                        yield f"{relative}: imports {imported} from another plugin"
            code = COMMENTS_AND_QUOTES.sub(lambda m: re.sub(r"[^\n]", " ", m[0]), path.read_text())
            for line_number, line in enumerate(code.splitlines(), 1):
                tokens = set(re.findall(r"\b[A-Za-z_]\w*\b", line))
                for token in sorted(BACKENDS & tokens):
                    yield f"{relative}:{line_number}: use ShellDomains or ShellSession, not {token}"
                if is_typed_surface(relative):
                    forbidden = GLOBAL_LOOKUPS
                    if relative.startswith("plugins/launcher/"):
                        forbidden = forbidden | LAUNCHER_HOST_PORTS
                    for token in sorted(forbidden & tokens):
                        yield f"{relative}:{line_number}: inject a typed view input instead of reading {token}"



def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=ROOT)
    results = list(findings(parser.parse_args().source))
    for result in results:
        print(result)
    if not results:
        print("PASS: Shell views and launcher adapters use the domain boundary, and plugins their own files")
    return int(bool(results))


if __name__ == "__main__":
    raise SystemExit(main())
