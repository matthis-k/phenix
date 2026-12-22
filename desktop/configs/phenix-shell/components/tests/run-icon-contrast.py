#!/usr/bin/env python3
"""Exercise the production Icon with an SVG theme stand-in and Qt pixel checks."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

here = Path(__file__).resolve().parent
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--qmltestrunner", default="qmltestrunner")
args = parser.parse_args()
with tempfile.TemporaryDirectory(prefix="phenix-icon-") as tmp:
    root = Path(tmp)
    fixtures = {
        "Quickshell/qmldir": "module Quickshell\nsingleton Quickshell 1.0 Quickshell.qml\n",
        "Quickshell/Quickshell.qml": """pragma Singleton
import QtQuick
QtObject {
    function hasThemeIcon(name) { return String(name || "") === "sample-symbolic"; }
    function iconPath(name, fallback) { return Qt.resolvedUrl("../art.svg"); }
}
""",
        "Quickshell/Widgets/qmldir": "module Quickshell.Widgets\nIconImage 1.0 IconImage.qml\n",
        "Quickshell/Widgets/IconImage.qml": "import QtQuick\nImage { fillMode: Image.PreserveAspectFit }\n",
        "qs/services/qmldir": "module qs.services\nsingleton Config 1.0 Config.qml\n",
        "qs/services/Config.qml": """pragma Singleton
import QtQuick
QtObject { readonly property QtObject styling: QtObject { readonly property color text1: "#a6adc8" } }
""",
    }
    for path, data in fixtures.items():
        dest = root / path
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_text(data)
    (root / "components").mkdir()
    for name in ("Icon.qml", "BuiltInGlyphs.js", "WifiSignalGlyph.qml"):
        shutil.copyfile(here.parent / name, root / "components" / name)
    shutil.copytree(here.parents[1] / "assets/status", root / "assets/status")
    shutil.copyfile(here / "tst_IconContrast.qml", root / "tst_IconContrast.qml")
    shutil.copyfile(here / "icon-test-art.svg", root / "art.svg")
    subprocess.run([args.qmltestrunner, "-import", tmp, "-input", str(root / "tst_IconContrast.qml")],
                   check=True, env=dict(os.environ, QT_QPA_PLATFORM="offscreen",
                                        QT_QUICK_BACKEND="software"))
