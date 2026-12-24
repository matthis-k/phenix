#!/usr/bin/env python3
"""Run the standard launcher with injected state, catalogue and launch port."""
import argparse
import os
import re
from pathlib import Path
import runpy
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
BASE = runpy.run_path(str(HERE / "render-spacing.py"))
REMOVED = """
    ShellState ShellDomains DashboardDomains DashboardPresentation ShellSession
    AudioService MediaPlayback Brightness NetworkService NetworkInterfaces VpnService
    NordVPN BluetoothService PowerService Stats NotificationCenter SessionController VpnCityDirectory DesktopApplications DesktopActivation
""".split()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--quickshell", default="quickshell")
    parser.add_argument("--icon-root", type=Path)
    parser.add_argument("--source", type=Path, default=BASE["ROOT"])
    args = parser.parse_args()
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="phx-launcher-boundary-") as directory:
        tmp = Path(directory)
        config = tmp / "qs"
        shutil.copytree(args.source, config, ignore=shutil.ignore_patterns("tests"))
        for backend in REMOVED:
            (config / "services" / f"{backend}.qml").unlink()
        if args.icon_root:
            BASE["add_preview_icons"](config, args.icon_root)
        BASE["adapt_window"](config / "launcher/Launcher.qml", launcher=True)
        shutil.copyfile(HERE / "MockFeatureSet.qml", config / "MockFeatureSet.qml")
        shutil.copyfile(HERE / "LauncherBoundary.qml.in", config / "shell.qml")
        runtime = tmp / "run"
        runtime.mkdir(0o700)
        env = dict(os.environ, QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="software",
                   PHENIX_SHELL_TEST_MODE="0", PHENIX_SPACING_OUT=str(out),
                   XDG_RUNTIME_DIR=str(runtime), XDG_CONFIG_HOME=str(tmp / "config"),
                   XDG_STATE_HOME=str(tmp / "state"), XDG_CACHE_HOME=str(tmp / "cache"))
        log_path = out / "quickshell.log"
        with log_path.open("w") as log:
            subprocess.run([args.quickshell, "-p", str(config)], check=True,
                           timeout=24, env=env, stdout=log, stderr=subprocess.STDOUT)
        log = log_path.read_text()
        # Missing properties may report QML diagnostics without crashing the window.
        if re.search(r"ReferenceError|TypeError|Unable to assign|Binding loop|LAUNCHER_BOUNDARY_FAIL", log):
            raise SystemExit(f"Launcher boundary replay reported a QML failure: {log_path}")
        if "LAUNCHER_BOUNDARY_PASS" not in log or not (out / "launcher-without-shell.png").is_file():
            raise SystemExit(f"Launcher boundary replay incomplete: {log_path}")


if __name__ == "__main__":
    main()
