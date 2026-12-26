#!/usr/bin/env python3
"""Capture one full desktop with real background, bar and dashboard components."""
import argparse
import json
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
    launcher = config / "plugins/launcher/Launcher.qml"
    base["adapt_window"](launcher, launcher=True)

    def edit(relative, old, new):
        path = config / relative
        path.write_text(replace(path.read_text(), old, new))

    edit("plugins/notifications/NotificationCenter.qml", "readonly property var notifications:", "property var notifications:")
    edit("services/NetworkService.qml", "        monitor.start();", "        // Atlas drives network observations.")
    stats = config / "services/Stats.qml"
    qml = stats.read_text()
    for name in ("Network", "Disk"):
        qml, count = re.subn(r"    function refresh" + name + r"\(\) \{.*?\n    \}",
                            "    function refresh" + name + "() {}", qml, count=1, flags=re.DOTALL)
        if count != 1:
            raise RuntimeError(f"Failed to isolate the {name.lower()} collector")
    qml = replace(qml, "property var diskPartitions: []",
                  "property var diskPartitions: [{mount:'/', usedGiB:84, totalGiB:232, percent:36},"
                  "{mount:'/mnt/work/ProjectArchive', usedGiB:620, totalGiB:931, percent:67},"
                  "{mount:'/mnt/work/ProjectSnapshots', usedGiB:870, totalGiB:931, percent:93}]")
    qml = replace(qml, "property real rootDiskPercent: 0", "property real rootDiskPercent: 36")
    stats.write_text(qml)
    edit("plugins/vpn/NordVPN.qml",
         'readonly property var destinations: [{ "name": "Fastest server", "value": null, "kind": "fastest" }]',
         """readonly property var destinations: [
             { name: "Fastest server", value: null, kind: "fastest" },
             { name: "Germany", value: "Germany", kind: "country" },
             { name: "Switzerland", value: "Switzerland", kind: "country" },
             { name: "Dedicated IP", value: "Dedicated_IP", kind: "group" }
         ]""")
    edit("plugins/vpn/NordVPN.qml", 'command: ["nordvpn", "status"]', 'command: ["/bin/true"]')
    # The fixture injects status separately; do not let an empty subprocess result overwrite it.
    edit("plugins/vpn/NordVPN.qml", "onStreamFinished: root.parseStatus(text)",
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
    catalog = []
    for name in ("Firefox", "Chromium"):
        catalog.append({
            "id": name.lower() + ".desktop", "name": name, "genericName": "Web Browser",
            "icon": name.lower(), "command": ["/bin/true"],
            "actions": [{"id": "new-window", "name": "New Window"},
                        {"id": "new-private-window", "name": "New Private Window"}],
        })
    thunar_icon = Path("/usr/share/icons/hicolor/scalable/apps/org.xfce.thunar.svg")
    catalog.extend([
        {"id": "thunar.desktop", "name": "Thunar File Manager", "genericName": "File Manager",
         "icon": str(thunar_icon) if thunar_icon.is_file() else "system-file-manager",
         "actions": [{"id": "open-home", "name": "Home"}, {"id": "open-computer", "name": "Computer"},
                     {"id": "open-trash", "name": "Trash"}]},
        {"id": "xfce4-terminal.desktop", "name": "Xfce Terminal", "icon": "utilities-terminal",
         "actions": [{"id": "preferences", "name": "Terminal Preferences", "icon": "preferences-system-symbolic"}]},
        {"id": "xfce4-terminal-settings.desktop", "name": "Xfce Terminal Settings", "icon": "preferences-system",
         "actions": []},
    ])
    # The real service consumes one newline-delimited catalog from --watch.
    watcher = tmp / "bin/phenix-desktop-launch"
    watcher.write_text("#!/bin/sh\ncase \"$1\" in\n--watch) cat <<'PHENIX_FIXTURE_CATALOG'\n"
                       + json.dumps(catalog) + "\nPHENIX_FIXTURE_CATALOG\n;;\n*) exit 1 ;;\nesac\n")
    watcher.chmod(0o755)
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

    path = config / "plugins/vpn/NordVPN.qml"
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


def seed_busy_devices(config):
    """Populate real dashboard delegates without requesting Bluetooth or PipeWire access."""
    bluetooth = config / "plugins/bluetooth/BluetoothService.qml"
    qml = replace(bluetooth.read_text(), "readonly property var adapter: Bluetooth.defaultAdapter",
                  """readonly property var adapter: QtObject {
        property bool enabled: true
        property bool discovering: false
        property int state: 0
        property string name: "Fixture Bluetooth"
        property string adapterId: "hci0"
        readonly property var devices: QtObject {
            signal objectInsertedPost
            signal objectRemovedPost
            property var values: [
                {address: "02:00:00:00:AA:01", name: "Studio Wireless Noise Cancelling Headphones",
                 deviceName: "Studio Wireless Noise Cancelling Headphones", icon: "audio-headphones-symbolic",
                 connected: true, paired: true, trusted: true, bonded: true, batteryAvailable: true, battery: 0.74},
                {address: "02:00:00:00:AA:02", name: "Desk keyboard", deviceName: "Desk keyboard",
                 icon: "input-keyboard-symbolic", connected: true, paired: true, trusted: true,
                 batteryAvailable: true, battery: 0.41},
                {address: "02:00:00:00:AA:03", name: "Travel mouse", deviceName: "Travel mouse",
                 icon: "input-mouse-symbolic", connected: false, paired: true, trusted: true}
            ]
        }
    }""")
    bluetooth.write_text(qml)
    audio = config / "plugins/audio/AudioService.qml"
    qml = replace(audio.read_text(), "    readonly property var allNodes: [root.defaultSink]",
                  """    component FixtureAudioNode: QtObject {
        required property int fixtureId
        readonly property int id: fixtureId
        required property string nickname
        property bool isSink: true
        property bool isStream: false
        property var properties: ({})
        property alias level: fixtureAudio.volume
        readonly property var audio: QtObject {
            id: fixtureAudio
            property real volume: 1
            property bool muted: false
            signal volumesChanged
            onVolumeChanged: volumesChanged()
        }
    }
    FixtureAudioNode {
        id: headset
        fixtureId: 502
        nickname: "USB headset"
        level: 0.36
        properties: ({ "device.form-factor": "headset" })
    }
    FixtureAudioNode {
        id: microphone
        fixtureId: 503
        nickname: "USB microphone"
        isSink: false
        level: 0.55
    }
    FixtureAudioNode {
        id: browser
        fixtureId: 610
        nickname: "Firefox — Meeting audio"
        isSink: false
        isStream: true
        level: 0.74
        properties: ({ "application.icon-name": "applications-internet-symbolic" })
    }
    FixtureAudioNode {
        id: music
        fixtureId: 611
        nickname: "Music player"
        isSink: false
        isStream: true
        level: 0.48
    }
    FixtureAudioNode {
        id: chat
        fixtureId: 612
        nickname: "Voice chat — Studio room"
        isSink: false
        isStream: true
        level: 0.36
        properties: ({ "application.icon-name": "audio-headset-symbolic" })
    }
    readonly property var allNodes: [root.defaultSink, headset, microphone, browser, music, chat]""")
    qml = replace(qml, "readonly property var defaultSource: Pipewire.defaultAudioSource",
                  "readonly property var defaultSource: microphone")
    qml = replace(qml, "readonly property var linkGroups: Pipewire.linkGroups.values || []",
                  "readonly property var linkGroups: [{source: browser, target: root.defaultSink}, "
                  "{source: music, target: root.defaultSink}, {source: chat, target: headset}]")
    audio.write_text(qml)


def run(args):
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="phenix-full-desktop-") as workdir:
        tmp = Path(workdir)
        config = tmp / "qs"
        shutil.copytree(args.source, config, ignore=shutil.ignore_patterns("tests"))
        base["keep_feature_plugins"](config)
        # Override the same Config inputs as the Nix profile, in this copy only.
        if args.density is not None or args.radius is not None:
            prefs = config / "services/Config.qml"
            qml = prefs.read_text()
            if args.density is not None:
                qml = replace(qml, "property string density: sharedTheme.density",
                              f'property string density: "{args.density}"')
            if args.radius is not None:
                qml = replace(qml, "property int radius: sharedTheme.radius",
                              f"property int radius: {args.radius}")
            prefs.write_text(qml)
        # Render the original QML layers in a single offscreen window: no compositor.
        quickmenu = config / "plugins/dashboard/Window.qml"
        base["adapt_window"](quickmenu)
        quickmenu.write_text(replace(quickmenu.read_text(),
            "Desktop.Window {\n    width: 1920\n    height: 1080", "Rectangle {"))
        background = config / "plugins/wallpaper/Window.qml"
        qml = replace(background.read_text(), "PanelWindow {", "Rectangle {")
        qml = replace(qml, "    focusable: false\n", "")
        qml = replace(qml, "    property alias wallpaperPath: wallpaperItem.source",
            "    property alias wallpaperPath: wallpaperItem.source\n"
            "    readonly property bool wallpaperReady: wallpaperItem.status === Image.Ready")
        qml = re.sub(r"\n    (?:anchors|Component\.onCompleted) \{.*?\n    \}\n", "\n",
                     qml, flags=re.DOTALL)
        background.write_text(qml)
        shutil.copyfile(Path(__file__).with_name("DesktopAtlas.qml.in" if args.atlas else "VpnDesign.qml.in" if args.vpn else "DesktopWallpaper.qml.in"),
                        config / "shell.qml")
        if args.viewport_height is not None:
            shell = config / "shell.qml"
            qml = replace(shell.read_text(), "height: 1080", f"height: {args.viewport_height}")
            qml = qml.replace("Qt.size(1920, 1080)", f"Qt.size(1920, {args.viewport_height})")
            shell.write_text(qml)
        shutil.copyfile(Path(__file__).with_name("media-art.svg"), config / "media-art.svg")
        playback = config / "media/PrimaryMprisPlayer.qml"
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
        bar = config / "plugins/bar/HyprlandWidget.qml"
        bar.write_text(replace(bar.read_text(), "property bool onlyForScreen: true",
            "property bool onlyForScreen: false"))
        # No Quickshell ShellScreen is available on the offscreen backend.
        bar.write_text(replace(bar.read_text(),
            "HyprlandService.workspacesForScreen(screen, HyprlandService.revision)",
            "HyprlandService.workspacesForScreen(null, HyprlandService.revision)"))
        fixture_bin = base["add_preview_data"](config, tmp)
        base["add_preview_audio"](config)
        if args.busy_devices:
            seed_busy_devices(config)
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
        if args.launcher_geometry:
            env["PHENIX_ATLAS_LAUNCHER_GEOMETRY"] = "1"
        if args.app_browse:
            env["PHENIX_ATLAS_APP_BROWSE"] = "1"
        if args.vpn_launcher:
            env["PHENIX_ATLAS_VPN_LAUNCHER"] = "1"
        if args.style_review:
            env["PHENIX_ATLAS_STYLE_REVIEW"] = "1"
        if args.busy_devices:
            env["PHENIX_ATLAS_BUSY_DEVICES"] = "1"
        if args.palette_file:
            palette = tmp / "config/quickshell/catppuccin-palette.json"
            palette.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(args.palette_file, palette)
        if atlas_data:
            env.update(XDG_DATA_HOME=str(atlas_data), XDG_DATA_DIRS=str(atlas_data))
        with (out / "quickshell.log").open("w") as log:
            subprocess.run([args.quickshell, "-p", str(config)], check=True,
                           timeout=260 if args.atlas else 40, env=env, stdout=log, stderr=subprocess.STDOUT)
        if args.atlas:
            import json
            log_text = (out / "quickshell.log").read_text()
            if (args.launcher_geometry or args.vpn_launcher or args.app_browse) and any(error in log_text for error in (
                "TypeError", "ReferenceError", "Binding loop", "TreeModel::setRows",
            )):
                raise RuntimeError(f"Launcher geometry emitted QML errors: {out / 'quickshell.log'}")
            tagged = [line.split("ATLAS_FRAME ", 1)[1] for line in log_text.splitlines()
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
    parser.add_argument("--app-browse", action="store_true", help="check the launcher desktop-entry action groups (requires --atlas)")
    parser.add_argument("--vpn-launcher", action="store_true", help="check the scoped launcher VPN picker (requires --atlas)")
    parser.add_argument("--launcher-geometry", action="store_true", help="check the concentric Wi-Fi result tree (requires --atlas)")
    parser.add_argument("--style-review", action="store_true", help="limit the atlas to representative UI surfaces")
    parser.add_argument("--palette-file", type=Path, help="override the fixture palette without touching the host theme")
    parser.add_argument("--busy-devices", action="store_true", help="render Audio and Bluetooth with populated fixtures")
    parser.add_argument("--density", choices=("compact", "standard", "roomy"))
    parser.add_argument("--radius", type=int, choices=range(0, 33))
    parser.add_argument("--viewport-height", type=int, choices=range(480, 1081, 8))
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--atlas", action="store_true", help="capture dashboard permutations and individual launcher keystrokes")
    mode.add_argument("--vpn", action="store_true", help="replay the VPN country picker, map and status")
    args = parser.parse_args()
    if (args.launcher_geometry or args.vpn_launcher or args.app_browse) and not args.atlas:
        parser.error("--launcher-geometry, --vpn-launcher and --app-browse require --atlas")
    if sum((args.launcher_geometry, args.vpn_launcher, args.app_browse)) > 1:
        parser.error("Choose only one launcher atlas mode")
    run(args)
