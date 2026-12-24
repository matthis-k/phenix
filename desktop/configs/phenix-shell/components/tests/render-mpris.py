#!/usr/bin/env python3
"""Replay media player discovery, click-through and removal offscreen."""
import argparse
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import tempfile

base = runpy.run_path(str(Path(__file__).with_name("render-spacing.py")))

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--quickshell", default="quickshell")
    parser.add_argument("--icon-root", type=Path, help="directory of SVG theme icons for offscreen use")
    parser.add_argument("--source", type=Path, default=base["ROOT"], help="shell config to render")
    args = parser.parse_args()
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="phenix-spacing-") as tmp:
        tmp = Path(tmp)
        config = tmp / "qs"
        shutil.copytree(args.source, config, ignore=shutil.ignore_patterns("tests"))
        base['adapt_window'](config / "modules/quickmenu/Window.qml")
        # This test root supplies screen state and does not start the Wayland bar/background.
        (config / "services/ShellState.qml").unlink()
        shutil.copyfile(Path(__file__).with_name("MediaPlayback.qml.in"), config / "shell.qml")
        shutil.copyfile(Path(__file__).with_name("media-art.svg"), config / "media-art.svg")
        mpris = config / "media/PrimaryMprisPlayer.qml"
        mpris.write_text(base['replace_once'](mpris.read_text(), "readonly property var players: Mpris.players.values", "property var players: []"))
        fixture_bin = base['add_preview_data'](config, tmp)
        base["add_preview_audio"](config)
        if args.icon_root:
            base['add_preview_icons'](config, args.icon_root)
        runtime = tmp / "run"
        runtime.mkdir(0o700)
        env = dict(os.environ, QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="software",
                   PATH=str(fixture_bin) + os.pathsep + os.environ["PATH"],
                   PHENIX_SHELL_TEST_MODE="0", PHENIX_SPACING_OUT=str(out),
                   XDG_RUNTIME_DIR=str(runtime), XDG_CONFIG_HOME=str(tmp / "config"),
                   XDG_STATE_HOME=str(tmp / "state"), XDG_CACHE_HOME=str(tmp / "cache"))
        with (out / "quickshell.log").open("w") as log:
            subprocess.run([args.quickshell, "-p", str(config)], check=True,
                           timeout=55, env=env, stdout=log, stderr=subprocess.STDOUT)
        output = (out / "quickshell.log").read_text()
        if 'Binding loop detected for property "height"' in output or "MEDIA_PLAYER_SWITCH_PASS" not in output:
            raise RuntimeError(f"Media/layout regression; see {out / 'quickshell.log'}")
        expected = [f"{name}.png" for name in ("empty-1080", "playing-1080", "playing-480", "playing-360", "audio-1080", "removed-1080")]
        missing = [name for name in expected if not (out / name).is_file()]
        if missing:
            raise RuntimeError(f"Missing screenshots: {missing}; see {out / 'quickshell.log'}")


if __name__ == "__main__":
    main()
