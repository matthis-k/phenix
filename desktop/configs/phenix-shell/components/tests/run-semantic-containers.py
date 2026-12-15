#!/usr/bin/env python3
"""Run the actual spacing layouts, slider, and launcher model under Qt Quick Test without shell services."""
import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

here = Path(__file__).resolve().parent
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--qmltestrunner", default="qmltestrunner")
args = parser.parse_args()
source = here.parents[1]
with tempfile.TemporaryDirectory(prefix="phenix-layout-") as tmp:
    root = Path(tmp)
    services = root / "qs/services"
    services.mkdir(parents=True)
    (services / "qmldir").write_text("module qs.services\nsingleton Config 1.0 Config.qml\n")
    config = (source / "services/Config.qml").read_text()
    theme = (source / "services/PhenixTheme.qml").read_text()
    unit = re.search(r"readonly property int unit: (\d+)", theme)
    if unit is None:
        raise ValueError("Shared Material spacing unit not found")
    metrics = re.search(r"readonly property QtObject controlMetrics: QtObject \{.*?\n    \}", config, flags=re.S)
    if metrics is None:
        raise ValueError("Shared control metrics not found")
    shutil.copytree(source / "style/Phenix", root / "style/Phenix")
    (services / "Config.qml").write_text(
        "pragma Singleton\nimport QtQuick\nimport \"../../style/Phenix/Style\" as Style\nQtObject {\n"
        + f"readonly property QtObject sharedTheme: QtObject {{ readonly property int unit: {unit.group(1)} }}\n"
        + metrics.group() + """
        readonly property Style.LayoutMetrics spacing: Style.LayoutMetrics {
            unit: sharedTheme.unit
            density: styleState.density
        }
        property alias density: styleState.density
        property alias cornerRadius: styleState.radius
        property alias controlHeight: styleState.controlHeight
        readonly property QtObject styleSettings: QtObject {
            id: styleState
            property string density: "standard"
            property int radius: 12
            property int controlHeight: 28
        }
        readonly property Style.Tones controlTones: Style.CatppuccinTones {}
        readonly property QtObject colors: QtObject { property color blue: "#89b4fa" }
        readonly property QtObject styling: QtObject {
            property color bg4: "#45475a"
            property color textOnAccent: "#1e1e2e"
            property color bg5: "#585b70"
            property color text2: "#bac2de"
            property color text1: "#cdd6f4"
            property color primaryAccent: "#89b4fa"
        }
        readonly property QtObject behaviour: QtObject {
            readonly property QtObject animation: QtObject { property bool enabled: true }
        }
        readonly property QtObject motion: QtObject {
            property int micro: 1
            property int medium: 3
        }
        function colorWithOpacity(c, a) { return Qt.rgba(c.r, c.g, c.b, a); }
    }
    """)
    tests = root / "components/tests"
    tests.mkdir(parents=True)
    for name in ("SemanticColumn.qml", "SemanticRow.qml", "SemanticGrid.qml", "StyledSlider.qml", "SliderValueEntry.qml", "LevelValueEntry.qml", "LevelSlider.qml", "DashboardToggleSwitch.qml", "SnapshotDiff.js", "SnapshotListModel.qml", "SnapshotProjection.qml", "ChangeBatch.qml"):
        shutil.copyfile(here.parent / name, tests.parent / name)
    animation = root / "animations"
    animation.mkdir()
    for name in ("TransitionPolicy.qml", "TransitionListCoordinator.qml"):
        shutil.copyfile(source / "animations" / name, animation / name)
    anim_module = root / "qs/animations"
    anim_module.mkdir()
    (anim_module / "qmldir").write_text("module qs.animations\nSettledShiftBehavior 1.0 SettledShiftBehavior.qml\nSettledStateColorBehavior 1.0 SettledStateColorBehavior.qml\n")
    # Disable only decoration animation; exercise the actual switch and slider logic.
    for name in ("SettledShiftBehavior", "SettledStateColorBehavior"):
        (anim_module / (name + ".qml")).write_text(
            "import QtQuick\nBehavior { property bool active: true; enabled: false }\n")
    for name in ("tst_ControlMetrics.qml", "tst_SliderValueEntry.qml", "tst_SemanticContainers.qml", "tst_StyledSlider.qml", "tst_LocalTrackPalette.qml", "tst_LevelSlider.qml", "tst_LauncherVisualModel.qml", "tst_SnapshotListModel.qml"):
        shutil.copyfile(here / name, tests / name)
    subprocess.run([args.qmltestrunner, "-import", tmp, "-input", str(tests)],
                   check=True, env=dict(os.environ, QT_QPA_PLATFORM="offscreen",
                                        QT_QUICK_BACKEND="software"))
