#!/usr/bin/env python3
"""Replay notification actions against the real offscreen feed and service."""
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


def run(args):
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="px-notify-") as workdir:
        tmp = Path(workdir)
        config = tmp / "qs"
        shutil.copytree(args.source, config, ignore=shutil.ignore_patterns("tests"))
        BASE["keep_feature_plugins"](config)
        notifications = config / "plugins/notifications/NotificationCenter.qml"
        notifications.write_text(BASE["replace_once"](
            notifications.read_text(),
            "readonly property var notifications: server.trackedNotifications.values || []",
            "property var notifications: []",
        ))
        # Only the compositor-specific token source is injected. Real action
        # dispatch still receives the exact action, native window and desktop ID.
        activation = config / "services/DesktopActivation.qml"
        activation.write_text(BASE["replace_once"](
            activation.read_text(),
            "    function request(window, desktopId, callback) {",
            """    property var lastWindow: null
    property bool deferToken: false
    property var pendingToken: null
    function request(window, desktopId, callback) {
        lastWindow = window;
        const finish = () => callback("fixture-token:" + desktopId);
        if (deferToken)
            pendingToken = finish;
        else
            finish();
    }
    function finishToken() {
        const finish = pendingToken;
        pendingToken = null;
        finish();
    }

    function compositorRequest(window, desktopId, callback) {""",
        ))
        shutil.copyfile(HERE / "NotificationActions.qml.in", config / "shell.qml")
        if args.icon_root:
            BASE["add_preview_icons"](config, args.icon_root)
        runtime = tmp / "run"
        runtime.mkdir(0o700)
        env = dict(os.environ, QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="software",
                   PHENIX_SHELL_TEST_MODE="0", PHENIX_NOTIFICATION_OUT=str(out),
                   XDG_RUNTIME_DIR=str(runtime), XDG_CONFIG_HOME=str(tmp / "config"),
                   XDG_STATE_HOME=str(tmp / "state"), XDG_CACHE_HOME=str(tmp / "cache"))
        log_path = out / "quickshell.log"
        with log_path.open("w") as log:
            subprocess.run([args.quickshell, "-p", str(config)], check=True,
                           timeout=25, env=env, stdout=log, stderr=subprocess.STDOUT)
        diagnostics = log_path.read_text()
        if re.search(r"ReferenceError|TypeError|Unable to assign|Binding loop|NOTIFICATION_REPLAY_FAIL", diagnostics):
            raise RuntimeError(f"Notification replay reported a QML failure. See {log_path}")
        if "NOTIFICATION_REPLAY_DONE" not in diagnostics:
            raise RuntimeError(f"Notification replay did not finish. See {log_path}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--quickshell", default="quickshell")
    parser.add_argument("--icon-root", type=Path)
    parser.add_argument("--source", type=Path, default=BASE["ROOT"])
    run(parser.parse_args())
