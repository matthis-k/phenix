#!/usr/bin/env python3
"""Capture one full desktop with real background, bar and dashboard components."""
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


def seed_atlas(config, tmp):
    """Expose mutable fixture inputs without changing production components."""
    launcher = config / "launcher/Launcher.qml"
    base["adapt_window"](launcher, launcher=True)

    def edit(relative, old, new):
        path = config / relative
        path.write_text(replace(path.read_text(), old, new))

    edit("services/NotificationCenter.qml", "readonly property var notifications:", "property var notifications:")
    edit("services/NetworkService.qml", "        monitor.start();", "        // Atlas drives network observations.")
    edit("services/NordVPN.qml",
         'readonly property var destinations: [{ "name": "Fastest server", "value": null, "kind": "fastest" }]',
         """readonly property var destinations: [
             { name: "Fastest server", value: null, kind: "fastest" },
             { name: "Germany", value: "Germany", kind: "country" },
             { name: "Switzerland", value: "Switzerland", kind: "country" },
             { name: "Dedicated IP", value: "Dedicated_IP", kind: "group" }
         ]""")
    edit("services/NordVPN.qml", 'command: ["nordvpn", "status"]', 'command: ["/bin/true"]')
    # The fixture injects status separately; do not let an empty subprocess result overwrite it.
    edit("services/NordVPN.qml", "onStreamFinished: root.parseStatus(text)",
         "onStreamFinished: { /* Atlas drives VPN observations. */ }")
    apps = tmp / "data/applications"
    apps.mkdir(parents=True)
    for name, icon in (("Firefox", "firefox"), ("Chromium", "chromium")):
        (apps / f"{name.lower()}.desktop").write_text(f"""[Desktop Entry]
Type=Application
Name={name}
GenericName=Web Browser
Exec=/bin/true
Icon={icon}
Categories=Network;WebBrowser;
Actions=new-window;new-private-window;

[Desktop Action new-window]
Name=New Window
Exec=/bin/true

[Desktop Action new-private-window]
Name=New Private Window
Exec=/bin/true
""")
    return tmp / "data"


def seed_vpn(config, fixture_bin):
    nord = fixture_bin / "nordvpn"
    nord.write_text("""#!/bin/sh
case "$1" in
  cities)
    case "$2" in
      Germany) printf '%s\n' 'Berlin    Frankfurt am Main    Munich    Eschborn' ;;
      Switzerland) exit 1 ;;
    esac ;;
  groups) printf '%s\n' 'P2P, Double_VPN' ;;
  countries|settings) exit 0 ;;
esac
""")
    nord.chmod(0o755)

    path = config / "services/NordVPN.qml"
    qml = replace(path.read_text(), "        connectProcess.exec({\n            command: command\n        });",
                  "        root.observedArguments = command.slice(2);")
    qml = replace(qml, '    property string status: "Disconnected"',
                  '    property var observedArguments: []\n    property string status: "Disconnected"')
    qml = replace(qml, '        disconnectProcess.exec({\n            command: ["nordvpn", "disconnect"]\n        });',
                  "        // Replay never disconnects the host.")
    qml = replace(qml, '{ name: "Switzerland", value: "Switzerland", kind: "country" },',
                  '{ name: "Switzerland", value: "Switzerland", kind: "country" },\n'
                  '...["United States", "Canada", "Mexico", "Brazil", "Argentina", "United Kingdom", "France", '
                  '"Spain", "Netherlands", "Italy", "Norway", "Sweden", "Poland", "Czech Republic", "Turkey", '
                  '"South Africa", "India", "Japan", "South Korea", "Singapore", "Australia", "New Zealand"]'
                  '.map(name => ({ name, value: name.replace(/ /g, "_"), kind: "country" })),')
    path.write_text(qml)


def run(args):
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="phenix-full-desktop-") as workdir:
        tmp = Path(workdir)
        config = tmp / "qs"
        shutil.copytree(args.source, config, ignore=shutil.ignore_patterns("tests"))
        # Render the original QML layers in a single offscreen window: no compositor.
        quickmenu = config / "modules/quickmenu/Window.qml"
        base["adapt_window"](quickmenu)
        quickmenu.write_text(replace(quickmenu.read_text(),
            "Desktop.Window {\n    width: 1920\n    height: 1080", "Rectangle {"))
        background = config / "modules/background/Window.qml"
        qml = replace(background.read_text(), "PanelWindow {", "Rectangle {")
        qml = replace(qml, "    focusable: false\n", "")
        qml = replace(qml, "    property alias wallpaperPath: wallpaperItem.source",
            "    property alias wallpaperPath: wallpaperItem.source\n"
            "    readonly property bool wallpaperReady: wallpaperItem.status === Image.Ready")
        qml = re.sub(r"\n    (?:anchors|Component\.onCompleted) \{.*?\n    \}\n", "\n",
                     qml, flags=re.DOTALL)
        background.write_text(qml)
        (config / "services/ShellState.qml").unlink()
        shutil.copyfile(Path(__file__).with_name("DesktopAtlas.qml.in" if args.atlas else "VpnDesign.qml.in" if args.vpn else "DesktopWallpaper.qml.in"),
                        config / "shell.qml")
        shutil.copyfile(Path(__file__).with_name("media-art.svg"), config / "media-art.svg")
        playback = config / "services/MediaPlayback.qml"
        playback.write_text(replace(playback.read_text(),
            "readonly property var players: Mpris.players.values", "property var players: []"))
        hyprland = config / "services/HyprlandService.qml"
        qml = replace(hyprland.read_text(),
            "readonly property var focusedWorkspace: Hyprland.focusedWorkspace",
            "readonly property var focusedWorkspace: ({ id: 1 })")
        qml = re.sub(r"        const mon = Hyprland\.monitorFor\(screen\);.*?return result;",
            '        return [{id: 1, name: "1", toplevels: []}, {id: 2, name: "2", toplevels: []},'
            ' {id: 3, name: "3", toplevels: []}];', qml, count=1, flags=re.DOTALL)
        hyprland.write_text(qml)
        bar = config / "modules/bar/HyprlandWidget.qml"
        bar.write_text(replace(bar.read_text(), "property bool onlyForScreen: true",
            "property bool onlyForScreen: false"))
        # No Quickshell ShellScreen is available on the offscreen backend.
        bar.write_text(replace(bar.read_text(),
            "HyprlandService.workspacesForScreen(screen, HyprlandService.revision)",
            "HyprlandService.workspacesForScreen(null, HyprlandService.revision)"))
        fixture_bin = base["add_preview_data"](config, tmp)
        base["add_preview_audio"](config)
        if args.icon_root:
            base["add_preview_icons"](config, args.icon_root)
        atlas_data = seed_atlas(config, tmp) if args.atlas or args.vpn else None
        if args.vpn:
            seed_vpn(config, fixture_bin)
        runtime = tmp / "run"
        runtime.mkdir(0o700)
        env = dict(os.environ, QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="software",
                   PATH=str(fixture_bin) + os.pathsep + os.environ["PATH"],
                   PHENIX_SHELL_TEST_MODE="0", PHENIX_SPACING_OUT=str(out),
                   XDG_RUNTIME_DIR=str(runtime), XDG_CONFIG_HOME=str(tmp / "config"),
                   XDG_STATE_HOME=str(tmp / "state"), XDG_CACHE_HOME=str(tmp / "cache"))
        if atlas_data:
            env.update(XDG_DATA_HOME=str(atlas_data), XDG_DATA_DIRS=str(atlas_data))
        with (out / "quickshell.log").open("w") as log:
            subprocess.run([args.quickshell, "-p", str(config)], check=True,
                           timeout=260 if args.atlas else 40, env=env, stdout=log, stderr=subprocess.STDOUT)
        if args.atlas:
            import json
            tagged = [line.split("ATLAS_FRAME ", 1)[1] for line in (out / "quickshell.log").read_text().splitlines()
                      if "ATLAS_FRAME " in line]
            frames = [json.loads(line) for line in tagged]
            if not any(frame.get("complete") for frame in frames):
                raise RuntimeError("The atlas did not reach its final checkpoint")
            (out / "manifest.json").write_text(json.dumps(frames, indent=2) + "\n")
        pictures = () if args.atlas else (
            ("01-summary", "02-map-default", "03-search-open", "04-results", "05-no-results", "06-clear-to-map",
             "07-city-list", "08-city-connecting", "09-city-error", "10-back-to-region",
             "11-country-connecting", "12-connected", "13-groups", "14-confirm-dedicated-switch",
             "15-group-connecting", "16-group-settled", "17-city-load-error")
            if args.vpn else ("01-desktop", "02-overview", "03-audio"))
        for picture in pictures:
            if not (out / f"{picture}.png").is_file():
                raise RuntimeError(f"Missing desktop capture: {picture}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--quickshell", default="quickshell")
    parser.add_argument("--icon-root", type=Path)
    parser.add_argument("--source", type=Path, default=base["ROOT"])
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--atlas", action="store_true", help="capture dashboard permutations and individual launcher keystrokes")
    mode.add_argument("--vpn", action="store_true", help="replay the VPN country picker, map and status")
    run(parser.parse_args())
