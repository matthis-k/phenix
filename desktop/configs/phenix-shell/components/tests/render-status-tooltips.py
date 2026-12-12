#!/usr/bin/env python3
"""Replay real pointer hover on the status bar with simulated desktop services."""
import argparse
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import tempfile

base = runpy.run_path(str(Path(__file__).with_name("render-spacing.py")))
replace = base["replace_once"]


def run(args):
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="phenix-tooltips-") as directory:
        tmp = Path(directory)
        config = tmp / "qs"
        shutil.copytree(args.source, config, ignore=shutil.ignore_patterns("tests"))
        (config / "services/ShellState.qml").unlink()
        app_bin = base["add_preview_data"](config, tmp)
        base["add_preview_audio"](config)
        if args.icon_root:
            base["add_preview_icons"](config, args.icon_root)
        shutil.copyfile(Path(__file__).with_name("StatusTooltips.qml.in"), config / "shell.qml")
        hyprland = config / "services/HyprlandService.qml"
        text = replace(hyprland.read_text(),
            "readonly property var focusedWorkspace: Hyprland.focusedWorkspace",
            "readonly property var focusedWorkspace: ({ id: 1 })")
        hyprland.write_text(text)
        widget = config / "modules/bar/HyprlandWidget.qml"
        text = replace(widget.read_text(), "HyprlandService.workspacesForScreen(screen, HyprlandService.revision)",
            "HyprlandService.workspacesForScreen(null, HyprlandService.revision)")
        widget.write_text(replace(text, "property bool onlyForScreen: true", "property bool onlyForScreen: false"))
        bluetooth = config / "services/BluetoothService.qml"
        bluetooth.write_text(replace(bluetooth.read_text(), "readonly property var adapter: Bluetooth.defaultAdapter",
            """readonly property var adapter: QtObject {
        property bool enabled: false
        readonly property int state: enabled ? BluetoothAdapterState.Enabled : BluetoothAdapterState.Disabled
        readonly property bool discovering: false
        readonly property var devices: QtObject {
            property var values: []
            signal objectInsertedPost
            signal objectRemovedPost
        }
    }"""))
        network = config / "services/NetworkService.qml"
        network.write_text(replace(network.read_text(), "        monitor.start();",
            "        // Fixture drives connection observations."))
        nord = app_bin / "nordvpn"
        nord.write_text("#!/bin/sh\nexit 0\n")
        nord.chmod(0o755)
        runtime = tmp / "run"
        runtime.mkdir(0o700)
        env = dict(os.environ, QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="software",
                   PATH=str(app_bin) + os.pathsep + os.environ["PATH"], PHENIX_TOOLTIP_OUT=str(out),
                   XDG_RUNTIME_DIR=str(runtime), XDG_CONFIG_HOME=str(tmp / "config"),
                   XDG_STATE_HOME=str(tmp / "state"), XDG_CACHE_HOME=str(tmp / "cache"))
        log_path = out / "quickshell.log"
        with log_path.open("w") as log:
            subprocess.run([args.quickshell, "-p", str(config)], check=True, timeout=30, env=env,
                           stdout=log, stderr=subprocess.STDOUT)
        if "TOOLTIP_REPLAY_DONE" not in log_path.read_text():
            raise RuntimeError("The tooltip replay did not reach its final checkpoint")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--quickshell", default="quickshell")
    parser.add_argument("--icon-root", type=Path)
    parser.add_argument("--source", type=Path, default=base["ROOT"])
    run(parser.parse_args())
