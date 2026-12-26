#!/usr/bin/env python3
"""Render launcher controls, hints, action menu and replay native input."""
import argparse
import os
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
BASE = runpy.run_path(str(HERE / "render-launcher-boundary.py"))
REMOVED = BASE["REMOVED"]
EXPECTED_IMAGES = [
    "launcher-power-hints.png",
    "launcher-wifi-switch.png",
    "launcher-calculator-hints.png",
    "launcher-app-hints.png",
    "launcher-action-menu.png",
]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--quickshell", default="quickshell")
    parser.add_argument("--icon-root", type=Path)
    parser.add_argument("--source", type=Path, default=BASE["BASE"]["ROOT"])
    args = parser.parse_args()
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    for old in out.glob("*.png"):
        old.unlink()
    with tempfile.TemporaryDirectory(prefix="phx-launcher-interactions-") as directory:
        tmp = Path(directory)
        config = tmp / "qs"
        shutil.copytree(args.source, config, ignore=shutil.ignore_patterns("tests"))
        for backend in REMOVED:
            (config / "services" / f"{backend}.qml").unlink()
        if args.icon_root:
            BASE["BASE"]["add_preview_icons"](config, args.icon_root)
        BASE["BASE"]["adapt_window"](config / "plugins/launcher/Launcher.qml", launcher=True)
        shutil.copyfile(HERE / "MockFeatureSet.qml", config / "MockFeatureSet.qml")
        shutil.copyfile(HERE / "LauncherInteractionReplay.qml.in", config / "shell.qml")
        runtime = tmp / "run"
        runtime.mkdir(0o700)
        env = dict(os.environ, QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="software",
                   PHENIX_SHELL_TEST_MODE="0", PHENIX_INTERACTION_OUT=str(out),
                   XDG_RUNTIME_DIR=str(runtime), XDG_CONFIG_HOME=str(tmp / "config"),
                   XDG_STATE_HOME=str(tmp / "state"), XDG_CACHE_HOME=str(tmp / "cache"))
        log_path = out / "quickshell.log"
        with log_path.open("w") as log:
            try:
                subprocess.run([args.quickshell, "-p", str(config)], check=False,
                               timeout=40, env=env, stdout=log, stderr=subprocess.STDOUT)
            except subprocess.TimeoutExpired:
                pass
        text = log_path.read_text()
        if re.search(r"ReferenceError|TypeError|Unable to assign|Binding loop|LAUNCHER_INTERACTION_FAIL|LAUNCHER_INTERACTION_RENDER_FAIL", text):
            raise SystemExit(f"Launcher interaction replay reported a QML failure: {log_path}")
        if "LAUNCHER_INTERACTION_RENDER_PASS" not in text:
            raise SystemExit(f"Launcher interaction replay incomplete: {log_path}")
        missing = [name for name in EXPECTED_IMAGES if not (out / name).is_file() or (out / name).stat().st_size < 1000]
        if missing:
            raise SystemExit(f"Missing rendered launcher screenshots: {missing}")
        print(f"PASS: rendered and exercised launcher interactions ({len(EXPECTED_IMAGES)} screenshots)")


if __name__ == "__main__":
    main()
