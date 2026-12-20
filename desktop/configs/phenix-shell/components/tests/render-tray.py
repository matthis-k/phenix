#!/usr/bin/env python3
"""Replay the system tray in Quickshell using deterministic StatusNotifier inputs."""
import argparse
import os
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import tempfile

base = runpy.run_path(str(Path(__file__).with_name("render-spacing.py")))
replace = base["replace_once"]


def stage(config, icon_root):
    # The compositor and session bus are not required to test the real menu UI.
    indicator = config / "modules/bar/TrayIndicator.qml"
    qml = replace(indicator.read_text(), "Sni.SystemTray.items.values", "root.Window.window.fixtureTrayItems")
    qml = replace(qml, "    PopupWindow {", """    Item {
        parent: root.Window.window.contentItem
        z: 9
        width: implicitWidth
        height: implicitHeight
        x: menu.popupAnchorX
        y: root.mapToItem(parent, 0, root.height + Config.spacing.xxs).y
        property var screen: parent""")
    qml = replace(qml, '        color: "transparent"\n', "")
    qml = re.sub(r"^        (?:anchor\.|grabFocus: |mask: ).+\n", "", qml, flags=re.MULTILINE)
    qml = replace(qml, "maximumWidth: root.Window.window?.width ?? 304",
                  "maximumWidth: root.Window.window.fixtureMaxWidth")
    indicator.write_text(qml)

    page = config / "components/DbusMenuLevel.qml"
    qml = replace(page.read_text(), """    QsMenuOpener {
        id: opener
        menu: root.menuHandle
    }""", """    QtObject {
        id: opener
        readonly property var children: ({ values: root.menuHandle?.entries || [] })
    }""")
    page.write_text(qml)

    background = config / "modules/background/Window.qml"
    qml = replace(background.read_text(), "PanelWindow {", "Rectangle {")
    qml = replace(qml, "    focusable: false\n", "")
    qml = re.sub(r"\n    (?:anchors|Component\.onCompleted) \{.*?\n    \}\n", "\n", qml, flags=re.DOTALL)
    background.write_text(qml)

    bar = config / "modules/bar/HyprlandWidget.qml"
    qml = replace(bar.read_text(), "property bool onlyForScreen: true", "property bool onlyForScreen: false")
    qml = replace(qml, "HyprlandService.workspacesForScreen(screen, HyprlandService.revision)",
                  '[{id: 1, name: "1", toplevels: []}, {id: 2, name: "2", toplevels: []}]')
    bar.write_text(qml)
    (config / "services/ShellState.qml").unlink()
    fixture = Path(__file__).with_name("TrayDesign.qml.in").read_text()
    if icon_root:
        glyphs = {path.stem: path.as_uri() for path in sorted(icon_root.resolve().rglob("*.svg"))}
        fixture = re.sub(r'Quickshell\.iconPath\("([^"]+)"\)', lambda m: '"' +
                         glyphs.get(m[1], glyphs.get("dialog-information-symbolic", "")) + '"', fixture)
    (config / "shell.qml").write_text(fixture)


def run(args):
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="phenix-tray-") as workdir:
        tmp = Path(workdir)
        config = tmp / "qs"
        shutil.copytree(args.source, config, ignore=shutil.ignore_patterns("tests"))
        stage(config, args.icon_root)
        fixture_bin = base["add_preview_data"](config, tmp)
        base["add_preview_audio"](config)
        if args.icon_root:
            base["add_preview_icons"](config, args.icon_root)
        runtime = tmp / "run"
        runtime.mkdir(0o700)
        env = dict(os.environ, QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="software",
                   PATH=str(fixture_bin) + os.pathsep + os.environ["PATH"],
                   PHENIX_SHELL_TEST_MODE="0", PHENIX_SPACING_OUT=str(out),
                   PHENIX_TRAY_EDGE=args.edge,
                   XDG_RUNTIME_DIR=str(runtime), XDG_CONFIG_HOME=str(tmp / "config"),
                   XDG_STATE_HOME=str(tmp / "state"), XDG_CACHE_HOME=str(tmp / "cache"))
        log_path = out / "quickshell.log"
        with log_path.open("w") as log:
            result = subprocess.run([args.quickshell, "-p", str(config)], timeout=25,
                                    env=env, stdout=log, stderr=subprocess.STDOUT)
        output = log_path.read_text()
        if result.returncode or "TRAY_DESIGN_DONE" not in output:
            raise RuntimeError(output)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--quickshell", default="quickshell")
    parser.add_argument("--icon-root", type=Path)
    parser.add_argument("--edge", choices=("left", "right", "center"), default="right")
    parser.add_argument("--source", type=Path, default=base["ROOT"])
    run(parser.parse_args())
