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
        base["keep_feature_plugins"](config)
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
        widget = config / "plugins/bar/HyprlandWidget.qml"
        text = replace(widget.read_text(), "HyprlandService.workspacesForScreen(screen, HyprlandService.revision)",
            "HyprlandService.workspacesForScreen(null, HyprlandService.revision)")
        widget.write_text(replace(text, "property bool onlyForScreen: true", "property bool onlyForScreen: false"))
        bluetooth = config / "plugins/bluetooth/BluetoothService.qml"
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
        battery = config / "plugins/power/PowerService.qml"
        battery.write_text(replace(battery.read_text(), "readonly property var battery: ({ isLaptopBattery: true, percentage: 0.76, timeToEmpty: 16920, iconName: 'battery-level-80-symbolic' })",
            """readonly property var battery: QtObject {
        readonly property bool isLaptopBattery: true
        readonly property real percentage: 0.62
        readonly property int state: UPowerDeviceState.Charging
        readonly property int timeToFull: 3300
        readonly property string iconName: "battery-good-charging-symbolic"
    }"""))
        stats = config / "services/Stats.qml"
        data = stats.read_text()
        # Stable percentages: never replace test fixture values by host readings.
        data = replace(data, "property bool cpuSampleReady: _hasCpuDelta", "property bool cpuSampleReady: true")
        data = replace(data, "property bool memorySampleReady: memoryTotalMiB > 0", "property bool memorySampleReady: true")
        data = replace(data, "property real cpuPercent: 0", "property real cpuPercent: 38")
        data = replace(data, "property real memoryPercent: 0", "property real memoryPercent: 71")
        data = replace(data, "cpuPercent = Math.max(0, Math.min(100, ((totalDelta - idleDelta) / totalDelta) * 100));",
                       "cpuPercent = 38;")
        data = replace(data, "memoryPercent = (usedKiB / totalKiB) * 100;",
                       "memoryPercent = 71;")
        stats.write_text(data)
        nordqml = config / "plugins/vpn/NordVPN.qml"
        nordqml.write_text(replace(nordqml.read_text(), "onStreamFinished: root.parseStatus(text)",
                                  "onStreamFinished: { /* Replay injects VPN state. */ }"))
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
