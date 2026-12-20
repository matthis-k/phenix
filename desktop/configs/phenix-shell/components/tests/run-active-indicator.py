#!/usr/bin/env python3
"""Exercise the actual Shell marker without loading system service singletons."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

here = Path(__file__).resolve().parent
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--qmltestrunner", default="qmltestrunner")
parser.add_argument("--qt-import-path", help="Qt QML modules (needed for Nix's unwrapped runner)")
args = parser.parse_args()
with tempfile.TemporaryDirectory(prefix="phenix-marker-") as directory:
    root = Path(directory)
    services = root / "qs/services"
    services.mkdir(parents=True)
    (services / "qmldir").write_text("module qs.services\nsingleton Config 1.0 Config.qml\n")
    (services / "Config.qml").write_text("""pragma Singleton
import QtQuick
QtObject {
    readonly property QtObject motion: QtObject {
        readonly property int micro: 0
        readonly property int short: 0
        readonly property int medium: 0
        readonly property int long: 0
    }
    readonly property QtObject styling: QtObject {
        readonly property color activeIndicator: "#a6e3a1"
    }
}
""")
    animations = root / "qs/animations"
    animations.mkdir(parents=True)
    (animations / "qmldir").write_text("module qs.animations\nNumberBehavior 1.0 NumberBehavior.qml\n")
    shutil.copyfile(here.parents[1] / "animations/NumberBehavior.qml", animations / "NumberBehavior.qml")
    components = root / "components"
    tests = components / "tests"
    tests.mkdir(parents=True)
    for name in ("ActiveIndicator.qml", "JoinedSurface.qml"):
        shutil.copyfile(here.parent / name, components / name)
    shutil.copyfile(here / "tst_ActiveIndicator.qml", tests / "tst_ActiveIndicator.qml")
    imports = ["-import", directory]
    if args.qt_import_path:
        imports += ["-import", args.qt_import_path]
    subprocess.run(
        [args.qmltestrunner, *imports, "-input", str(tests / "tst_ActiveIndicator.qml")],
        check=True,
        env=dict(os.environ, QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="software"),
    )
